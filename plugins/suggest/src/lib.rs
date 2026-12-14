//! Suggestions told and answered. The core keeps what was written under a suggestion and what it
//! proposes to take out; this says which are open, with their words, and accepts or rejects them.

use std::sync::Arc;

use ed_api::base::{ActorId, ElemId, IdRange, IdRangeSet};
use ed_api::display::Color;
use ed_api::model::{
    Anchor, AttrValue, Body, Did, Document, NodeId, Op, OpId, Outcome, Proposed, Side, Status, Suggestion,
    SuggestionId, TextRun, UNSEQUENCED,
};
use ed_api::{Applied, Args, CommandError, Laid, Name, Plugin, RegisterError, Registrar, Told, Tx};

pub const ID: &str = "suggest";

/// A question: every suggestion that is open and holds something, oldest first — its `id`, `who` made
/// it if it says and the `color` that maker's suggestions are shown in (red, green, blue and how much
/// is let through, in one number), the text it wrote (`inserted`), the text it would take out (`deleted`), how many
/// blocks it would join to the one before (`joins`), and whether it changed anything else
/// (`changed`): a look, a setting, a block split. Asked with `id`: only that one. Each record is about
/// the first place the suggestion touches, so whoever lays the document out adds where it stands.
/// With `all`, those answered too, with the words they had: each told as `answered` (`accepted` or
/// `rejected`), `by` the number of the one who answered and, once the server ordered it, the `seq` of
/// the commit that did.
pub const SUGGESTIONS: &str = "suggestions";
/// Accept the suggestion of this `id`, or with no id every open one: what it proposed is done.
pub const ACCEPT: &str = "accept-suggestion";
/// Reject the suggestion of this `id`, or with no id every open one: what it did is taken back.
pub const REJECT: &str = "reject-suggestion";
/// Open the answered suggestion of this `id` again: what answering it did is taken back.
pub const REOPEN: &str = "reopen-suggestion";

/// Behind what a maker who gave no name wrote, and behind what they would take out.
pub const WROTE: u32 = 0x2F9E_4455;
pub const TAKES: u32 = 0xE031_3144;
/// Where a suggestion would join a block to the one before.
pub const JOINS: u32 = 0xE031_31FF;

/// What open suggestions wrote and would take out, for everyone's pages. A maker who gave a name has
/// a colour of their own, fainter behind what would go; what would go has a line through it.
fn laid(doc: &Document) -> Vec<Laid> {
    let mut found = Vec::new();
    let mut joined = Vec::new();
    for (_, suggestion) in doc.suggestions().filter(|(_, found)| found.status == Status::Open) {
        let (wrote, takes) = match &suggestion.data {
            Some(AttrValue::Str(who)) => {
                let own = tint(who) & !0xFF;
                (own | (WROTE & 0xFF), own | (TAKES & 0xFF))
            }
            _ => (WROTE, TAKES),
        };
        let mut cover = |elems: &IdRangeSet, color: u32, struck: bool| {
            for range in elems.iter() {
                for (piece, _) in doc.char_props(range) {
                    let first = ElemId::new(piece.actor, piece.start);
                    let last = ElemId::new(piece.actor, piece.end.saturating_sub(1));
                    if let (Ok(first), Ok(last)) = (first, last) {
                        let (from, to) = (Anchor::Elem(first, Side::Before), Anchor::Elem(last, Side::After));
                        found.push(Laid { from, to, color: Color(color), struck });
                    }
                }
            }
        };
        cover(&suggestion.inserted(), wrote, false);
        for proposed in &suggestion.proposed {
            match proposed {
                Proposed::Delete(elems) => cover(elems, takes, true),
                Proposed::Join(block) => joined.push(Anchor::Start(*block)),
            }
        }
    }
    found.extend(joined.into_iter().map(|at| Laid { from: at, to: at, color: Color(JOINS), struck: false }));
    found
}

