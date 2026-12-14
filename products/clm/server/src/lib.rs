//! What the contracts' server adds to the rooms beyond what `ed_bind_cli` and `ed_clm_cli` make of a document: its
//! secrets, and how the application is told that a contract changed.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::mpsc::channel;
use std::time::Duration;

use ed_bind_server::Heard;

/// The shortest secret passes may be signed with, in bytes.
const SHORTEST_SECRET: usize = 32;

/// The secrets a file holds, a line each, without the white space around them: the first is the
/// one the server seals its own messages with, and a pass signed with any of them is good. So the
/// application moves to a new secret without turning anyone away: the new one is written first,
/// the old one under it, and taken out once no pass under it is good any more.
pub fn secrets(stored: &[u8]) -> Result<(Vec<u8>, Vec<Vec<u8>>), String> {
    let mut all = stored.split(|byte| *byte == b'\n').map(<[u8]>::trim_ascii).filter(|line| !line.is_empty());
    let Some(first) = all.next() else {
        return Err("there is none".to_owned());
    };
    let older: Vec<Vec<u8>> = all.map(<[u8]>::to_vec).collect();
    if first.len() < SHORTEST_SECRET || older.iter().any(|secret| secret.len() < SHORTEST_SECRET) {
        return Err(format!("a secret is at least {SHORTEST_SECRET} bytes"));
    }
    Ok((first.to_vec(), older))
}

/// How often a message to the application is tried before it is given up.
const TRIES: u32 = 3;

/// How long changes are gathered before the application is told: a document being written in is told
/// once in this time, with its last commit, not once a letter.
pub const GATHERED: Duration = Duration::from_millis(1000);

/// The host with its port, and the path, of an address `http://host:port/path`. `None` for any other.
fn parts(address: &str) -> Option<(String, String)> {
    let rest = address.strip_prefix("http://")?;
    let (host, path) = rest.split_once('/').map_or((rest, ""), |(host, path)| (host, path));
    let host = if host.contains(':') { host.to_owned() } else { format!("{host}:80") };
    (!host.starts_with(':')).then(|| (host, format!("/{path}")))
}

/// What tells the application that documents changed: it sends `{"documents": [{"doc": "…", "seq": 7}]}`
/// to an address of the application's (`http://host:port/path`, inside its own network) by POST, the
/// changes of a second gathered into one message with each document's last commit. A message that
/// is not taken — no answer, or an answer that is no 2xx — is sent again, twice at most, a moment
/// apart; after that it is lost, and the application that must not miss one also asks (`seq`).
pub fn notifier(address: &str, gathered: Duration) -> Result<Arc<Heard>, String> {
    notifier_sealed(address, gathered, None)
}

/// One try at handing a message over: whether the application took it.
fn handed(host: &str, message: &str) -> bool {
    let Ok(mut stream) = TcpStream::connect(host) else {
        return false;
    };
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    if stream.write_all(message.as_bytes()).is_err() {
        return false;
    }
    // The answer is read to its end so that the application sees the whole message.
    let mut answer = Vec::new();
    let _ = stream.read_to_end(&mut answer);
    let status = String::from_utf8_lossy(&answer);
    status.split(' ').nth(1).is_some_and(|code| code.starts_with('2'))
}

/// As [`notifier`], with each message sealed under the secret the application shares with the
/// server: `x-editor-signature` carries the message body's HMAC-SHA256 in hexadecimal, so that the
/// application takes news only from its server.
pub fn notifier_sealed(
    address: &str,
    gathered: Duration,
    secret: Option<Vec<u8>>,
) -> Result<Arc<Heard>, String> {
    let (host, path) =
        parts(address).ok_or_else(|| format!("{address} is no address of the form http://host:port/path"))?;
    let (news, heard) = channel::<(String, u64)>();
    std::thread::spawn(move || {
        // Until whoever tells is gone: wait for a change, gather what follows it, send.
        while let Ok(first) = heard.recv() {
            let mut last: BTreeMap<String, u64> = BTreeMap::from([first]);
            std::thread::sleep(gathered);
            last.extend(heard.try_iter());
            let documents: Vec<String> =
                last.iter().map(|(doc, seq)| format!(r#"{{"doc":"{doc}","seq":{seq}}}"#)).collect();
            let body = format!(r#"{{"documents":[{}]}}"#, documents.join(","));
            let seal =
                secret.as_deref().and_then(|secret| ed_bind_server::pass::seal(secret, body.as_bytes()));
            let sealed = seal.map_or_else(String::new, |seal| format!("x-editor-signature: {seal}\r\n"));
            let message = format!(
                "POST {path} HTTP/1.1\r\nhost: {host}\r\ncontent-type: application/json\r\n{sealed}content-length: {}\r\nconnection: close\r\n\r\n{body}",
                body.len()
            );
            for again in 0..TRIES {
                if handed(&host, &message) {
                    break;
                }
                if again.saturating_add(1) < TRIES {
                    std::thread::sleep(gathered.max(Duration::from_millis(50)));
                }
            }
        }
    });
    let news = Mutex::new(news);
    Ok(Arc::new(move |doc, seq| {
        if let Ok(news) = news.lock() {
            let _ = news.send((doc.to_owned(), seq));
        }
    }))
}
