//! The application's own way in: questions and commands over HTTP, for the side of the application
//! that has no browser — the one that keeps the contracts' records, sends them out and takes
//! signatures.
//!
//! `POST /v1/docs/<document>/ask` with `{"question": "...", "args": {...}}` answers
//! `{"records": [{...}, ...]}`; `POST /v1/docs/<document>/run` with `{"command": "...", "args": {...}}`
//! answers `{"changed": true}` or `{"changed": false}`. Arguments are words, whole numbers, yes or no,
//! or nothing. `GET /v1/docs/<document>/pdf` answers the document as a PDF file, on a server that was
//! given what makes one; asked with `POST` and `{"pictures": {"<address>": "<base64>"}}` the pictures
//! the application keeps — signatures, uploads — are drawn where the document names those addresses,
//! and with `"clean": true` the file is without the colours that mark fields and reads as before
//! the open suggestions, as `"as_before": true` alone makes it; `.../docx` in place of
//! `.../pdf` answers the same document as a Word file, asked for the same ways. `PUT /v1/docs/<document>` with `{"copy_of": "<another>"}` makes the document
//! as a copy of another and answers `{"made": true}`; with `{"snapshot": "<base64>"}` it makes it from a
//! document as an editor wrote it out, and `GET /v1/docs/<document>/snapshot` answers one so;
//! `GET /v1/docs/<document>/old`, on a server that was given what writes documents another way,
//! answers the document as an older editor stored it — that JSON itself; with `{"import": <a file written another way>}`,
//! on a server that was given what reads such files, it makes the document from the file and answers
//! `{"made": true, "left_out": {"<kind>": <times>}}`; `DELETE /v1/docs/<document>` takes it away and
//! answers `{"removed": true}`, or `false` if there was none; `GET` there says how it stands:
//! `{"stored": true, "seq": 41, "people": [{"who": "…", "seat": "…"}]}` — `seq` grows with every change.
//! `GET /v1/docs` lists the documents stored, `{"documents": ["…"]}`, for a pass made out for `*`. `GET /v1/docs/<document>/versions` lists
//! the saved versions, `{"versions": [{"seq": 7, "name": "...", "time": ...}]}`; `POST` there with
//! `{"name": "..."}` saves one and answers it (`{"saved": null}` when no name is said and the document
//! reads as its last version does); `POST /v1/docs/<document>/restore` with `{"seq": 7}` makes the
//! document read as that version did, and `GET .../pdf?version=7` is that version's file. Where the server has a door the pass
//! goes in `Authorization: Bearer <pass>`. What goes wrong is answered with `{"error": "..."}`: 400 for a request that cannot be read, 401 at the door,
//! 404 for a question nobody answers or a path that leads nowhere, 422 for a command that is refused.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::time::Duration;

use ed_api::Args;
use ed_model::AttrValue;
use serde_json::{Map, Value, json};

use crate::{FileKind, Hub, Pictures, Refusal, Saved, Wanted};

/// The longest head and the longest body a request may have, in bytes.
const LONGEST_HEAD: usize = 16 << 10;
const LONGEST_BODY: usize = 32 << 20;
/// The longest name of a file or of who wrote it, in bytes.
const LONGEST_ABOUT: usize = 500;
/// No file is asked for with more pages after its last than this.
const MOST_APPENDED: usize = 50;
/// How long a connection may take to say what it wants.
const PATIENCE: Duration = Duration::from_secs(10);

/// What a request asked for, as far as this server reads it.
struct Asked {
    method: String,
    path: String,
    pass: Vec<u8>,
    body: Vec<u8>,
}

