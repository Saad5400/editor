//! Comments: notes anchored to a stretch of text. Each is a range the core keeps on its text while
//! everyone writes; what it says — who wrote it, what it answers, its words — is the range's data.
//! A comment is no part of the text and changes nothing in it.

use std::sync::Arc;

use ed_api::base::{ActorId, ElemId, IdRangeSet};
use ed_api::display::Color;
use ed_api::model::{Anchor, AttrValue, Document, Op, Range, RangeId, RangeKind, Side};
use ed_api::{
    Applied, Args, CommandError, Laid, Name, Plugin, RegisterError, Registrar, Told, Tx, range_kind,
};

pub const ID: &str = "comment";
/// The kind of range a comment is.
pub const RANGE: &str = "comment";

/// A question: every comment that stands, oldest first — its `id`, `who` wrote it, its `text`, the
/// comment it answers (`re`) if it is an answer, and the words of the document it is about
/// (`about`). Asked with `id`: only that one and its answers. Each record is about the place its
/// comment starts at, so whoever lays the document out adds where it stands.
pub const COMMENTS: &str = "comments";
/// Write a comment about what is picked: `text`, and `who` writes it. Nothing picked, no comment.
pub const ADD_COMMENT: &str = "add-comment";
/// Answer the comment of this `id`: `text`, and `who` writes it. The answer is about the same words.
pub const REPLY_COMMENT: &str = "reply-comment";
/// Make the comment of this `id` say `text` instead.
pub const EDIT_COMMENT: &str = "edit-comment";
/// Take the comment of this `id` away, and with it the answers to it: what a thread that is settled
/// is done with.
pub const REMOVE_COMMENT: &str = "remove-comment";

/// Say that the thread of the comment of this `id` is settled: it is kept and still told, as
/// `settled`, and its words in the text are coloured no longer.
pub const SETTLE_COMMENT: &str = "settle-comment";
/// Open a settled thread again.
pub const REOPEN_COMMENT: &str = "reopen-comment";
/// What a settled thread's first comment says after the name of what it answers.
const SETTLED: &str = ";settled";

/// The colour behind text a comment is about.
pub const ABOUT: Color = Color(0xFFD4_3B55);
/// The longest comment, and the longest name of who wrote one, in bytes.
const LONGEST: (usize, usize) = (8000, 200);

fn kind() -> RangeKind {
    range_kind(&Name::new(RANGE))
}

/// The name a comment is known by outside: the two numbers of its id.
pub fn name(id: RangeId) -> String {
    format!("{}.{}", id.actor().get(), id.counter())
}

fn named(name: &str) -> Option<RangeId> {
    let (actor, counter) = name.split_once('.')?;
    ElemId::new(ActorId::new(actor.parse().ok()?), counter.parse().ok()?).ok()
}

/// What a comment says, as it is kept: who wrote it, on a line; the name of the comment it answers,
/// on a line, or an empty line; then its words.
fn kept(who: &str, re: Option<RangeId>, text: &str) -> AttrValue {
    AttrValue::Str(Arc::from(format!("{who}\n{}\n{text}", re.map(name).unwrap_or_default())))
}

/// Whether a comment says its thread is settled.
fn is_settled(range: &Range) -> bool {
    let Some(AttrValue::Str(data)) = &range.data else {
        return false;
    };
    data.split('\n').nth(1).is_some_and(|line| line.ends_with(SETTLED))
}

/// Settle the thread a command names, or open it again.
fn settle(tx: &mut Tx<'_>, args: &Args, settled: bool) -> Result<Applied, CommandError> {
    let (asked_id, range) = asked(tx.doc(), args)?;
    // The thread's first comment says it for the thread.
    let first = said(range).and_then(|(_, re, _)| re).unwrap_or(asked_id);
    let Some(range) = tx.doc().range(first).filter(|range| range.is_live()) else {
        return Ok(Applied::NotApplicable);
    };
    let Some((who, re, text)) = said(range) else {
        return Ok(Applied::NotApplicable);
    };
    if is_settled(range) == settled {
        return Ok(Applied::NotApplicable);
    }
    let mark = if settled { SETTLED } else { "" };
    let data = format!("{who}\n{}{mark}\n{text}", re.map(name).unwrap_or_default());
    let op = tx.fresh(1)?;
    tx.push(Op::SetRangeData { op, id: first, data: Some(AttrValue::Str(Arc::from(data))) })?;
    Ok(Applied::Yes)
}