/// The colours makers are told apart by, as red, green and blue.
const HUES: [u32; 8] =
    [0x1C_7ED6, 0xAE_3EC9, 0xF7_6707, 0x0C_A678, 0xD6_336C, 0x70_48E8, 0x74_B816, 0xF5_9F00];

/// The colour of a maker's suggestions, as red, green, blue and nothing let through: the same name
/// has the same colour on every page and in every document, so a panel beside the pages can match.
pub fn tint(who: &str) -> u32 {
    let mixed =
        who.bytes().fold(0x811C_9DC5_u32, |mixed, byte| (mixed ^ u32::from(byte)).wrapping_mul(0x0100_0193));
    let hue = HUES.get(usize::try_from(mixed % 8).unwrap_or(0)).copied().unwrap_or(0);
    hue << 8 | 0xFF
}

/// The name a suggestion is known by outside: the two numbers of its id.
pub fn name(id: SuggestionId) -> String {
    format!("{}.{}", id.actor().get(), id.counter())
}

/// The suggestion a name is of, if it is such a name.
pub fn named(name: &str) -> Option<SuggestionId> {
    let (actor, counter) = name.split_once('.')?;
    ElemId::new(ActorId::new(actor.parse().ok()?), counter.parse().ok()?).ok()
}

/// The letters of one piece of text, where the document shows it or `answer` took it out.
fn letters(doc: &Document, piece: IdRange, answer: Option<OpId>) -> Option<String> {
    let first = ElemId::new(piece.actor, piece.start).ok()?;
    let node = doc.node(doc.container_of(first)?)?;
    let Body::Inline(runs) = node.body() else {
        return None;
    };
    let holds = |run: &&TextRun| {
        run.actor() == piece.actor
            && run.start() <= piece.start
            && piece.start < run.start().saturating_add(run.len())
    };
    let run = runs.iter().find(holds)?;
    let shown = run.is_live() || answer.is_some_and(|answer| run.deleted_by().iter().any(|op| op == answer));
    let skip = usize::try_from(piece.start.checked_sub(run.start())?).ok()?;
    shown.then(|| run.text().chars().skip(skip).take(usize::try_from(piece.len()).unwrap_or(0)).collect())
}

/// The characters of a set of ids that the document shows, or that `answer` took out: their text,
/// and the block and the place the first of them stands at.
fn shown(doc: &Document, elems: &IdRangeSet, answer: Option<OpId>) -> (String, Option<(NodeId, u64)>) {
    let run = |piece: IdRange| {
        let start = Anchor::Elem(ElemId::new(piece.actor, piece.start).ok()?, Side::Before);
        let at = doc.anchor_offset(&start)?;
        Some((doc.position(&start)?, letters(doc, piece, answer)?, at.container, at.offset))
    };
    let mut pieces = Vec::new();
    for range in elems.iter() {
        // What was written and taken out again is not shown: it has no words to tell.
        pieces.extend(doc.char_props(range).into_iter().filter_map(|(piece, _)| run(piece)));
    }
    // Told as they are read: in the order they stand in the document, whoever wrote which first.
    pieces.sort_by(|one, other| one.0.cmp(&other.0));
    let first = pieces.first().map(|(_, _, node, offset)| (*node, *offset));
    (pieces.into_iter().map(|(_, words, ..)| words).collect(), first)
}

