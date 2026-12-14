//! A command of the plugins run on a stored document, as an actor of its own, or as a suggestion that
//! actor makes: what the application, or a test of it, changes in a document without a page.

use ed_api::model::{AttrValue, Document, Op};
use ed_api::{Args, Registry, Tx};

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
    if suggest {
        let id = ed_api::base::ElemId::new(actor, next).map_err(|why| format!("{why}"))?;
        next = next.saturating_add(1);
        opened.push(Op::OpenSuggestion { id, data: None });
        under = Some(id);
    }
    let base = doc.apply_all(&opened).map_err(|why| format!("a suggestion cannot be opened: {why:?}"))?;
    let mut tx = Tx::new(registry.schema(), &[], actor, &base, next, None, under).within(registry);
    tx.run(command, args).map_err(|why| format!("{command} cannot be run: {why:?}"))?;
    registry.normalise(&mut tx).map_err(|why| format!("{command} cannot be run: {why:?}"))?;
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
        .map_err(|(why, _)| format!("{command} cannot be made: {why:?}"))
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
