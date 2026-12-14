//! The contracts' server: its secrets, what it tells the application, and the rooms it makes of
//! the old editor's files.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code"
)]

use std::path::PathBuf;
use std::sync::Arc;

use ed_api::Args;
use ed_bind_server::{Hub, Refusal};
use ed_model::AttrValue;
use ed_product_clm::{blank, plugins};

fn fonts() -> PathBuf {
    PathBuf::from(format!("{}/../../../fixtures/fonts", env!("CARGO_MANIFEST_DIR")))
}

fn fresh(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ed-server-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn a_file_of_secrets_holds_the_one_in_use_and_those_still_good() {
    use ed_clm_server::secrets;
    let (new, old) = ("n".repeat(32), "o".repeat(40));
    // One secret, with the line's end a file has.
    assert_eq!(secrets(format!("{new}\n").as_bytes()), Ok((new.clone().into_bytes(), vec![])));
    // The first line's is the one in use; those under it are still good. Empty lines and the room
    // around a secret are nothing.
    let both = format!("\n  {new} \r\n\n{old}\n");
    assert_eq!(secrets(both.as_bytes()), Ok((new.clone().into_bytes(), vec![old.clone().into_bytes()])));
    // None at all, or one too short to be a secret — whichever line it is on — is no file of secrets.
    assert!(secrets(b"").is_err() && secrets(b" \n\n").is_err());
    assert!(secrets("s".repeat(31).as_bytes()).is_err());
    assert!(secrets(format!("{new}\nshort").as_bytes()).is_err());
    assert!(secrets("s".repeat(32).as_bytes()).is_ok());
}

#[test]
fn the_server_hands_the_application_a_document_as_a_file() {
    let dir = fresh("hub");
    let plain = Hub::new(dir.clone(), &plugins(), blank().unwrap()).unwrap();
    assert_eq!(plain.print("deal", &[]), Ok(None), "a server given no printer makes no file");
    drop(plain);
    let hub = Hub::new(dir.clone(), &plugins(), blank().unwrap())
        .unwrap()
        .with_printer(ed_bind_cli::printer(&fonts(), ed_clm_cli::import::picture_bytes).unwrap());
    let file = hub.print("deal", &[]).unwrap().unwrap();
    assert!(file.starts_with(b"%PDF-"));
    // What the application writes from its own side is in the next file.
    let word = |text: &str| AttrValue::Str(Arc::from(text));
    let typed = Args::new().with("text", word("x"));
    assert_eq!(hub.run("deal", &[], "insert-text", &typed), Ok(false), "no caret on this side");
    assert!(matches!(hub.print("../x", &[]), Err(Refusal::Room(_))));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_application_is_told_that_documents_changed_once_for_what_a_moment_gathers() {
    use std::io::{Read as _, Write as _};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}/editor/changed", listener.local_addr().unwrap());
    let heard = ed_clm_server::notifier(&address, std::time::Duration::from_millis(150)).unwrap();
    // Three changes in a moment, of two documents: one message, each document's last commit.
    heard("deal", 3);
    heard("other", 9);
    heard("deal", 4);
    let (mut stream, _) = listener.accept().unwrap();
    let mut seen = Vec::new();
    let mut chunk = [0_u8; 1024];
    while !String::from_utf8_lossy(&seen).contains("]}") {
        let got = stream.read(&mut chunk).unwrap();
        assert!(got > 0, "{}", String::from_utf8_lossy(&seen));
        seen.extend_from_slice(&chunk[..got]);
    }
    stream.write_all(b"HTTP/1.1 204 No Content\r\ncontent-length: 0\r\n\r\n").unwrap();
    drop(stream);
    let message = String::from_utf8(seen).unwrap();
    assert!(message.starts_with("POST /editor/changed HTTP/1.1\r\n"), "{message}");
    assert!(message.contains("content-type: application/json\r\n"), "{message}");
    assert!(
        message.ends_with(r#"{"documents":[{"doc":"deal","seq":4},{"doc":"other","seq":9}]}"#),
        "{message}"
    );
    // A later change is a later message.
    heard("deal", 5);
    let (mut stream, _) = listener.accept().unwrap();
    let mut later = [0_u8; 1024];
    let got = stream.read(&mut later).unwrap();
    assert!(String::from_utf8_lossy(&later[..got]).contains(r#"{"doc":"deal","seq":5}"#));
    // An address that is none is refused when the server starts; one nobody listens at loses the
    // message and nothing else.
    for bad in ["https://x/y", "x:1/y", "http://", "http://:80/x", ""] {
        assert!(ed_clm_server::notifier(bad, std::time::Duration::ZERO).is_err(), "{bad}");
    }
    let nobody = ed_clm_server::notifier("http://127.0.0.1:9/x", std::time::Duration::ZERO).unwrap();
    nobody("deal", 1);
    assert!(
        ed_clm_server::notifier("http://localhost/x", std::time::Duration::ZERO).is_ok(),
        "port 80 when none is said"
    );
}

#[test]
fn what_the_application_is_told_is_sealed_and_told_again_when_it_is_not_taken() {
    use std::io::{Read as _, Write as _};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}/changed", listener.local_addr().unwrap());
    let secret = b"a secret of thirty-two bytes, or more".to_vec();
    let gathered = std::time::Duration::from_millis(60);
    let heard = ed_clm_server::notifier_sealed(&address, gathered, Some(secret.clone())).unwrap();
    heard("deal", 7);
    // The whole of one message as it arrives, answered with a status.
    // A message that never comes fails the test instead of holding it for ever.
    listener.set_nonblocking(true).unwrap();
    let take = |status: &str| {
        // Five seconds, in waits of five milliseconds.
        let mut waits = 0;
        let mut stream = loop {
            match listener.accept() {
                Ok((stream, _)) => break stream,
                Err(_) if waits < 1000 => {
                    waits += 1;
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
                Err(error) => panic!("no message came: {error}"),
            }
        };
        stream.set_nonblocking(false).unwrap();
        stream.set_read_timeout(Some(std::time::Duration::from_secs(5))).unwrap();
        let mut seen = Vec::new();
        let mut chunk = [0_u8; 1024];
        while !String::from_utf8_lossy(&seen).contains("]}") {
            let got = stream.read(&mut chunk).unwrap();
            assert!(got > 0);
            seen.extend_from_slice(&chunk[..got]);
        }
        stream.write_all(format!("HTTP/1.1 {status}\r\ncontent-length: 0\r\n\r\n").as_bytes()).unwrap();
        String::from_utf8(seen).unwrap()
    };
    // Refused once, the same message comes again; taken, it comes no more.
    let first = take("500 Internal Server Error");
    let second = take("204 No Content");
    assert_eq!(first, second);
    let body = r#"{"documents":[{"doc":"deal","seq":7}]}"#;
    assert!(first.ends_with(body), "{first}");
    // Its seal is the body's HMAC-SHA256 under the secret, as the application works it out itself.
    let seal = ed_bind_server::pass::seal(&secret, body.as_bytes()).unwrap();
    // The value PHP's `hash_hmac('sha256', $body, $secret)` gives for the same body and secret.
    assert_eq!(seal, "b2094cb77f664ec336dc1aaff8b7ea0aea37cdfedb1094cddf881062997cadd4");
    assert!(first.contains(&format!("\r\nx-editor-signature: {seal}\r\n")), "{first}");
    assert_ne!(
        ed_bind_server::pass::seal(b"another secret of thirty-two bytes!!", body.as_bytes()).unwrap(),
        seal
    );
    assert_ne!(ed_bind_server::pass::seal(&secret, b"another body").unwrap(), seal);
    // Nothing more arrives for that change: the next message is the next change's.
    heard("deal", 8);
    let next = take("200 OK");
    assert!(next.ends_with(r#"{"documents":[{"doc":"deal","seq":8}]}"#), "{next}");
    // Never taken, a message is tried three times and then given up.
    heard("deal", 9);
    for _ in 0..3 {
        assert!(take("503 Service Unavailable").contains(r#""seq":9"#));
    }
    heard("deal", 10);
    assert!(take("200 OK").contains(r#""seq":10"#), "the fourth message is the next change");
    // Without a secret nothing is sealed.
    let plain = ed_clm_server::notifier(&address, gathered).unwrap();
    plain("x", 1);
    assert!(!take("200 OK").contains("x-editor-signature"));
}

#[test]
fn the_server_makes_a_document_of_a_file_the_old_editor_stored() {
    let dir = fresh("brought");
    let old = r#"{"type":"doc","content":[{"type":"paragraph","attrs":{"id":"p-1"},"content":[{"type":"text","text":"the first party"}]},{"type":"mystery"},{"type":"heading","attrs":{"level":2},"content":[{"type":"text","text":"Terms"}]}]}"#;
    let plain = Hub::new(dir.clone(), &plugins(), blank().unwrap()).unwrap();
    assert_eq!(plain.bring("deal", &[], old.as_bytes()), Ok(None), "a server given no reader reads no file");
    assert!(!dir.join("deal").exists());
    drop(plain);
    let hub = Hub::new(dir.clone(), &plugins(), blank().unwrap()).unwrap().with_reader(ed_clm_cli::reader());
    let left_out = hub.bring("deal", &[], old.as_bytes()).unwrap().unwrap();
    assert_eq!(left_out.values().sum::<usize>(), 1, "{left_out:?}");
    let blocks = hub.ask("deal", &[], "blocks", &Args::new()).unwrap().unwrap();
    let texts: Vec<&str> = blocks.iter().map(|told| told.said.str("text").unwrap()).collect();
    assert_eq!(texts, ["the first party", "Terms"]);
    assert_eq!(blocks[0].said.str("ref"), Ok("p-1"));
    // Never over a document that is stored, and not from what is no such file.
    assert!(matches!(hub.bring("deal", &[], old.as_bytes()), Err(Refusal::Room(_))));
    assert!(matches!(hub.bring("other", &[], b"not json"), Err(Refusal::Room(_))));
    assert!(matches!(hub.bring("other", &[], &[0xff, 0xfe]), Err(Refusal::Room(_))));
    assert!(matches!(hub.bring("../x", &[], old.as_bytes()), Err(Refusal::Room(_))));
    assert!(!dir.join("other").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn restoring_an_import_that_ended_with_a_table_does_not_add_an_empty_paragraph() {
    let dir = fresh("restore-table");
    let original = r#"{"type":"doc","content":[
        {"type":"table","content":[{"type":"tableRow","content":[
            {"type":"tableCell","content":[{"type":"paragraph","content":[{"type":"text","text":"المبلغ"}]}]},
            {"type":"tableCell","content":[{"type":"paragraph","content":[{"type":"text","text":"100 SAR"}]}]}
        ]}]}
    ]}"#;
    let hub = Hub::new(dir.clone(), &plugins(), blank().unwrap()).unwrap().with_reader(ed_clm_cli::reader());
    assert!(hub.bring("deal", &[], original.as_bytes()).unwrap().unwrap().is_empty());
    let texts = || {
        hub.ask("deal", &[], "blocks", &Args::new())
            .unwrap()
            .unwrap()
            .iter()
            .map(|b| b.said.str("text").unwrap().to_string())
            .collect::<Vec<_>>()
    };
    assert_eq!(texts(), ["المبلغ", "100 SAR"]);
    let start = hub.save("deal", &[], Some("قبل التعديل")).unwrap().unwrap();
    let add = Args::new().with("text", AttrValue::Str(Arc::from("due next month")));
    assert_eq!(hub.run("deal", &[], "add-block", &add), Ok(true));
    let later = hub.save("deal", &[], Some("after")).unwrap().unwrap();
    assert_eq!(hub.restore("deal", &[], start.seq), Ok(true));
    assert_eq!(texts(), ["المبلغ", "100 SAR"]);
    assert_eq!(hub.restore("deal", &[], start.seq), Ok(false));
    assert_eq!(hub.restore("deal", &[], later.seq), Ok(true));
    assert_eq!(texts(), ["المبلغ", "100 SAR", "due next month"]);
    drop(hub);
    std::fs::remove_dir_all(dir).unwrap();
}
