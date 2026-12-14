//! What `ed-clm` does with one request: the verb and its options from the command line, the bytes it is
//! handed on its input, and the bytes it answers with — or why it would not, or could not.
//!
//! | Verb | Input | Answer |
//! | --- | --- | --- |
//! | `import [--want …]` | the old editor's JSON | `{"snapshot": base64, "left_out": {kind: times}, …wanted}` |
//! | `read --want …` | a snapshot's bytes | `{…wanted}` |
//! | `print pdf\|docx` | `{"snapshot": base64, …}` and how the file is wanted, as `POST …/pdf` took it | the file |
//! | `outsider` | `{"snapshot": base64, "values": {…}}` | the snapshot someone outside the workspace is handed |
//! | `run` | `{"snapshot": base64, "command": name, "args": {…}, "actor": n, "suggest": bool}` | the snapshot after the command (`crate::run`) |
//! | `replace-blocks [--want …]` | `{"snapshot": base64, "old": the old editor's JSON, "blocks": [name, …]}` | `{"snapshot": base64, …wanted}`: the named blocks as `old` has them (`crate::blocks`) |
//!
//! What may be wanted: `old` (the old editor's JSON), `text`, `html`, `places` (where fields stand on
//! the file's pages), or the name of anything a plugin answers (`fields`, `images`, `clauses`, …),
//! answered as its records. Fonts are read from `--fonts <directory>` by what lays a document out.
//!
//! The values of `outsider` are by field name: words, `null` to empty the field, or
//! `{"value": words | null, "reference_id": words | null}`.

use std::path::PathBuf;
use std::sync::Arc;

use ed_api::inline::Fonts;
use ed_api::model::Document;
use ed_api::{Args, Name, Registry};
use ed_bind_server::FileKind;
use ed_bind_server::pass::{base64, unbase64_usual};
use serde_json::{Map, Value};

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
    verb: String,
    kind: Option<String>,
    fonts: Option<PathBuf>,
    want: Vec<String>,
}

