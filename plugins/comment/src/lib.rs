//! Comments: notes anchored to a stretch of text. Each is a range the core keeps on its text while
//! everyone writes; what it says — who wrote it, what it answers, its words — is the range's data.
//! A comment is no part of the text and changes nothing in it. An anchor is such a range that says
//! only the application's thread: the discussion is kept by the application (ADR 0076).

use std::sync::Arc;

use ed_api::base::{ActorId, ElemId, IdRangeSet};
use ed_api::display::Color;
use ed_api::model::{Anchor, AnchorPos, AttrValue, Document, NodeId, Op, Range, RangeId, RangeKind, Side};
use ed_api::{
    Applied, Args, CommandError, Laid, Name, Plugin, RegisterError, Registrar, Told, Tx, range_kind,
};
use ed_plugin_paragraph as paragraph;

pub const ID: &str = "comment";
/// The kind of range a comment is.
pub const RANGE: &str = "comment";

/// A question: every comment that stands, oldest first — its `id`, `who` wrote it, its `text`, the
/// comment it answers (`re`) if it is an answer, and the words of the document it is about
/// (`about`). Asked with `id`: only that one and its answers. Each record is about the place its
/// comment starts at, so whoever lays the document out adds where it stands.
pub const COMMENTS: &str = "comments";
/// Write a comment about what is picked: `text`, and `who` writes it. Nothing picked, no comment.
///
/// With `ref` — the name an application gave a block, or the block's own id — the comment is
/// about words of that block and no caret is needed: what an application's own side writes
/// notes with, and what brings over notes kept elsewhere. The words are said by where they stand
/// (`from` and `to`, in UTF-16 units) or by themselves (`quote`): found in the block, and where
/// they stand there more than once, the stand whose words before and after are those said
/// (`before`, `after`), or else the one nearest `near`; `length` says how long the words were
/// where the quote was kept cut short. A quote of several lines is the end of
/// that block, the blocks after it whole, and the start of the last. Words that are not found
/// make no comment — but a quote of one line whose block is gone, or holds it no longer, is
/// looked for through the whole document, and the first block that holds it is taken, unless
/// `here` says the words are looked for in the block named alone.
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

/// Put an anchor on words: a range that says nothing but the `thread` an application keeps the
/// discussion under, the words it was put on and the `seq` it was put at, if given. Its place is
/// said as `add-comment` says it, except that a live anchor is put only on the words of the block
/// named; with `migrate`, words no longer there are looked for in other blocks, and taken only
/// where one block alone holds them. A thread that has an anchor gets no second.
pub const ADD_ANCHOR: &str = "add-anchor";
/// A question: every anchor, or only the one of `thread` — its `id`, `thread`, the `quote` and
/// `seq` it was put on and at, and `detached`: whether none of its words stand any more. One that
/// is not detached is told where its words stand, as a comment is. It is taken away by
/// `remove-comment` with its `id`.
pub const ANCHORS: &str = "anchors";
/// What an anchor's data starts with, as no comment's can.
const ANCHOR: char = '\u{1}';

/// What an anchor says: its thread, the number it was put at, and the words it was put on.
fn anchor_of(range: &Range) -> Option<(&str, &str, &str)> {
    let Some(AttrValue::Str(data)) = &range.data else {
        return None;
    };
    let (thread, rest) = data.strip_prefix(ANCHOR)?.split_once('\n')?;
    let (seq, quote) = rest.split_once('\n')?;
    Some((thread, seq, quote))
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
    if data.starts_with(ANCHOR) {
        return None;
    }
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
        let ends = doc.anchor_offset(&range.start).zip(doc.anchor_offset(&range.end));
        found.push(placed(record, ends));
    }
    found
}