/// Read one request. `None` if it is not one, or too long.
fn read(stream: &mut TcpStream) -> Option<Asked> {
    let mut seen = Vec::new();
    let mut chunk = [0_u8; 4096];
    let head_end = loop {
        if let Some(at) = seen.windows(4).position(|window| window == b"\r\n\r\n") {
            break at;
        }
        if seen.len() > LONGEST_HEAD {
            return None;
        }
        let got = stream.read(&mut chunk).ok().filter(|got| *got > 0)?;
        seen.extend_from_slice(chunk.get(..got)?);
    };
    let head = core::str::from_utf8(seen.get(..head_end)?).ok()?;
    let mut lines = head.split("\r\n");
    let mut first = lines.next()?.split(' ');
    let (method, path) = (first.next()?.to_owned(), first.next()?.to_owned());
    let (mut length, mut pass) = (0_usize, Vec::new());
    for line in lines {
        let (name, value) = line.split_once(':')?;
        let value = value.trim();
        if name.eq_ignore_ascii_case("content-length") {
            length = value.parse().ok().filter(|length| *length <= LONGEST_BODY)?;
        } else if name.eq_ignore_ascii_case("authorization") {
            pass = value.strip_prefix("Bearer ").unwrap_or("").trim().as_bytes().to_vec();
        }
    }
    let mut body = seen.get(head_end.checked_add(4)?..)?.to_vec();
    while body.len() < length {
        let got = stream.read(&mut chunk).ok().filter(|got| *got > 0)?;
        body.extend_from_slice(chunk.get(..got)?);
    }
    body.truncate(length);
    Some(Asked { method, path, pass, body })
}

/// Arguments as the application writes them: words, whole numbers, yes or no, nothing.
fn args(said: Option<&Value>) -> Option<Args> {
    let mut args = Args::new();
    let empty = Map::new();
    let pairs = match said {
        None | Some(Value::Null) => &empty,
        Some(Value::Object(pairs)) => pairs,
        Some(_) => return None,
    };
    for (name, value) in pairs {
        let value = match value {
            Value::Null => AttrValue::Null,
            Value::Bool(yes) => AttrValue::Bool(*yes),
            Value::Number(number) => AttrValue::Int(number.as_i64()?),
            Value::String(text) => AttrValue::Str(Arc::from(text.as_str())),
            Value::Array(_) | Value::Object(_) => return None,
        };
        args = args.with(name, value);
    }
    Some(args)
}

/// What a plugin told, as the application reads it: words, whole numbers, yes or no, nothing.
pub fn record(said: &Args) -> Value {
    let pair = |(name, value): (&str, &AttrValue)| {
        let value = match value {
            AttrValue::Null => Value::Null,
            AttrValue::Bool(yes) => Value::Bool(*yes),
            AttrValue::Int(number) => json!(number),
            AttrValue::Str(text) => Value::String(text.to_string()),
        };
        (name.to_owned(), value)
    };
    Value::Object(said.iter().map(pair).collect())
}

/// What a request is answered with.
enum Answer {
    Said(Value),
    File(FileKind, Vec<u8>),
}

