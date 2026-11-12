//! Suggestions told and answered. The core keeps what was written under a suggestion and what it
//! proposes to take out; this says which are open, with their words, and accepts or rejects them.

use std::sync::Arc;

use ed_api::base::{ActorId, ElemId, IdRange, IdRangeSet};
use ed_api::model::{
    Anchor, AttrValue, Did, Document, NodeId, Op, Proposed, Side, Status, Suggestion, SuggestionId,
};
use ed_api::{Applied, Args, CommandError, Name, Plugin, RegisterError, Registrar, Told, Tx};

pub const ID: &str = "suggest";

/// A question: every suggestion that is open and holds something, oldest first — its `id`, `who` made
/// it if it says, the text it wrote (`inserted`), the text it would take out (`deleted`), how many
/// blocks it would join to the one before (`joins`), and whether it changed anything else
/// (`changed`): a look, a setting, a block split. Asked with `id`: only that one. Each record is about
/// the first place the suggestion touches, so whoever lays the document out adds where it stands.
pub const SUGGESTIONS: &str = "suggestions";
/// Accept the suggestion of this `id`, or with no id every open one: what it proposed is done.
pub const ACCEPT: &str = "accept-suggestion";
/// Reject the suggestion of this `id`, or with no id every open one: what it did is taken back.
pub const REJECT: &str = "reject-suggestion";

/// The name a suggestion is known by outside: the two numbers of its id.
pub fn name(id: SuggestionId) -> String {
    format!("{}.{}", id.actor().get(), id.counter())
}

/// The suggestion a name is of, if it is such a name.
pub fn named(name: &str) -> Option<SuggestionId> {
    let (actor, counter) = name.split_once('.')?;
    ElemId::new(ActorId::new(actor.parse().ok()?), counter.parse().ok()?).ok()
}

/// The characters of a set of ids that the document shows: their text, and the block and the place
/// the first of them stands at.
fn shown(doc: &Document, elems: &IdRangeSet) -> (String, Option<(NodeId, u64)>) {
    let mut text = String::new();
    let mut first = None;
    let run = |piece: IdRange| {
        let start = ElemId::new(piece.actor, piece.start).ok()?;
        let at = doc.anchor_offset(&Anchor::Elem(start, Side::Before))?;
        let units: Vec<u16> = doc.text(at.container)?.encode_utf16().collect();
        let from = usize::try_from(at.offset).ok()?;
        let taken = units.get(from..from.checked_add(usize::try_from(piece.len()).ok()?)?)?;
        Some((String::from_utf16_lossy(taken), at.container, at.offset))
    };
    for range in elems.iter() {
        for (piece, _) in doc.char_props(range) {
            if let Some((words, node, offset)) = run(piece) {
                text.push_str(&words);
                first = first.or(Some((node, offset)));
            }
        }
    }
    (text, first)
}

/// What one open suggestion is told as; `None` for one that holds nothing.
fn told_of(doc: &Document, id: SuggestionId, suggestion: &Suggestion) -> Option<Told> {
    let word = |text: &str| AttrValue::Str(Arc::from(text));
    let (inserted, wrote_at) = shown(doc, &suggestion.inserted());
    let mut deleted = String::new();
    let mut takes_at = None;
    let mut joins = Vec::new();
    for proposed in &suggestion.proposed {
        match proposed {
            Proposed::Delete(elems) => {
                let (text, at) = shown(doc, elems);
                deleted.push_str(&text);
                takes_at = takes_at.or(at);
            }
            Proposed::Join(block) => joins.push(*block),
        }
    }
    let wrote = |did: &Did| matches!(did, Did::Visibility { op: None, deleted: false, .. });
    let changed = suggestion.done.iter().any(|did| !wrote(did));
    if inserted.is_empty() && deleted.is_empty() && joins.is_empty() && !changed {
        return None;
    }
    let mut said = Args::new().with("id", word(&name(id))).with("inserted", word(&inserted));
    said = said.with("deleted", word(&deleted)).with("changed", AttrValue::Bool(changed));
    said = said.with("joins", AttrValue::Int(i64::try_from(joins.len()).unwrap_or(i64::MAX)));
    if let Some(AttrValue::Str(who)) = &suggestion.data {
        said = said.with("who", AttrValue::Str(Arc::clone(who)));
    }
    let at = wrote_at.or(takes_at).or_else(|| joins.first().map(|block| (*block, 0)));
    Some(Told { said, at, of: None })
}

/// The answer to `SUGGESTIONS`.
fn told(doc: &Document, args: &Args) -> Vec<Told> {
    let only = match args.get("id") {
        Some(AttrValue::Str(name)) => Some(named(name)),
        _ => None,
    };
    let open = doc.suggestions().filter(|(_, suggestion)| suggestion.status == Status::Open);
    let asked = open.filter(|(id, _)| only.is_none_or(|only| only == Some(*id)));
    asked.filter_map(|(id, suggestion)| told_of(doc, id, suggestion)).collect()
}

/// Accept or reject the suggestion a command names, or every open one where it names none.
fn resolve(tx: &mut Tx<'_>, args: &Args, accept: bool) -> Result<Applied, CommandError> {
    let bad = || CommandError::BadArg(Arc::from("id"));
    let open = |doc: &Document, id: SuggestionId| {
        doc.suggestion(id).is_some_and(|suggestion| suggestion.status == Status::Open)
    };
    let ids: Vec<SuggestionId> = match args.get("id") {
        None | Some(AttrValue::Null) => tx
            .doc()
            .suggestions()
            .filter(|(_, found)| found.status == Status::Open)
            .map(|(id, _)| id)
            .collect(),
        Some(AttrValue::Str(name)) => {
            let id = named(name).ok_or_else(bad)?;
            if tx.doc().suggestion(id).is_none() {
                return Err(bad());
            }
            vec![id]
        }
        Some(_) => return Err(bad()),
    };
    let mut done = false;
    for id in ids {
        if open(tx.doc(), id) {
            let op = tx.fresh(1)?;
            tx.push(Op::Resolve { op, id, accept })?;
            done = true;
        }
    }
    Ok(if done { Applied::Yes } else { Applied::NotApplicable })
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Suggest;

pub fn plugin() -> Arc<dyn Plugin> {
    Arc::new(Suggest)
}

impl Plugin for Suggest {
    fn id(&self) -> Name {
        Name::new(ID)
    }

    fn register(&self, r: &mut Registrar<'_>) -> Result<(), RegisterError> {
        r.answer(&Name::new(SUGGESTIONS), told)?;
        r.command(&Name::new(ACCEPT), |tx, args| resolve(tx, args, true))?;
        r.command(&Name::new(REJECT), |tx, args| resolve(tx, args, false))?;
        Ok(())
    }
}