/// A record told with where its words stand: the block they start in and how far into it, and
/// the block and the place they end at — what lays a colour of the application's own over them.
fn placed(mut record: Args, ends: Option<(AnchorPos, AnchorPos)>) -> Told {
    let word = |text: &str| AttrValue::Str(Arc::from(text));
    let place = |at: u64| AttrValue::Int(i64::try_from(at).unwrap_or(i64::MAX));
    if let Some((start, end)) = ends {
        record = record.with("block", word(&start.container.to_string())).with("from", place(start.offset));
        record = record.with("to-block", word(&end.container.to_string())).with("to", place(end.offset));
    }
    let at = ends.map(|(start, _)| (start.container, start.offset));
    Told { object: false, said: record, at, of: None }
}

/// The answer to `ANCHORS`.
fn anchors(doc: &Document, args: &Args) -> Vec<Told> {
    let only = match args.get("thread") {
        Some(AttrValue::Str(thread)) => Some(&**thread),
        _ => None,
    };
    let word = |text: &str| AttrValue::Str(Arc::from(text));
    let mut found = Vec::new();
    for (id, range) in doc.ranges_of(kind()).filter(|(_, range)| range.is_live()) {
        let Some((thread, seq, quote)) = anchor_of(range) else { continue };
        if only.is_some_and(|only| only != thread) {
            continue;
        }
        // Words written again where its words were are other letters: it is on none of them.
        let ends = doc.anchor_offset(&range.start).zip(doc.anchor_offset(&range.end)).filter(|_| {
            between(doc, &range.start, &range.end).is_some_and(|words| words.chars().any(|c| c != '\n'))
        });
        let mut record = Args::new().with("id", word(&name(id))).with("thread", word(thread));
        record = record.with("quote", word(quote)).with("detached", AttrValue::Bool(ends.is_none()));
        if let Ok(seq) = seq.parse() {
            record = record.with("seq", AttrValue::Int(seq));
        }
        found.push(placed(record, ends));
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

/// How many UTF-16 units words are.
fn units(words: &str) -> u64 {
    u64::try_from(words.encode_utf16().count()).unwrap_or(u64::MAX)
}

/// Words as they are looked for where they are not found as they stand: without what stands
/// for a field, and with spaces that follow each other read as one — as the old editor kept a
/// quote that ran over a field. With them, where each of their bytes stood in the words given.
fn plain(text: &str) -> (String, Vec<usize>) {
    let (mut words, mut stood) = (String::new(), Vec::new());
    for (at, sign) in text.char_indices() {
        if sign == '\u{FFFC}' || (sign == ' ' && words.ends_with(' ')) {
            continue;
        }
        stood.extend(core::iter::repeat_n(at, sign.len_utf8()));
        words.push(sign);
    }
    (words, stood)
}

/// How many characters two stretches of words share: from their ends, or from their starts.
fn shared(one: &str, other: &str, from_end: bool) -> usize {
    if from_end {
        one.chars().rev().zip(other.chars().rev()).take_while(|(a, b)| a == b).count()
    } else {
        one.chars().zip(other.chars()).take_while(|(a, b)| a == b).count()
    }
}

/// Where a quote of one line stands in a block's text: of its stands, the one that shares most
/// with the words said to stand before and after it, or else the nearest to `near`, or else the
/// first. A quote that is not there as it stands is looked for over the fields in the text.
fn stand(text: &str, quote: &str, args: &Args) -> Result<Option<(u64, u64)>, CommandError> {
    let beside = |key: &str| match args.get(key) {
        None | Some(AttrValue::Null) => Ok(""),
        Some(AttrValue::Str(words)) => Ok(words.trim()),
        Some(_) => Err(CommandError::BadArg(Arc::from(key))),
    };
    let (before, after) = (beside("before")?, beside("after")?);
    let near = match args.get("near") {
        None | Some(AttrValue::Null) => None,
        Some(AttrValue::Int(near)) => Some(u64::try_from(*near).unwrap_or(0)),
        Some(_) => return Err(CommandError::BadArg(Arc::from("near"))),
    };
    // Each stand as the bytes it starts and ends at in the text.
    let mut stands: Vec<(usize, usize)> =
        text.match_indices(quote).map(|(at, found)| (at, at.saturating_add(found.len()))).collect();
    if stands.is_empty() {
        let (words, stood) = plain(text);
        let (sought, _) = plain(quote);
        // Words that are nothing but fields and spaces are no words to look for.
        if sought.trim().is_empty() {
            return Ok(None);
        }
        let ends = |at: usize| {
            let last = at.saturating_add(sought.len()).checked_sub(1)?;
            let (from, to) = (*stood.get(at)?, *stood.get(last)?);
            Some((from, to.saturating_add(text.get(to..)?.chars().next()?.len_utf8())))
        };
        stands = words.match_indices(sought.as_str()).filter_map(|(at, _)| ends(at)).collect();
    }
    let ordered = stands.into_iter().map(|(at, end)| {
        let (head, tail) = (text.get(..at).unwrap_or(""), text.get(end..).unwrap_or(""));
        let fits =
            shared(head.trim_end(), before, true).saturating_add(shared(tail.trim_start(), after, false));
        let from = units(head);
        // Those that share most with the words around come first, then by how far from where
        // it was said to be.
        (
            (core::cmp::Reverse(fits), near.map_or(0, |near| near.abs_diff(from))),
            from,
            units(text.get(at..end).unwrap_or("")),
        )
    });
    Ok(ordered
        .min_by_key(|(order, from, _)| (*order, *from))
        .map(|(_, from, long)| (from, from.saturating_add(long))))
}

/// Where words that are not in the block named are looked for.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Look {
    /// Nowhere else.
    Here,
    /// In the first block that holds them.
    First,
    /// In the one block that holds them, where only one does.
    Only,
}

/// The words a command says a comment is about by a block's name: the block and the place the
/// words start at, and the block and the place they end at. `None` where they are not found.
#[allow(clippy::too_many_lines, reason = "one way to a quote's place, told in order")]
fn quoted(
    tx: &Tx<'_>,
    args: &Args,
    name: &str,
    look: Look,
) -> Result<Option<(NodeId, u64, NodeId, u64)>, CommandError> {
    let bad = |key: &str| CommandError::BadArg(Arc::from(key));
    let doc = tx.doc();
    // Words kept by themselves are looked for through the whole document, where `look` lets them,
    // when their block is gone or holds them no longer: a note goes with its words.
    let one_line = |quote: &&str| !quote.trim().is_empty() && !quote.contains('\n');
    let said = match args.get("quote") {
        Some(AttrValue::Str(quote)) => Some(&**quote).filter(one_line),
        _ => None,
    };
    let here = paragraph::find(doc, name);
    let holds = |block: NodeId| {
        said.is_some_and(|quote| {
            plain(&doc.text(block).unwrap_or_default()).0.contains(plain(quote).0.as_str())
        })
    };
    // Of the blocks that hold the words, the first where the words said to stand around them
    // stand in it too; where none is such, the first that holds them.
    let around = |key: &str| match args.get(key) {
        Some(AttrValue::Str(words)) => words.trim().to_owned(),
        _ => String::new(),
    };
    let (before, after) = (around("before"), around("after"));
    let beside = |block: &NodeId| {
        let text = doc.text(*block).unwrap_or_default();
        text.contains(&before) && text.contains(&after)
    };
    let elsewhere = || {
        let held: Vec<NodeId> = ed_api::text_blocks(doc)
            .into_iter()
            .map(|block| block.id())
            .filter(|block| look != Look::Here && holds(*block))
            .collect();
        let near: Vec<NodeId> = held.iter().copied().filter(beside).collect();
        match (look, near.as_slice(), held.as_slice()) {
            (Look::First, ..) => near.first().or(held.first()).copied(),
            (Look::Only, [one], _) | (Look::Only, [], [one]) => Some(*one),
            _ => None,
        }
    };
    let block = match (here, said) {
        (Some(block), Some(_)) if !holds(block) => elsewhere().unwrap_or(block),
        (Some(block), _) => block,
        (None, Some(_)) => match elsewhere() {
            Some(block) => block,
            None => return Ok(None),
        },
        // Lines of several blocks whose first block is gone are looked for from every block.
        (None, None) => match (args.get("quote"), ed_api::text_blocks(doc).first()) {
            (Some(AttrValue::Str(lines)), Some(first)) if lines.contains('\n') && look != Look::Here => {
                first.id()
            }
            _ => return Err(bad("ref")),
        },
    };
    let text = doc.text(block).unwrap_or_default();
    let quote = match args.get("quote") {
        None | Some(AttrValue::Null) => None,
        Some(AttrValue::Str(quote)) if !quote.trim().is_empty() => Some(&**quote),
        Some(_) => return Err(bad("quote")),
    };
    let Some(quote) = quote else {
        let place = |key: &str| match args.get(key) {
            Some(AttrValue::Int(at)) => Ok(u64::try_from(*at).unwrap_or(0).min(units(&text))),
            _ => Err(bad(key)),
        };
        let (from, to) = (place("from")?, place("to")?);
        return Ok((from < to).then_some((block, from, block, to)));
    };
    let lines: Vec<&str> = quote.split('\n').collect();
    let (Some(first), Some(last)) = (lines.first().copied(), lines.last().copied()) else {
        return Ok(None);
    };
    if lines.len() == 1 {
        // A quote that was kept cut short says how long its words were (`length`): the note is
        // about as many, to the block's end at most.
        let long = match args.get("length") {
            None | Some(AttrValue::Null) => 0,
            Some(AttrValue::Int(long)) => u64::try_from(*long).unwrap_or(0),
            Some(_) => return Err(bad("length")),
        };
        let whole = units(&text);
        return Ok(stand(&text, first, args)?
            .map(|(from, to)| (block, from, block, to.max(from.saturating_add(long)).min(whole))));
    }
    // Several lines: the end of a block, the blocks after it whole, the start of the last —
    // from the block named, or, where the lines are not there, from the first block they are at.
    let blocks = ed_api::text_blocks(doc);
    let words_of = |node: &Arc<ed_api::model::Node>| doc.text(node.id()).unwrap_or_default();
    let whole = lines.get(1..lines.len().saturating_sub(1)).unwrap_or_default();
    // The lines are looked for as words are where they do not stand as written: over what
    // stands for a field, with spaces that follow each other read as one.
    let (first_plain, last_plain) = (plain(first).0, plain(last).0);
    let from_block = |at: usize| {
        let start = blocks.get(at)?;
        let text = words_of(start);
        let after = blocks.get(at.saturating_add(1)..at.saturating_add(lines.len()))?;
        let like = |one: &str, other: &str| plain(one).0.trim() == plain(other).0.trim();
        let between = after.iter().zip(whole).all(|(node, line)| like(&words_of(node), line));
        let end = after.last().filter(|_| after.len().saturating_add(1) == lines.len())?;
        // Where the first line starts in its block, and where the last ends in its own.
        let (words, stood) = plain(&text);
        // A first line of no words starts at its block's end, and a last one of none ends at
        // the start of its own.
        let from = if first_plain.is_empty() {
            units(&text)
        } else {
            let from = words.len().checked_sub(first_plain.len())?;
            units(text.get(..*stood.get(from).filter(|_| words.ends_with(first_plain.as_str()))?)?)
        };
        let ending = words_of(end);
        let (words, stood) = plain(&ending);
        let to = match last_plain.len().checked_sub(1) {
            None => 0,
            Some(to) => {
                let to = *stood.get(to).filter(|_| words.starts_with(last_plain.as_str()))?;
                let to = to.saturating_add(ending.get(to..)?.chars().next()?.len_utf8());
                units(ending.get(..to)?)
            }
        };
        between.then(|| (start.id(), from, end.id(), to))
    };
    let named = blocks.iter().position(|found| found.id() == block);
    let mut others = (0..blocks.len()).filter_map(from_block);
    Ok(named.and_then(from_block).or_else(|| match look {
        Look::Here => None,
        Look::First => others.next(),
        Look::Only => others.next().filter(|_| others.next().is_none()),
    }))
}

/// Where the words a command names start and end, as anchors.
fn ends(tx: &Tx<'_>, args: &Args, look: Look) -> Result<Option<(Anchor, Anchor)>, CommandError> {
    let said_by_name = match args.get("ref") {
        None | Some(AttrValue::Null) => None,
        Some(AttrValue::Str(name)) => Some(quoted(tx, args, name, look)?),
        Some(_) => return Err(CommandError::BadArg(Arc::from("ref"))),
    };
    // From the first character picked to the last, whatever blocks lie between.
    let picked: Vec<_> = tx.spans().into_iter().filter(|(_, from, to)| to > from).collect();
    let picked = (picked.first().copied(), picked.last().copied());
    let ends = match (said_by_name, picked) {
        (Some(found), _) => found,
        (None, (Some((first, from, _)), Some((last, _, to)))) => Some((first, from, last, to)),
        (None, _) => None,
    };
    let Some((first, from, last, to)) = ends else {
        return Ok(None);
    };
    let doc = tx.doc();
    Ok(doc.anchor_at(first, from, Side::Before).zip(doc.anchor_at(last, to, Side::After)))
}

fn add(tx: &mut Tx<'_>, args: &Args) -> Result<Applied, CommandError> {
    let (text, who) = (words(args, "text", LONGEST.0, false)?, words(args, "who", LONGEST.1, true)?);
    let look = if args.get("here") == Some(&AttrValue::Bool(true)) { Look::Here } else { Look::First };
    let Some((start, end)) = ends(tx, args, look)? else {
        return Ok(Applied::NotApplicable);
    };
    let id = tx.fresh(1)?;
    tx.push(Op::PutRange { id, kind: kind(), start, end, data: Some(kept(who, None, text)) })?;
    Ok(Applied::Yes)
}

fn add_anchor(tx: &mut Tx<'_>, args: &Args) -> Result<Applied, CommandError> {
    let thread = words(args, "thread", LONGEST.1, false)?;
    let seq = match args.get("seq") {
        None | Some(AttrValue::Null) => String::new(),
        Some(AttrValue::Int(seq)) => seq.to_string(),
        Some(_) => return Err(CommandError::BadArg(Arc::from("seq"))),
    };
    let look =
        if matches!(args.get("migrate"), Some(AttrValue::Bool(true))) { Look::Only } else { Look::Here };
    let doc = tx.doc();
    let taken = doc
        .ranges_of(kind())
        .any(|(_, range)| range.is_live() && anchor_of(range).is_some_and(|(already, ..)| already == thread));
    let Some((start, end)) = ends(tx, args, look)?.filter(|_| !taken) else {
        return Ok(Applied::NotApplicable);
    };
    let quote = between(tx.doc(), &start, &end).unwrap_or_default();
    let data = Some(AttrValue::Str(Arc::from(format!("{ANCHOR}{thread}\n{seq}\n{quote}"))));
    let id = tx.fresh(1)?;
    tx.push(Op::PutRange { id, kind: kind(), start, end, data })?;
    Ok(Applied::Yes)
}

fn reply(tx: &mut Tx<'_>, args: &Args) -> Result<Applied, CommandError> {
    let (text, who) = (words(args, "text", LONGEST.0, false)?, words(args, "who", LONGEST.1, true)?);
    let (first, range) = asked(tx.doc(), args)?;
    let Some((_, re, _)) = said(range) else {
        return Ok(Applied::NotApplicable);
    };
    // An answer to an answer is an answer to the comment that one answers.
    let re = re.unwrap_or(first);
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
        r.answer(&Name::new(ANCHORS), anchors)?;
        r.command(&Name::new(ADD_COMMENT), add)?;
        r.command(&Name::new(ADD_ANCHOR), add_anchor)?;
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