/// The status and the body that answer a request.
fn answer(hub: &Hub, asked: &Asked) -> (u16, Answer) {
    let (path, query) = asked.path.split_once('?').unwrap_or((&asked.path, ""));
    let parts: Vec<&str> = path.split('/').collect();
    if let (["", "v1", "docs", doc, file @ ("pdf" | "docx" | "html" | "text")], "GET" | "POST") =
        (parts.as_slice(), asked.method.as_str())
    {
        let kind = match *file {
            "docx" => FileKind::Word,
            "html" => FileKind::Html,
            "text" => FileKind::Text,
            _ => FileKind::Pdf,
        };
        // Asked with POST, the application sends along the pictures it keeps for the document.
        let Some(wanted) = wanted(&asked.method, &asked.body).map(|wanted| Wanted { kind, ..wanted }) else {
            return (
                400,
                Answer::Said(json!({ "error": "pictures are sent as {\"pictures\": {address: base64}}" })),
            );
        };
        let version = match query.strip_prefix("version=").map(str::parse::<u64>) {
            None if query.is_empty() => None,
            Some(Ok(seq)) => Some(seq),
            _ => return (400, Answer::Said(json!({ "error": "a version is asked for by its number" }))),
        };
        return match hub.print_at(doc, &asked.pass, version, &wanted) {
            Ok(Some(file)) => (200, Answer::File(kind, file)),
            Ok(None) => (404, Answer::Said(json!({ "error": "this server makes no files to print" }))),
            Err(Refusal::Door(reason)) => (401, Answer::Said(json!({ "error": reason }))),
            Err(Refusal::Room(reason)) => (422, Answer::Said(json!({ "error": reason }))),
        };
    }
    let (status, said) = match (parts.as_slice(), asked.method.as_str()) {
        (["", "v1", "docs", doc], "PUT") => {
            match (brought(&asked.body), body_word(&asked.body, "snapshot")) {
                (Some(file), _) => match hub.bring(doc, &asked.pass, file.as_bytes()) {
                    Ok(None) => (404, json!({ "error": "this server reads no files written another way" })),
                    read => kept(read.map(|left_out| json!({ "made": true, "left_out": left_out }))),
                },
                (None, Some(written)) => match crate::pass::unbase64_usual(&written) {
                    Some(snapshot) => {
                        kept(hub.take(doc, &asked.pass, &snapshot).map(|()| json!({ "made": true })))
                    }
                    None => (400, json!({ "error": "a snapshot is sent in base64" })),
                },
                (None, None) => {
                    kept(hub.copy(&copied(&asked.body), doc, &asked.pass).map(|()| json!({ "made": true })))
                }
            }
        }
        (["", "v1", "docs", doc, "snapshot"], "GET") => kept(
            hub.snapshot(doc, &asked.pass)
                .map(|snapshot| json!({ "snapshot": crate::pass::base64(&snapshot) })),
        ),
        (["", "v1", "docs", doc, "old"], "GET") => match hub.old(doc, &asked.pass) {
            Ok(None) => (404, json!({ "error": "this server writes no documents another way" })),
            written => kept(written.map(|old| old.unwrap_or(Value::Null))),
        },
        (["", "v1", "docs", doc, "places"], "GET") => match hub.places(doc, &asked.pass) {
            Ok(None) => (404, json!({ "error": "this server tells no places on pages" })),
            placed => kept(placed.map(|places| places.unwrap_or(Value::Null))),
        },
        (["", "v1", "docs"], "GET") => kept(hub.list(&asked.pass).map(|names| json!({ "documents": names }))),
        (["", "v1", "docs", doc], "GET") => describe(hub, asked, doc),
        (["", "v1", "docs", doc], "DELETE") => {
            kept(hub.remove(doc, &asked.pass).map(|removed| json!({ "removed": removed })))
        }
        (["", "v1", "docs", doc, "versions"], "GET") => kept(
            hub.versions(doc, &asked.pass)
                .map(|all| json!({ "versions": all.iter().map(version).collect::<Vec<_>>() })),
        ),
        (["", "v1", "docs", doc, "versions"], "POST") => {
            let name = body_word(&asked.body, "name");
            kept(
                hub.save(doc, &asked.pass, name.as_deref())
                    .map(|saved| json!({ "saved": saved.as_ref().map(version) })),
            )
        }
        (["", "v1", "docs", doc, kind @ ("restrict" | "seats")], "POST") => access(hub, asked, doc, kind),
        (["", "v1", "docs", doc, "restore"], "POST") => match body_number(&asked.body, "seq") {
            Some(seq) => {
                kept(hub.restore(doc, &asked.pass, seq).map(|changed| json!({ "changed": changed })))
            }
            None => (400, json!({ "error": "a version is restored by its number" })),
        },
        _ => said(hub, asked, &parts),
    };
    (status, Answer::Said(said))
}

/// How a request for a file wants it: with GET, as it comes; with POST, with the pictures sent along
/// — each under the address the document names it with, its file's bytes in base64 — `clean` if
/// said, and the file's `title` and `author`. `None` if the body is not that.
fn wanted(method: &str, body: &[u8]) -> Option<Wanted> {
    if method == "GET" {
        return Some(Wanted::default());
    }
    wanted_of(body)
}

