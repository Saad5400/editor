//! What `editor-cli` does with one request: the verb and its options from the command line, the bytes it
//! is handed on its input, and the bytes it answers with — or why it would not, or could not.
//!
//! | Verb | Input | Answer |
//! | --- | --- | --- |
//! | `import [--want …]` | a document the profile reads (`--profile clm`: the old editor's JSON) | `{"snapshot": base64, "left_out": {kind: times}, …wanted}` |
//! | `read --want …` | a snapshot's bytes | `{…wanted}` |
//! | `print pdf\|docx` | `{"snapshot": base64, "notes": […], …}` and how the file is wanted, as `POST …/pdf` took it | the file, with the notes as comments (`crate::run::noted`) |
//! | `outsider` | `{"snapshot": base64, "values": {…}}` | the snapshot someone outside is handed |
//! | `run` | `{"snapshot": base64, "command": name, "args": {…}, "actor": n, "suggest": bool}` | the snapshot after the command (`crate::run`) |
//! | `save [--want …]` | `{"snapshot": base64, "seq": n, "term": t, "txns": [base64], "seats": {actor: seat}, …}` | the snapshot the transactions make where their writers may write (`crate::save`) |
//! | `replace-blocks [--want …]` | `{"snapshot": base64, "from": base64 \| "old": what the profile reads, "blocks": [name, …], "suggested_by": who}` | `{"snapshot": base64, …wanted}`: the named blocks as the other has them (`crate::blocks`), or as `who` suggests them |
//!
//! What may be wanted: `text`, `html`, `places` (where fields stand on the file's pages), what the
//! profile answers (`--profile clm`: `old`, the old editor's JSON), or the name of anything a plugin
//! answers (`fields`, `images`, `clauses`, …), as its records. Fonts are read from `--fonts <directory>`
//! by what lays a document out. `--profile <name>` picks the profile (`crate::profile`), `standard` if
//! none is said.
//!
//! The values of `outsider` are by field name, words or `null` to empty the field; what more a profile
//! takes is its own (`--profile clm`: `{"value": words | null, "reference_id": words | null}`).

use std::path::PathBuf;
use std::sync::Arc;

use ed_api::model::Document;
use ed_api::{Args, Name, Registry};
use ed_bind_server::FileKind;
use ed_bind_server::pass::{base64, unbase64_usual};
use serde_json::{Map, Value};

use crate::profile::{Fill, FontsAt, Profile};

/// Why a request was not answered.
#[derive(Debug, PartialEq, Eq)]
pub enum Failure {
    /// What was handed in is refused: the application's fault, exit 2.
    Refused(String),
    /// Something of the program's own failed: exit 1.
    Failed(String),
}

impl Failure {
    /// The exit code that says it.
    pub fn code(&self) -> u8 {
        match self {
            Self::Refused(_) => 2,
            Self::Failed(_) => 1,
        }
    }

    /// The one line that says why.
    pub fn reason(&self) -> &str {
        match self {
            Self::Refused(reason) | Self::Failed(reason) => reason,
        }
    }
}

/// What the command line asks for.
struct Asked {
    profile: Option<String>,
    verb: String,
    kind: Option<String>,
    fonts: Option<PathBuf>,
    want: Vec<String>,
}

fn asked(args: &[String]) -> Result<Asked, Failure> {
    let wrong = |why: &str| {
        Failure::Failed(format!(
            "{why}; usage: editor-cli [--profile <name>] import|read|print pdf|docx|outsider|replace-blocks|run|save [--fonts <directory>] [--want a,b]"
        ))
    };
    let mut args = args.iter().peekable();
    let mut profile = None;
    while args.peek().is_some_and(|arg| *arg == "--profile") {
        args.next();
        profile = Some(args.next().ok_or_else(|| wrong("--profile names none"))?.clone());
    }
    let verb = args.next().ok_or_else(|| wrong("no verb"))?.clone();
    let mut asked = Asked { profile, verb, kind: None, fonts: None, want: Vec::new() };
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--profile" if asked.profile.is_none() => {
                asked.profile = Some(args.next().ok_or_else(|| wrong("--profile names none"))?.clone());
            }
            "--fonts" => {
                asked.fonts =
                    Some(PathBuf::from(args.next().ok_or_else(|| wrong("--fonts names no directory"))?));
            }
            "--want" => {
                let said = args.next().ok_or_else(|| wrong("--want names nothing"))?;
                asked.want.extend(
                    said.split(',').map(str::trim).filter(|name| !name.is_empty()).map(str::to_owned),
                );
            }
            kind if asked.kind.is_none() && !kind.starts_with("--") => asked.kind = Some(kind.to_owned()),
            other => return Err(wrong(&format!("`{other}` is not understood"))),
        }
    }
    Ok(asked)
}