/// What a comment says, read back: who, what it answers, its words. `None` for data that is no
/// comment's.
fn said(range: &Range) -> Option<(&str, Option<RangeId>, &str)> {
    let Some(AttrValue::Str(data)) = &range.data else {
        return None;
    };
    let (who, rest) = data.split_once('\n')?;
    let (re, text) = rest.split_once('\n')?;
    Some((who, named(re.strip_suffix(SETTLED).unwrap_or(re)), text))
}

/// The comments that stand, in the order they were made.
fn standing(doc: &Document) -> impl Iterator<Item = (RangeId, &Range)> {
    doc.ranges_of(kind()).filter(|(_, range)| range.is_live() && said(range).is_some())
}

/// The words of the document between two places: of one block, or of every block of text from
/// the first place's to the second's, a line each.
fn between(doc: &Document, from: &Anchor, to: &Anchor) -> Option<String> {
    let (start, end) = (doc.anchor_offset(from)?, doc.anchor_offset(to)?);
    let part = |node, first: Option<u64>, last: Option<u64>| {
        let units: Vec<u16> = doc.text(node)?.encode_utf16().collect();
        let first = usize::try_from(first.unwrap_or(0)).ok()?;
        let last = last.map_or(Some(units.len()), |last| usize::try_from(last).ok())?;
        Some(String::from_utf16_lossy(units.get(first..last.max(first))?))
    };
    if end.container == start.container {
        return part(start.container, Some(start.offset), Some(end.offset));
    }
    // The blocks between the two, as they are read; where the second is not found after the
    // first — a place in what was taken out — the words are the first block's to its end.
    let blocks = ed_api::text_blocks(doc);
    let at = |node| blocks.iter().position(|block| block.id() == node);
    let Some((first, last)) = at(start.container).zip(at(end.container)).filter(|(first, last)| first < last)
    else {
        return part(start.container, Some(start.offset), None);
    };
    let mut lines = vec![part(start.container, Some(start.offset), None)?];
    for block in blocks.get(first.saturating_add(1)..last).unwrap_or_default() {
        lines.push(part(block.id(), None, None)?);
    }
    lines.push(part(end.container, None, Some(end.offset))?);
    Some(lines.join("\n"))
}

/// The answer to `COMMENTS`.
fn told(doc: &Document, args: &Args) -> Vec<Told> {
    let only = match args.get("id") {
        Some(AttrValue::Str(asked)) => Some(named(asked)),
        _ => None,
    };
    let word = |text: &str| AttrValue::Str(Arc::from(text));
    let mut found = Vec::new();
    for (id, range) in standing(doc) {
        let Some((who, re, text)) = said(range) else { continue };
        if only.is_some_and(|only| only != Some(id) && only != re) {
            continue;
        }
        let about = between(doc, &range.start, &range.end).unwrap_or_default();
        let mut record =
            Args::new().with("id", word(&name(id))).with("who", word(who)).with("text", word(text));
        record = record.with("about", word(&about));
        if let Some(re) = re {
            record = record.with("re", word(&name(re)));
        }
        if is_settled(range) {
            record = record.with("settled", AttrValue::Bool(true));
        }
        let at = doc.anchor_offset(&range.start).map(|at| (at.container, at.offset));
        found.push(Told { said: record, at, of: None });
    }
    found
}

/// Words a comment may be made of: some, not too many, nothing that steers but line ends and tabs.
fn words<'a>(args: &'a Args, key: &str, most: usize, may_be_empty: bool) -> Result<&'a str, CommandError> {
    let bad = || CommandError::BadArg(Arc::from(key));
    let text = match args.get(key) {
        Some(AttrValue::Str(text)) => &**text,
        None | Some(AttrValue::Null) if may_be_empty => "",
        _ => return Err(bad()),
    };
    let plain = text.chars().all(|c| !c.is_control() || (key == "text" && matches!(c, '\n' | '\t')));
    let fits = text.len() <= most && (may_be_empty || !text.trim().is_empty());
    if plain && fits { Ok(text) } else { Err(bad()) }
}

/// The comment a command names, if it stands.
fn asked<'a>(doc: &'a Document, args: &Args) -> Result<(RangeId, &'a Range), CommandError> {
    let bad = || CommandError::BadArg(Arc::from("id"));
    let id = named(args.str("id")?).ok_or_else(bad)?;
    let range = doc.range(id).filter(|range| range.kind == kind() && range.is_live()).ok_or_else(bad)?;
    Ok((id, range))
}