/// What one suggestion is told as; `None` for one that holds nothing.
fn told_of(doc: &Document, id: SuggestionId, suggestion: &Suggestion) -> Option<Told> {
    let word = |text: &str| AttrValue::Str(Arc::from(text));
    let answered = match suggestion.status {
        Status::Open => None,
        Status::Accepted { op, seq } => Some(("accepted", op, seq)),
        Status::Rejected { op, seq } => Some(("rejected", op, seq)),
    };
    let answer = answered.map(|(_, op, _)| op);
    let (inserted, wrote_at) = shown(doc, &suggestion.inserted(), answer);
    let mut deleted = String::new();
    let mut takes_at = None;
    let mut joins = Vec::new();
    for proposed in &suggestion.proposed {
        match proposed {
            Proposed::Delete(elems) => {
                let (text, at) = shown(doc, elems, answer);
                deleted.push_str(&text);
                takes_at = takes_at.or(at);
            }
            Proposed::Join(block) => joins.push(*block),
        }
    }
    // Writing is no change of what was there, and neither is taking out again what the
    // suggestion itself wrote: only its own words went.
    let own = suggestion.inserted();
    let mine = |elems: &IdRangeSet| {
        elems.iter().all(|range| {
            let mut left = IdRangeSet::new();
            left.insert(range);
            own.iter().for_each(|written| left.remove(written));
            left.is_empty()
        })
    };
    let wrote = |did: &Did| match did {
        Did::Visibility { op: None, deleted: false, .. } => true,
        Did::Visibility { op: Some(_), deleted: true, elems } => mine(elems),
        _ => false,
    };
    let changed = suggestion.done.iter().any(|did| !wrote(did));
    if inserted.is_empty() && deleted.is_empty() && joins.is_empty() && !changed {
        return None;
    }
    let mut said = Args::new().with("id", word(&name(id))).with("inserted", word(&inserted));
    said = said.with("deleted", word(&deleted)).with("changed", AttrValue::Bool(changed));
    said = said.with("joins", AttrValue::Int(i64::try_from(joins.len()).unwrap_or(i64::MAX)));
    if let Some(AttrValue::Str(who)) = &suggestion.data {
        said = said.with("who", AttrValue::Str(Arc::clone(who)));
        said = said.with("color", AttrValue::Int(i64::from(tint(who))));
    }
    if let Some((how, op, seq)) = answered {
        said = said.with("answered", word(how));
        said = said.with("by", AttrValue::Int(i64::try_from(op.actor().get()).unwrap_or(i64::MAX)));
        if seq != UNSEQUENCED {
            said = said.with("seq", AttrValue::Int(i64::try_from(seq).unwrap_or(i64::MAX)));
        }
    }
    let at = wrote_at.or(takes_at).or_else(|| joins.first().map(|block| (*block, 0)));
    Some(Told { object: false, said, at, of: None })
}

/// The answer to `SUGGESTIONS`.
fn told(doc: &Document, args: &Args) -> Vec<Told> {
    let only = match args.get("id") {
        Some(AttrValue::Str(name)) => Some(named(name)),
        _ => None,
    };
    let all = matches!(args.get("all"), Some(AttrValue::Bool(true)));
    let open = doc.suggestions().filter(|(_, suggestion)| all || suggestion.status == Status::Open);
    let asked = open.filter(|(id, _)| only.is_none_or(|only| only == Some(*id)));
    asked.filter_map(|(id, suggestion)| told_of(doc, id, suggestion)).collect()
}

/// Accept or reject the suggestion a command names, or every open one where it names none.
fn resolve(tx: &mut Tx<'_>, args: &Args, accept: bool) -> Result<Applied, CommandError> {
    let bad = || CommandError::BadArg(Arc::from("id"));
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
    // One that is closed already is left as it was answered: the first answer stands.
    let mut done = false;
    for id in ids {
        let op = tx.fresh(1)?;
        done |= tx.push(Op::Resolve { op, id, accept })? == Outcome::Applied;
    }
    Ok(if done { Applied::Yes } else { Applied::NotApplicable })
}

fn reopen(tx: &mut Tx<'_>, args: &Args) -> Result<Applied, CommandError> {
    let id = named(args.str("id")?).filter(|id| tx.doc().suggestion(*id).is_some());
    let id = id.ok_or_else(|| CommandError::BadArg(Arc::from("id")))?;
    let op = tx.fresh(1)?;
    Ok(if tx.push(Op::Reopen { op, id })? == Outcome::Applied {
        Applied::Yes
    } else {
        Applied::NotApplicable
    })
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
        r.command(&Name::new(REOPEN), reopen)?;
        r.lays_over(laid);
        Ok(())
    }
}