/// How a request's body of JSON wants a file made, as a `POST` for one says it. `None` if the body is
/// not that.
pub fn wanted_of(body: &[u8]) -> Option<Wanted> {
    let kind = FileKind::default();
    let said = serde_json::from_slice::<Value>(body).ok()?;
    let clean = match said.get("clean") {
        None => false,
        Some(Value::Bool(clean)) => *clean,
        Some(_) => return None,
    };
    let as_before = match said.get("as_before") {
        None => false,
        Some(Value::Bool(before)) => *before,
        Some(_) => return None,
    };
    // What the file is called and who wrote it: a line of plain words each, if said.
    let mut about = [None, None, None, None];
    for (slot, name) in about.iter_mut().zip(["title", "author", "backdrop", "cover"]) {
        *slot = match said.get(name) {
            None | Some(Value::Null) => None,
            Some(Value::String(words))
                if words.len() <= LONGEST_ABOUT && !words.chars().any(char::is_control) =>
            {
                Some(words.clone())
            }
            Some(_) => return None,
        };
    }
    let [title, author, backdrop, cover] = about;
    // Pages after the last, each a picture's address; and what to fill fields with for this file.
    let appendix = match said.get("appendix") {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(pages)) if pages.len() <= MOST_APPENDED => {
            let address =
                |page: &Value| page.as_str().filter(|src| src.len() <= LONGEST_ABOUT).map(str::to_owned);
            pages.iter().map(address).collect::<Option<Vec<_>>>()?
        }
        Some(_) => return None,
    };
    let values = match said.get("values") {
        None | Some(Value::Null) => BTreeMap::new(),
        Some(Value::Object(fields)) => {
            let filled = |(id, value): (&String, &Value)| Some((id.clone(), value.as_str()?.to_owned()));
            fields.iter().map(filled).collect::<Option<BTreeMap<_, _>>>()?
        }
        Some(_) => return None,
    };
    let mut found = Pictures::new();
    let sent = match said.get("pictures") {
        None => {
            return Some(Wanted {
                kind,
                pictures: found,
                clean,
                as_before,
                title,
                author,
                backdrop,
                cover,
                appendix,
                values,
            });
        }
        Some(Value::Object(sent)) => sent,
        Some(_) => return None,
    };
    for (address, file) in sent {
        // Base64 as most write it: with `+` and `/`, and `=` to fill up.
        let written: String = file.as_str()?.trim_end_matches('=').replace('+', "-").replace('/', "_");
        found.insert(address.clone(), crate::pass::unbase64(&written)?);
    }
    Some(Wanted { kind, pictures: found, clean, as_before, title, author, backdrop, cover, appendix, values })
}

fn describe(hub: &Hub, asked: &Asked, doc: &str) -> (u16, Value) {
    kept(hub.info(doc, &asked.pass).map(|info| {
        let people: Vec<Value> =
            info.people.iter().map(|(who, seat)| json!({ "who": who, "seat": seat })).collect();
        let writers: Vec<Value> =
            info.writers.iter().map(|(actor, who)| json!({ "actor": actor, "who": who })).collect();
        let mut value =
            json!({ "stored": info.stored, "seq": info.seq, "people": people, "writers": writers });
        if let Some(fields) = value.as_object_mut().filter(|_| info.epoch != 0) {
            fields.insert("epoch".to_owned(), json!(info.epoch));
        }
        value
    }))
}

fn access(hub: &Hub, asked: &Asked, doc: &str, kind: &str) -> (u16, Value) {
    match kind {
        "restrict" => {
            let who = body_word(&asked.body, "who");
            match body_word(&asked.body, "access").as_deref() {
                Some(access @ ("reader" | "remove")) => kept(
                    hub.restrict(doc, &asked.pass, who.as_deref(), access == "remove")
                        .map(|moved| json!({ "moved": moved })),
                ),
                _ => (400, json!({"error":"expected reader or remove"})),
            }
        }
        "seats" => match body_word(&asked.body, "seat") {
            Some(seat) => {
                let who = body_word(&asked.body, "who");
                kept(
                    hub.reseat(doc, &asked.pass, who.as_deref(), &seat)
                        .map(|moved| json!({ "moved": moved })),
                )
            }
            None => (400, json!({ "error": "a seat is given by its name" })),
        },
        _ => (400, json!({"error":"unknown access change"})),
    }
}

/// A word a request's body says under a name, if it says one.
fn body_word(body: &[u8], name: &str) -> Option<String> {
    let said = serde_json::from_slice::<Value>(body).ok()?;
    said.get(name).and_then(Value::as_str).map(str::to_owned)
}

/// A whole number a request's body says under a name, if it says one.
fn body_number(body: &[u8], name: &str) -> Option<u64> {
    serde_json::from_slice::<Value>(body).ok()?.get(name).and_then(Value::as_u64)
}

