//! A command of the plugins run on a stored document, as an actor of its own, or as a suggestion that
//! actor makes: what the application, or a test of it, changes in a document without a page.

use std::sync::Arc;

use ed_api::model::{AttrValue, Document, Op};
use ed_api::{Applied, Args, Registry, Tx};

/// The actor the application's own changes are made as: one no page is ever given.
pub const APPLICATION: u64 = 1 << 62;

/// `doc` after `command` with `args`, run as `actor`: an open suggestion of that actor's with
/// `suggest`, as a page in suggesting mode makes one.
pub fn run(
    doc: &Document,
    registry: &Registry,
    actor: u64,
    command: &str,
    args: &Args,
    suggest: bool,
) -> Result<Document, String> {
    let ran = |tx: &mut Tx<'_>| {
        tx.run(command, args).map(|_| ()).map_err(|why| format!("{command} cannot be run: {why:?}"))
    };
    change(doc, registry, actor, suggest.then_some(""), ran)
}

/// `doc` after what `made` does, as `actor`: with `suggest`, an open suggestion of that actor's,
/// said to be made by whom `suggest` names, where it names anyone.
pub fn change(
    doc: &Document,
    registry: &Registry,
    actor: u64,
    suggest: Option<&str>,
    made: impl FnOnce(&mut Tx<'_>) -> Result<(), String>,
) -> Result<Document, String> {
    let actor = ed_api::base::ActorId::new(actor);
    let mut next = 1_u64;
    Document::from_snapshot_observing(&doc.snapshot(), |seen, end| {
        if seen == actor {
            next = next.max(end);
        }
    })
    .map_err(|why| format!("the document cannot be read again: {why}"))?;
    let mut opened = Vec::new();
    let mut under = None;
    if let Some(who) = suggest {
        let id = ed_api::base::ElemId::new(actor, next).map_err(|why| format!("{why}"))?;
        next = next.saturating_add(1);
        let data = (!who.is_empty()).then(|| AttrValue::Str(who.into()));
        opened.push(Op::OpenSuggestion { id, data });
        under = Some(id);
    }
    let base = doc.apply_all(&opened).map_err(|why| format!("a suggestion cannot be opened: {why:?}"))?;
    let mut tx = Tx::new(registry.schema(), &[], actor, &base, next, None, under).within(registry);
    made(&mut tx)?;
    registry.normalise(&mut tx).map_err(|why| format!("the change cannot be made: {why:?}"))?;
    let ops = tx.finish().ops;
    let ops: Vec<Op> = match under {
        None => ops,
        Some(id) => ops
            .into_iter()
            .map(|op| match op {
                plain @ (Op::Materialise { .. }
                | Op::PutRange { .. }
                | Op::SetRangeData { .. }
                | Op::OpenSuggestion { .. }
                | Op::Suggest { .. }
                | Op::Resolve { .. }
                | Op::Reopen { .. }
                | Op::Retract { .. }) => plain,
                other => Op::Suggest { id, op: Box::new(other) },
            })
            .collect(),
    };
    let all: Vec<Op> = opened.into_iter().chain(ops).collect();
    doc.apply_txn(actor, &all, &ed_api::model::AllowAll, 1)
        .map_err(|(why, _)| format!("the change cannot be made: {why:?}"))
}

/// What a request of JSON says a command is told: words, whole numbers and yes or no, by name.
pub fn args_of(said: Option<&serde_json::Value>) -> Option<Args> {
    let mut args = Args::new();
    for (name, value) in said.and_then(serde_json::Value::as_object).into_iter().flatten() {
        let value = match value {
            serde_json::Value::String(text) => AttrValue::Str(text.as_str().into()),
            serde_json::Value::Bool(yes) => AttrValue::Bool(*yes),
            serde_json::Value::Number(number) => AttrValue::Int(number.as_i64()?),
            serde_json::Value::Null => AttrValue::Null,
            _ => return None,
        };
        args = args.with(name, value);
    }
    Some(args)
}

/// `doc` with the application's notes written as comments, each with its answers: on its words in
/// the one block it names (`ref`, and `from` and `to` or `quote` with `before`, `after` and `near`,
/// as `add-comment` takes them). One whose words are gone, or that names no block, is about the
/// document's first words, and says `unplaced` there where it says that.
pub fn noted(doc: &Document, registry: &Registry, notes: &[serde_json::Value]) -> Result<Document, String> {
    const PLACE: [&str; 8] = ["ref", "from", "to", "quote", "before", "after", "near", "length"];
    let bad = || "a note is said as words, whole numbers and answers".to_owned();
    let word = |text: &str| AttrValue::Str(text.into());
    change(doc, registry, APPLICATION, None, |tx| {
        for note in notes {
            let said = |key: &str| note.get(key).and_then(serde_json::Value::as_str).unwrap_or_default();
            let mut placed = Applied::NotApplicable;
            if note.get("ref").is_some() {
                let place: serde_json::Map<_, _> = PLACE
                    .iter()
                    .filter_map(|key| Some(((*key).to_owned(), note.get(*key)?.clone())))
                    .collect();
                let args = args_of(Some(&serde_json::Value::Object(place))).ok_or_else(bad)?;
                let args = args.with("here", AttrValue::Bool(true)).with("who", word(said("who")));
                placed = tx
                    .run("add-comment", &args.with("text", word(said("text"))))
                    .unwrap_or(Applied::NotApplicable);
            }
            if placed == Applied::NotApplicable {
                let first = ed_api::text_blocks(tx.doc()).into_iter().find_map(|block| {
                    let long = tx.doc().text(block.id())?.encode_utf16().count();
                    (long > 0).then(|| (block.id().to_string(), i64::try_from(long).unwrap_or(i64::MAX)))
                });
                let Some((block, long)) = first else { continue };
                let text = Some(said("unplaced")).filter(|text| !text.is_empty()).unwrap_or(said("text"));
                let args = Args::new().with("ref", word(&block)).with("from", AttrValue::Int(0));
                let args = args.with("to", AttrValue::Int(long)).with("who", word(said("who")));
                tx.run("add-comment", &args.with("text", word(text))).map_err(|why| format!("{why:?}"))?;
            }
            let told =
                registry.ask(&ed_api::Name::new("comments"), tx.doc(), &Args::new()).unwrap_or_default();
            let Some(AttrValue::Str(id)) = told
                .iter()
                .rev()
                .find(|one| one.said.get("re").is_none())
                .and_then(|one| one.said.get("id"))
                .cloned()
            else {
                continue;
            };
            for answer in note.get("answers").and_then(serde_json::Value::as_array).into_iter().flatten() {
                let said =
                    |key: &str| answer.get(key).and_then(serde_json::Value::as_str).unwrap_or_default();
                let args =
                    Args::new().with("id", AttrValue::Str(Arc::clone(&id))).with("who", word(said("who")));
                tx.run("reply-comment", &args.with("text", word(said("text"))))
                    .map_err(|why| format!("{why:?}"))?;
            }
        }
        Ok(())
    })
}