/// Answer one request: `args` are the command line after the program's name, `input` what it was handed.
pub fn answer(args: &[String], input: &[u8]) -> Result<Vec<u8>, Failure> {
    let asked = asked(args)?;
    let profile_name = asked.profile.as_deref().unwrap_or("standard");
    let profiles = crate::profile::profiles();
    let profile = profiles.iter().find(|profile| profile.name() == profile_name).ok_or_else(|| {
        let known: Vec<_> = profiles.iter().map(|profile| profile.name()).collect();
        Failure::Failed(format!("no profile is named {profile_name}; this program has {}", known.join(", ")))
    })?;
    let registry = Registry::build(&profile.plugins())
        .map_err(|why| Failure::Failed(format!("the plugins do not build: {why:?}")))?;
    let fonts_dir =
        || asked.fonts.as_deref().ok_or_else(|| Failure::Failed("no --fonts directory".to_owned()));
    let fonts = || fonts_dir().and_then(|dir| super::fonts(dir).map_err(Failure::Failed));
    match (asked.verb.as_str(), asked.kind.as_deref()) {
        ("import", None) => {
            let reader = |fonts| {
                let none = || {
                    Failure::Failed(format!("the profile {profile_name} reads no other editor's documents"))
                };
                profile.reader(fonts).ok_or_else(none)
            };
            reader(None)?;
            let set_in = fonts()?;
            // Written again as the server wrote what it was sent: the ids the reader makes follow the text.
            let old: Value = serde_json::from_slice(input)
                .map_err(|why| Failure::Refused(format!("the old editor's JSON cannot be read: {why}")))?;
            let read = reader(Some(Arc::clone(&set_in)))?(old.to_string().as_bytes());
            let (doc, left_out) = read.map_err(Failure::Refused)?;
            let mut said = Map::new();
            said.insert("snapshot".to_owned(), Value::String(base64(&doc.snapshot())));
            said.insert("left_out".to_owned(), serde_json::json!(left_out));
            wanted(&doc, &registry, *profile, &asked.want, &|| Ok(Arc::clone(&set_in)), &mut said)?;
            Ok(Value::Object(said).to_string().into_bytes())
        }
        ("read", None) => {
            let doc = sound(input)?;
            let mut said = Map::new();
            wanted(&doc, &registry, *profile, &asked.want, &fonts, &mut said)?;
            Ok(Value::Object(said).to_string().into_bytes())
        }
        ("print", Some(kind @ ("pdf" | "docx"))) => {
            let printer = super::printer(fonts_dir()?, profile.written()).map_err(Failure::Failed)?;
            let mut doc = sound(&snapshot_in(input)?)?;
            if let Some(notes) = request(input)?.get("notes").and_then(Value::as_array) {
                doc = super::run::noted(&doc, &registry, notes).map_err(Failure::Refused)?;
            }
            let kind = if kind == "pdf" { FileKind::Pdf } else { FileKind::Word };
            let wanted = ed_bind_server::wanted_of(input)
                .ok_or_else(|| Failure::Refused("a file is asked for as a POST for one asks".to_owned()))?;
            printer(&doc, &registry, &ed_bind_server::Wanted { kind, ..wanted }).map_err(Failure::Refused)
        }
        ("outsider", None) => {
            let doc = sound(&snapshot_in(input)?)?;
            let fill = profile.outsider_fill(&request(input)?)?;
            outsider(&doc, &registry, fill).map(|doc| doc.snapshot()).map_err(Failure::Refused)
        }
        ("run", None) => {
            let doc = sound(&snapshot_in(input)?)?;
            let said: Value = serde_json::from_slice(input)
                .map_err(|_| Failure::Refused("a request that is no JSON".to_owned()))?;
            let command = said
                .get("command")
                .and_then(Value::as_str)
                .ok_or_else(|| Failure::Refused("the command is named under `command`".to_owned()))?;
            let args = super::run::args_of(said.get("args"))
                .ok_or_else(|| Failure::Refused("args are words, whole numbers, yes or no".to_owned()))?;
            let actor = said.get("actor").and_then(Value::as_u64).unwrap_or(super::run::APPLICATION);
            let suggest = said.get("suggest").and_then(Value::as_bool).unwrap_or(false);
            super::run::run(&doc, &registry, actor, command, &args, suggest)
                .map(|doc| doc.snapshot())
                .map_err(Failure::Refused)
        }
        ("replace-blocks", None) => replace_blocks(*profile, &registry, input, &asked.want, &fonts),
        ("save", None) => {
            let registry = Arc::new(registry);
            let (host, mut said) = crate::save::replay(*profile, &registry, input)?;
            wanted(host.state(), &registry, *profile, &asked.want, &fonts, &mut said)?;
            Ok(Value::Object(said).to_string().into_bytes())
        }
        (verb, kind) => Err(Failure::Failed(format!("no such verb: {verb} {}", kind.unwrap_or_default()))),
    }
}