fn add(tx: &mut Tx<'_>, args: &Args) -> Result<Applied, CommandError> {
    let (text, who) = (words(args, "text", LONGEST.0, false)?, words(args, "who", LONGEST.1, true)?);
    // From the first character picked to the last, whatever blocks lie between.
    let picked: Vec<_> = tx.spans().into_iter().filter(|(_, from, to)| to > from).collect();
    let (Some((first, from, _)), Some((last, _, to))) = (picked.first().copied(), picked.last().copied())
    else {
        return Ok(Applied::NotApplicable);
    };
    let doc = tx.doc();
    let ends = doc.anchor_at(first, from, Side::Before).zip(doc.anchor_at(last, to, Side::After));
    let Some((start, end)) = ends else {
        return Ok(Applied::NotApplicable);
    };
    let id = tx.fresh(1)?;
    tx.push(Op::PutRange { id, kind: kind(), start, end, data: Some(kept(who, None, text)) })?;
    Ok(Applied::Yes)
}

fn reply(tx: &mut Tx<'_>, args: &Args) -> Result<Applied, CommandError> {
    let (text, who) = (words(args, "text", LONGEST.0, false)?, words(args, "who", LONGEST.1, true)?);
    let (first, range) = asked(tx.doc(), args)?;
    // An answer to an answer is an answer to the comment that one answers.
    let re = said(range).and_then(|(_, re, _)| re).unwrap_or(first);
    let (start, end) = (range.start, range.end);
    let id = tx.fresh(1)?;
    tx.push(Op::PutRange { id, kind: kind(), start, end, data: Some(kept(who, Some(re), text)) })?;
    Ok(Applied::Yes)
}

fn edit(tx: &mut Tx<'_>, args: &Args) -> Result<Applied, CommandError> {
    let text = words(args, "text", LONGEST.0, false)?;
    let (id, range) = asked(tx.doc(), args)?;
    let Some((who, re, old)) = said(range) else {
        return Ok(Applied::NotApplicable);
    };
    if old == text {
        return Ok(Applied::NotApplicable);
    }
    // What else the comment says — that its thread is settled — stays.
    let mark = if is_settled(range) { SETTLED } else { "" };
    let data =
        Some(AttrValue::Str(Arc::from(format!("{who}\n{}{mark}\n{text}", re.map(name).unwrap_or_default()))));
    let op = tx.fresh(1)?;
    tx.push(Op::SetRangeData { op, id, data })?;
    Ok(Applied::Yes)
}

fn remove(tx: &mut Tx<'_>, args: &Args) -> Result<Applied, CommandError> {
    let (id, _) = asked(tx.doc(), args)?;
    let answers =
        standing(tx.doc()).filter(|(_, range)| said(range).is_some_and(|(_, re, _)| re == Some(id)));
    let mut gone = IdRangeSet::new();
    for one in core::iter::once(id).chain(answers.map(|(answer, _)| answer)) {
        gone.insert(ed_api::base::IdRange {
            actor: one.actor(),
            start: one.counter(),
            end: one.counter().saturating_add(1),
        });
    }
    let op = tx.fresh(1)?;
    tx.push(Op::Delete { op, elems: gone })?;
    Ok(Applied::Yes)
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Comment;

pub fn plugin() -> Arc<dyn Plugin> {
    Arc::new(Comment)
}

impl Plugin for Comment {
    fn id(&self) -> Name {
        Name::new(ID)
    }

    fn register(&self, r: &mut Registrar<'_>) -> Result<(), RegisterError> {
        r.range(&Name::new(RANGE))?;
        r.answer(&Name::new(COMMENTS), told)?;
        r.command(&Name::new(ADD_COMMENT), add)?;
        r.command(&Name::new(REPLY_COMMENT), reply)?;
        r.command(&Name::new(EDIT_COMMENT), edit)?;
        r.command(&Name::new(REMOVE_COMMENT), remove)?;
        r.command(&Name::new(SETTLE_COMMENT), |tx, args| settle(tx, args, true))?;
        r.command(&Name::new(REOPEN_COMMENT), |tx, args| settle(tx, args, false))?;
        // The text a comment is about has a colour behind it, on everyone's pages.
        r.lays_over(|doc| {
            // A thread that is settled is coloured no longer.
            let first = standing(doc).filter(|(_, range)| {
                said(range).is_some_and(|(_, re, _)| re.is_none()) && !is_settled(range)
            });
            first
                .map(|(_, range)| Laid { from: range.start, to: range.end, color: ABOUT, struck: false })
                .collect()
        });
        // Each comment, answers too, is a note about its words in a file that keeps notes.
        r.notes(|doc| {
            let note = |range: &Range| {
                let (who, _, text) = said(range)?;
                Some((range.start, range.end, Arc::from(who), Arc::from(text)))
            };
            standing(doc).filter_map(|(_, range)| note(range)).collect()
        });
        Ok(())
    }
}