fn asked(args: &[String]) -> Result<Asked, Failure> {
    let wrong = |why: &str| {
        Failure::Failed(format!(
            "{why}; usage: ed-clm import|read|print pdf|docx|outsider|replace-blocks|run [--fonts <directory>] [--want a,b]"
        ))
    };
    let mut args = args.iter();
    let verb = args.next().ok_or_else(|| wrong("no verb"))?.clone();
    let mut asked = Asked { verb, kind: None, fonts: None, want: Vec::new() };
    while let Some(arg) = args.next() {
        match arg.as_str() {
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
    let registry = Registry::build(&ed_product_clm::plugins())
        .map_err(|why| Failure::Failed(format!("the plugins do not build: {why:?}")))?;
    let fonts_dir =
        || asked.fonts.as_deref().ok_or_else(|| Failure::Failed("no --fonts directory".to_owned()));
    let fonts = || fonts_dir().and_then(|dir| super::fonts(dir).map_err(Failure::Failed));
    match (asked.verb.as_str(), asked.kind.as_deref()) {
        ("import", None) => {
            let set_in = fonts()?;
            // Written again as the server wrote what it was sent: the ids the reader makes follow the text.
            let old: Value = serde_json::from_slice(input)
                .map_err(|why| Failure::Refused(format!("the old editor's JSON cannot be read: {why}")))?;
            let read = super::reader_in(Some(Arc::clone(&set_in)))(old.to_string().as_bytes());
            let (doc, left_out) = read.map_err(Failure::Refused)?;
            let mut said = Map::new();
            said.insert("snapshot".to_owned(), Value::String(base64(&doc.snapshot())));
            said.insert("left_out".to_owned(), serde_json::json!(left_out));
            wanted(&doc, &registry, &asked.want, &|| Ok(Arc::clone(&set_in)), &mut said)?;
            Ok(Value::Object(said).to_string().into_bytes())
        }
        ("read", None) => {
            let doc = sound(input)?;
            let mut said = Map::new();
            wanted(&doc, &registry, &asked.want, &fonts, &mut said)?;
            Ok(Value::Object(said).to_string().into_bytes())
        }
        ("print", Some(kind @ ("pdf" | "docx"))) => {
            let printer = super::printer(fonts_dir()?).map_err(Failure::Failed)?;
            let doc = sound(&snapshot_in(input)?)?;
            let kind = if kind == "pdf" { FileKind::Pdf } else { FileKind::Word };
            let wanted = ed_bind_server::wanted_of(input)
                .ok_or_else(|| Failure::Refused("a file is asked for as a POST for one asks".to_owned()))?;
            printer(&doc, &registry, &ed_bind_server::Wanted { kind, ..wanted }).map_err(Failure::Refused)
        }
        ("outsider", None) => {
            let doc = sound(&snapshot_in(input)?)?;
            let values = values_in(input)?;
            super::cleaned_copy(&doc, &registry, &values).map(|doc| doc.snapshot()).map_err(Failure::Refused)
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
        ("replace-blocks", None) => {
            let set_in = fonts()?;
            let doc = sound(&snapshot_in(input)?)?;
            let said: Value = serde_json::from_slice(input)
                .map_err(|_| Failure::Refused("a request that is no JSON".to_owned()))?;
            let old = said.get("old").filter(|old| old.is_object()).ok_or_else(|| {
                Failure::Refused("the blocks are sent as the old editor's JSON under `old`".to_owned())
            })?;
            let names: Vec<String> = said
                .get("blocks")
                .and_then(Value::as_array)
                .map(|names| names.iter().filter_map(Value::as_str).map(str::to_owned).collect())
                .filter(|names: &Vec<String>| !names.is_empty())
                .ok_or_else(|| {
                    Failure::Refused("the blocks to change are named under `blocks`".to_owned())
                })?;
            let read = super::reader_in(Some(Arc::clone(&set_in)))(old.to_string().as_bytes());
            let (wanted_doc, _) = read.map_err(Failure::Refused)?;
            let changed = super::blocks::with_blocks_from(&doc, &registry, &wanted_doc, &names)
                .map_err(Failure::Refused)?;
            let mut said = Map::new();
            said.insert("snapshot".to_owned(), Value::String(base64(&changed.snapshot())));
            wanted(&changed, &registry, &asked.want, &|| Ok(Arc::clone(&set_in)), &mut said)?;
            Ok(Value::Object(said).to_string().into_bytes())
        }
        (verb, kind) => Err(Failure::Failed(format!("no such verb: {verb} {}", kind.unwrap_or_default()))),
    }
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

/// What a request of JSON says to fill fields with, under `values`, by the fields' names.
fn values_in(input: &[u8]) -> Result<std::collections::BTreeMap<String, super::Filled>, Failure> {
    let said: Value = serde_json::from_slice(input)
        .map_err(|_| Failure::Refused("a request that is no JSON".to_owned()))?;
    let words = |value: Option<&Value>| match value {
        None | Some(Value::Null) => Some(None),
        Some(Value::String(text)) => Some(Some(text.clone())),
        Some(_) => None,
    };
    let filled = |value: &Value| match value {
        Value::Object(said) => Some(super::Filled {
            value: words(said.get("value"))?,
            reference: said
                .get("reference_id")
                .map(|reference| words(Some(reference)))
                .map_or(Some(None), |said| said.map(Some))?,
        }),
        other => Some(super::Filled { value: words(Some(other))?, reference: None }),
    };
    match said.get("values") {
        None | Some(Value::Null) => Ok(std::collections::BTreeMap::new()),
        Some(Value::Object(fields)) => fields
            .iter()
            .map(|(id, value)| Some((id.clone(), filled(value)?)))
            .collect::<Option<_>>()
            .ok_or_else(|| Failure::Refused("values are words, null, or {value, reference_id}".to_owned())),
        Some(_) => Err(Failure::Refused("values are an object by the fields' names".to_owned())),
    }
}

/// Put what is wanted of a document into an answer.
fn wanted(
    doc: &Document,
    registry: &Registry,
    want: &[String],
    fonts: &dyn Fn() -> Result<Arc<Fonts>, Failure>,
    said: &mut Map<String, Value>,
) -> Result<(), Failure> {
    for name in want {
        let value = match name.as_str() {
            "old" => super::writer_in(Some(fonts()?))(doc),
            "places" => super::placer(fonts()?)(doc),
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