/// `replace-blocks`: the named blocks of the snapshot made as another document has them.
fn replace_blocks(
    profile: &dyn Profile,
    registry: &Registry,
    input: &[u8],
    want: &[String],
    fonts: FontsAt<'_>,
) -> Result<Vec<u8>, Failure> {
    let set_in = profile.reader(None).map(|_| fonts()).transpose()?;
    let doc = sound(&snapshot_in(input)?)?;
    let said = request(input)?;
    let reader = profile.reader(set_in.clone());
    let old = said.get("old").filter(|old| old.is_object());
    let other = match (said.get("from").and_then(Value::as_str), old, &reader) {
        (Some(from), ..) => Other::Snapshot(from),
        (None, Some(old), Some(reader)) => Other::Read(old, reader),
        (None, _, Some(_)) => {
            return Err(Failure::Refused(
                "the blocks are sent as the old editor's JSON under `old`".to_owned(),
            ));
        }
        (None, _, None) => {
            return Err(Failure::Refused(
                "the blocks are sent as a snapshot in base64 under `from`".to_owned(),
            ));
        }
    };
    let names: Vec<String> = said
        .get("blocks")
        .and_then(Value::as_array)
        .map(|names| names.iter().filter_map(Value::as_str).map(str::to_owned).collect())
        .filter(|names: &Vec<String>| !names.is_empty())
        .ok_or_else(|| Failure::Refused("the blocks to change are named under `blocks`".to_owned()))?;
    let wanted_doc = match other {
        Other::Snapshot(from) => sound(&unbase64_usual(from).ok_or_else(|| {
            Failure::Refused("the blocks are sent as a snapshot in base64 under `from`".to_owned())
        })?)?,
        Other::Read(old, reader) => reader(old.to_string().as_bytes()).map_err(Failure::Refused)?.0,
    };
    let changed = match said.get("suggested_by").and_then(Value::as_str) {
        Some(who) => super::blocks::suggested(&doc, registry, &wanted_doc, &names, who),
        None => super::blocks::with_blocks_from(&doc, registry, &wanted_doc, &names),
    }
    .map_err(Failure::Refused)?;
    let mut said = Map::new();
    said.insert("snapshot".to_owned(), Value::String(base64(&changed.snapshot())));
    let set_in = || set_in.clone().map_or_else(fonts, Ok);
    wanted(&changed, registry, profile, want, &set_in, &mut said)?;
    Ok(Value::Object(said).to_string().into_bytes())
}

/// Where `replace-blocks` takes the blocks from: a snapshot, or what the profile reads.
enum Other<'a> {
    Snapshot(&'a str),
    Read(&'a Value, &'a Arc<ed_bind_server::Reader>),
}

/// A document from a snapshot's bytes, if they are one an editor wrote.
fn sound(bytes: &[u8]) -> Result<Document, Failure> {
    let unsound = || Failure::Refused("not a document as an editor writes it out".to_owned());
    let doc = Document::from_snapshot(bytes).map_err(|_| unsound())?;
    doc.check().map_err(|_| unsound())?;
    Ok(doc)
}

/// The snapshot a request of JSON carries, in base64, under `snapshot`.
fn snapshot_in(input: &[u8]) -> Result<Vec<u8>, Failure> {
    let said: Value = serde_json::from_slice(input)
        .map_err(|_| Failure::Refused("a request that is no JSON".to_owned()))?;
    said.get("snapshot")
        .and_then(Value::as_str)
        .and_then(unbase64_usual)
        .ok_or_else(|| Failure::Refused("a snapshot is sent in base64 under `snapshot`".to_owned()))
}

/// A request of JSON.
fn request(input: &[u8]) -> Result<Value, Failure> {
    serde_json::from_slice(input).map_err(|_| Failure::Refused("a request that is no JSON".to_owned()))
}

/// The copy someone outside is handed ([`super::outsider_copy`]), with its fields filled as the profile
/// fills them and the clauses that were left taken out.
fn outsider(doc: &Document, registry: &Registry, fill: Fill) -> Result<Document, String> {
    let copy = super::outsider_copy(doc, registry, |tx| {
        fill(tx, registry);
        let left = super::left_clauses(tx.doc(), registry);
        super::take_out(tx, left);
    })?;
    if !super::left_clauses(&copy, registry).is_empty() {
        return Err("the copy still holds a clause that was left".to_owned());
    }
    Ok(copy)
}

/// Put what is wanted of a document into an answer.
fn wanted(
    doc: &Document,
    registry: &Registry,
    profile: &dyn Profile,
    want: &[String],
    fonts: FontsAt<'_>,
    said: &mut Map<String, Value>,
) -> Result<(), Failure> {
    for name in want {
        if let Some(value) = profile.answer(name, doc, fonts) {
            said.insert(name.clone(), value?);
            continue;
        }
        let value = match name.as_str() {
            "places" => super::placer(fonts()?, &profile.plugins())(doc),
            "text" => Value::String(ed_html::plain(&registry.prose(doc, super::a4()).body)),
            "html" => Value::String(ed_html::read(&registry.prose(doc, super::a4()).body)),
            question => {
                let told = registry
                    .ask(&Name::new(question), doc, &Args::new())
                    .ok_or_else(|| Failure::Refused(format!("a question nobody answers: {question}")))?;
                Value::Array(told.iter().map(|told| ed_bind_server::record(&told.said)).collect())
            }
        };
        said.insert(name.clone(), value);
    }
    Ok(())
}