fn version(saved: &Saved) -> Value {
    json!({ "seq": saved.seq, "name": saved.name, "time": saved.time })
}

/// The document a request to make one says to copy; nothing if it says none.
/// The file written another way that a request to make a document sends under `import`, as it is
/// or as a string holding it.
fn brought(body: &[u8]) -> Option<String> {
    match serde_json::from_slice::<Value>(body).ok()?.get("import")? {
        // Said as nothing, there is no file: the request is about something else.
        Value::Null => None,
        Value::String(file) => Some(file.clone()),
        file => Some(file.to_string()),
    }
}

fn copied(body: &[u8]) -> String {
    body_word(body, "copy_of").unwrap_or_default()
}

/// The answer to making or taking away a document.
fn kept(done: Result<Value, Refusal>) -> (u16, Value) {
    match done {
        Ok(said) => (200, said),
        Err(Refusal::Door(reason)) => (401, json!({ "error": reason })),
        Err(Refusal::Room(reason)) => (422, json!({ "error": reason })),
    }
}

/// The answer to a question or a command.
fn said(hub: &Hub, asked: &Asked, parts: &[&str]) -> (u16, Value) {
    let wrong = |status: u16, reason: &str| (status, json!({ "error": reason }));
    let ["", "v1", "docs", doc, what] = parts else {
        return wrong(404, "no such path");
    };
    if asked.method != "POST" {
        return wrong(405, "this path takes POST only");
    }
    let Ok(Value::Object(body)) = serde_json::from_slice::<Value>(&asked.body) else {
        return wrong(400, "a body that is not an object of JSON");
    };
    let Some(said) = args(body.get("args")) else {
        return wrong(400, "arguments are words, whole numbers, yes or no, or nothing");
    };
    let refused = |refusal: Refusal, otherwise: u16| match refusal {
        Refusal::Door(reason) => (401, json!({ "error": reason })),
        Refusal::Room(reason) => (otherwise, json!({ "error": reason })),
    };
    match (*what, body.get("question").and_then(Value::as_str), body.get("command").and_then(Value::as_str)) {
        ("ask", Some(question), _) => match hub.ask(doc, &asked.pass, question, &said) {
            Ok(Some(records)) => {
                let records: Vec<Value> = records.iter().map(|told| record(&told.said)).collect();
                (200, json!({ "records": records }))
            }
            Ok(None) => wrong(404, "a question nobody answers"),
            Err(reason) => refused(reason, 400),
        },
        ("run", _, Some(command)) => match hub.run(doc, &asked.pass, command, &said) {
            Ok(changed) => (200, json!({ "changed": changed })),
            Err(reason) => refused(reason, 422),
        },
        ("ask", None, _) => wrong(400, "no question"),
        ("run", _, None) => wrong(400, "no command"),
        _ => wrong(404, "no such path"),
    }
}

fn connection(hub: &Hub, mut stream: TcpStream) {
    if stream.set_read_timeout(Some(PATIENCE)).is_err() {
        return;
    }
    let (status, body) = match read(&mut stream) {
        Some(asked) => answer(hub, &asked),
        None => (400, Answer::Said(json!({ "error": "a request that cannot be read" }))),
    };
    let (kind, body) = match body {
        Answer::Said(said) => ("application/json", said.to_string().into_bytes()),
        Answer::File(kind, file) => (kind.media(), file),
    };
    let said = match status {
        200 => "OK",
        400 => "Bad Request",
        401 => "Unauthorized",
        404 => "Not Found",
        405 => "Method Not Allowed",
        _ => "Unprocessable Content",
    };
    let head = format!(
        "HTTP/1.1 {status} {said}\r\ncontent-type: {kind}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(head.as_bytes()).and_then(|()| stream.write_all(&body));
}

/// Take the application's requests until the listener fails: one request a connection.
pub fn serve_api(listener: &TcpListener, hub: &Arc<Hub>) {
    for stream in listener.incoming() {
        let Ok(stream) = stream else {
            return;
        };
        let hub = Arc::clone(hub);
        std::thread::spawn(move || connection(&hub, stream));
    }
}
