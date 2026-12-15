//! The editor as the browser's shell holds it: a few calls, bytes in and bytes out. `Session` is plain
//! Rust and is tested as such; `export!` wraps it for the browser in a product's own crate.
//!
//! A request to `dispatch` is a row of records, each a word saying what it is and then its fields:
//!
//! | record | fields |
//! | --- | --- |
//! | 1 click | page, x, y, extend |
//! | 2 press | motion, extend |
//! | 3 run | name, count, then per argument: key, type, value |
//! | 4 undo, 5 redo | |
//! | 6 layout | how many more pages to make |
//! | 7 sheet | width, height, top, bottom, start, end, right-to-left |
//! | 8 receive | commits from the server, each a run of bytes inside one run of bytes |
//! | 9 pick | page, x, y, what: 0 the word there, 1 the block there |
//! | 10 pause | the user paused: what is typed next is an undo step of its own |
//!
//! An argument's type is 0 nothing, 1 yes or no (a word), 2 a whole number (two words, low first), 3 a
//! string. The reply is `magic, version, flags, pages, sheet width, sheet height, caret page, caret x, y,
//! width, height, results`,
//! then one word per record: 0 nothing to do, 1 the selection changed, 2 the document changed, 3 refused,
//! followed by the reason as a string.

pub mod host;
mod wire;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use ed_api::display::{Color, List, encode};
use ed_api::inline::Fonts;
use ed_api::{Args, Name, Plugin, Registry, Selection};
use ed_base::{ActorId, Affinity, Au, ElemId};
use ed_engine::{Editor, Marked, Motion, Other, Pick, Ran, Received, Replica, View};
use ed_layout::{Geometry, Hit, Paginator, Policy, Step};
use ed_model::{AllowAll, Anchor, AttrValue, Commit, Document, Side, Txn};
use ed_text::{Font, Seg};

use wire::{In, Out};

const MAGIC: u32 = 0x5244_4445;
pub const VERSION: u32 = 2;

/// Flags of a reply.
pub const DOC_CHANGED: u32 = 1;
pub const SELECTION_CHANGED: u32 = 2;
pub const PAGES_COMPLETE: u32 = 4;
pub const PAGES_GAVE_UP: u32 = 8;
/// What this view has folded away is other than it was before the request.
pub const FOLDS_CHANGED: u32 = 16;
/// The document has sections: its pages may be of other sheets (`Session::page_sheets`).
pub const SECTIONS: u32 = 32;

/// No page: the caret is nowhere.
pub const NOWHERE: u32 = u32::MAX;

/// What one record of a request did.
#[derive(Clone, PartialEq, Eq, Debug)]
enum Done {
    Nothing,
    Selected,
    Changed,
    Refused(String),
}

/// The weights a font file holds where it holds many in one: the lightest, the one it starts from,
/// the heaviest. Empty for a file of one weight.
pub fn font_weights(bytes: &[u8]) -> Vec<u16> {
    Font::weights(bytes).map_or_else(Vec::new, |(low, usual, high)| vec![low, usual, high])
}

#[derive(Debug)]
pub struct Session {
    view: View,
    fonts: Fonts,
    by_digest: BTreeMap<u128, Arc<Font>>,
    /// Transactions made here that the server has not been handed yet.
    outbox: Vec<Txn>,
    /// The user suggests: what they write goes into suggestions, under the name they gave if any.
    suggests: bool,
    suggests_as: Option<AttrValue>,
    /// The caret was put somewhere else since the last thing suggested: what is written next is a
    /// suggestion of its own.
    elsewhere: bool,
    /// How the document differs from the version it was opened against, where it was.
    against: Vec<(Args, Where)>,
    /// What is laid over the text to show how it differs, looks included; and whether looks are shown.
    compared: Vec<Marked>,
    looks: bool,
    /// Which of the stretches an application asked a group to mark each one shown is.
    marked_as: BTreeMap<String, Vec<u32>>,
}

/// An A4 sheet with margins of an inch.
fn a4() -> Geometry {
    let inch = Au::points(72);
    Geometry {
        width: Au::points(595),
        height: Au::points(842),
        top: inch,
        bottom: inch,
        start: inch,
        end: inch,
        rtl: false,
    }
}

fn motion(code: u32) -> Option<Motion> {
    Some(match code {
        0 => Motion::Text(Step::Left),
        1 => Motion::Text(Step::Right),
        2 => Motion::Text(Step::WordLeft),
        3 => Motion::Text(Step::WordRight),
        4 => Motion::Text(Step::LineStart),
        5 => Motion::Text(Step::LineEnd),
        6 => Motion::Up,
        7 => Motion::Down,
        8 => Motion::DocStart,
        9 => Motion::DocEnd,
        10 => Motion::PageUp,
        11 => Motion::PageDown,
        12 => Motion::BlockUp,
        13 => Motion::BlockDown,
        _ => return None,
    })
}

/// The group the differences from an earlier version are shown as, and their colours.
const COMPARED: &str = "compared";
/// The group of marks the plugins ask for.
const LAID_OVER: &str = "laid-over";
const INSERTED: u32 = 0x2F9E_4455;
const RESTYLED: u32 = 0xF59F_0055;
const CHANGED: u32 = 0x1C7E_D633;
const DELETED: u32 = 0xE031_31FF;

/// A value as it is written out: its type, then itself.
fn value(out: &mut Out, value: &AttrValue) {
    match value {
        AttrValue::Null => out.word(0),
        AttrValue::Bool(yes) => {
            out.word(1);
            out.word(u32::from(*yes));
        }
        AttrValue::Int(int) => {
            let bits = int.cast_unsigned();
            out.word(2);
            out.word(u32::try_from(bits & 0xFFFF_FFFF).unwrap_or(0));
            out.word(u32::try_from(bits >> 32).unwrap_or(0));
        }
        AttrValue::Str(text) => {
            out.word(3);
            out.bytes(text.as_bytes());
        }
    }
}

fn args(input: &mut In<'_>) -> Option<Args> {
    let mut args = Args::new();
    for _ in 0..input.word()? {
        let key = input.str()?;
        let value = match input.word()? {
            0 => AttrValue::Null,
            1 => AttrValue::Bool(input.flag()?),
            2 => AttrValue::Int(input.long()?.cast_signed()),
            3 => AttrValue::Str(Arc::from(input.str()?)),
            _ => return None,
        };
        args = args.with(key, value);
    }
    Some(args)
}

/// A sheet as a request says it: its two sides, its four margins, whether it starts at the right.
fn sheet(input: &mut In<'_>) -> Option<Geometry> {
    Some(Geometry {
        width: input.au()?,
        height: input.au()?,
        top: input.au()?,
        bottom: input.au()?,
        start: input.au()?,
        end: input.au()?,
        rtl: input.flag()?,
    })
}

/// Where a difference stands: at a character, by its name; at a block; or nowhere the document
/// still knows.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Where {
    Char(Anchor),
    Block(ed_model::NodeId),
    Nowhere,
}

impl Where {
    /// A record of what is said, at this place as a document has it.
    fn told(&self, doc: &Document, said: Args) -> ed_api::Told {
        let at = match self {
            Self::Char(place) => doc.anchor_offset(place).map(|at| (at.container, at.offset)),
            Self::Block(node) => Some((*node, 0)),
            Self::Nowhere => None,
        };
        ed_api::Told { object: false, said, at, of: None }
    }
}

/// Text that was taken out since an earlier version: what it read and looked like, the block it
/// stood in then and how far in, its first character, and which record tells of it.
struct Gone {
    text: String,
    props: ed_model::Props,
    block: ed_model::NodeId,
    offset: u64,
    first: Option<ElemId>,
    record: usize,
}

/// How a document differs from an earlier version of it.
struct Differs {
    /// What is laid over the text that is there now.
    marked: Vec<Marked>,
    /// What is told of each difference, and where it stands.
    records: Vec<(Args, Where)>,
    gone: Vec<Gone>,
}

/// How `now` differs from `old`: what was written since in green, what only changed its look in
/// yellow, a block whose kind or setting changed or that was moved in blue; with `strokes`, a red
/// stroke where something was taken out, and the record of it placed there.
fn differences(registry: &Registry, now: &Document, old: &Document, strokes: bool) -> Differs {
    let differs = now.redline(old);
    let mut found = Differs { marked: Vec::new(), records: Vec::new(), gone: Vec::new() };
    let word = |text: &str| AttrValue::Str(Arc::from(text));
    let first_of = |range: ed_base::IdRange| ElemId::new(range.actor, range.start).ok();
    let last_of = |range: ed_base::IdRange| ElemId::new(range.actor, range.end.saturating_sub(1)).ok();
    // The text of a run of characters of a document, and the block and the place it starts at.
    let run = |doc: &Document, piece: ed_base::IdRange| {
        let at = doc.anchor_offset(&Anchor::Elem(first_of(piece)?, Side::Before))?;
        let text: Vec<u16> = doc.text(at.container)?.encode_utf16().collect();
        let from = usize::try_from(at.offset).ok()?;
        let units = text.get(from..from.checked_add(usize::try_from(piece.len()).ok()?)?)?;
        Some((String::from_utf16_lossy(units), at.container, at.offset))
    };
    let stretches = [(&differs.inserted, "inserted", INSERTED), (&differs.restyled, "restyled", RESTYLED)];
    for (ranges, what, color) in stretches {
        for range in ranges.iter() {
            for (piece, props) in now.char_props(range) {
                let (Some(first), Some(last)) = (first_of(piece), last_of(piece)) else { continue };
                let Some((text, ..)) = run(now, piece) else { continue };
                let ends = (Anchor::Elem(first, Side::Before), Anchor::Elem(last, Side::After));
                // An object — a field, a picture — whose settings changed is no matter of looks: blue.
                let color = if what == "restyled" && text == "\u{FFFC}" { CHANGED } else { color };
                found.marked.push(Marked {
                    from: ends.0,
                    to: ends.1,
                    color: Color(color),
                    struck: false,
                    under: false,
                });
                // Whose writing it is: the number every letter of theirs carries. What only
                // changed its look says who wrote it, not who changed it.
                let actor = AttrValue::Int(i64::try_from(piece.actor.get()).unwrap_or(i64::MAX));
                let mut said =
                    Args::new().with("what", word(what)).with("text", word(&text)).with("actor", actor);
                if text == "\u{FFFC}" {
                    let then = old.char_props(piece).into_iter().next().map(|(_, props)| props);
                    said = object_said(registry, said, &props, then.as_ref().filter(|_| what == "restyled"));
                }
                found.records.push((said, Where::Char(ends.0)));
            }
        }
    }
    for range in differs.deleted.iter() {
        for (piece, props) in old.char_props(range) {
            let Some((text, block, offset)) = run(old, piece) else { continue };
            let said = Args::new().with("what", word("deleted")).with("text", word(&text));
            let said = if text == "\u{FFFC}" { object_said(registry, said, &props, None) } else { said };
            // Who took it out: the number their writing carries, where the document still knows.
            let said = match now.taken_out_by(piece) {
                Some(who) => said.with("actor", AttrValue::Int(i64::try_from(who.get()).unwrap_or(i64::MAX))),
                None => said,
            };
            // Where it was, if the document still knows: a stroke there.
            let place = first_of(piece).map(|first| Anchor::Elem(first, Side::Before));
            let was = place.filter(|place| strokes && now.anchor_offset(place).is_some());
            if let Some(place) = was {
                found.marked.push(Marked {
                    from: place,
                    to: place,
                    color: Color(DELETED),
                    struck: false,
                    under: false,
                });
            }
            let record = found.records.len();
            found.gone.push(Gone { text, props, block, offset, first: first_of(piece), record });
            found.records.push((said, was.map_or(Where::Nowhere, Where::Char)));
        }
    }
    blocks_told(registry, now, old, &differs, &mut found);
    found
}

/// Blocks that changed or moved, with what they say of themselves and the settings that changed;
/// blocks with no text whose settings changed; rows and columns added or taken out.
fn blocks_told(
    registry: &Registry,
    now: &Document,
    old: &Document,
    differs: &ed_model::Redline,
    found: &mut Differs,
) {
    let word = |text: &str| AttrValue::Str(Arc::from(text));
    let attrs = |doc: &Document, node| -> BTreeMap<String, AttrValue> {
        let attrs = doc.node(node).map(|node| {
            let named = |(key, value, _): (_, Option<&AttrValue>, _)| {
                Some((registry.schema().attr(key)?.0.to_string(), value?.clone()))
            };
            node.attrs().filter_map(named).collect()
        });
        attrs.unwrap_or_default()
    };
    for (nodes, what) in [(&differs.changed, "changed"), (&differs.moved, "moved")] {
        for node in nodes {
            let (is, was) = (attrs(now, *node), attrs(old, *node));
            let mut keys: Vec<&String> =
                is.keys().chain(was.keys()).filter(|key| is.get(*key) != was.get(*key)).collect();
            keys.dedup();
            let keys = keys.into_iter().map(String::as_str).collect::<Vec<_>>().join(" ");
            let short = is.iter().filter(|(key, value)| !said_already(key) && short(value));
            let said = short.fold(Args::new(), |said, (key, value)| said.with(key, value.clone()));
            let said = said.with("keys", word(&keys));
            let Some(end) = now.text_len(*node) else {
                // A block that holds no text — the document itself, a table: what it says of itself changed.
                let place = if *node == now.root().id() { Where::Nowhere } else { Where::Block(*node) };
                found.records.push((said.with("what", word("settings")), place));
                continue;
            };
            let text = now.text(*node).unwrap_or_default();
            let ends = now.anchor_at(*node, 0, Side::Before).zip(now.anchor_at(*node, end, Side::After));
            if let Some((from, to)) = ends {
                found.marked.push(Marked { from, to, color: Color(CHANGED), struck: false, under: false });
            }
            let said = said.with("what", word(what)).with("text", word(&text));
            found.records.push((said, Where::Block(*node)));
        }
    }
    // Rows and columns added to or taken from a table both have; a table added or taken whole is told by its text.
    for (doc, other, set, how) in
        [(now, old, &differs.inserted, "inserted"), (old, now, &differs.deleted, "deleted")]
    {
        for (grid, what) in lines_in(doc, set) {
            if other.node(grid).is_some_and(|node| node.is_live()) {
                let said = Args::new().with("what", word(what)).with("how", word(how));
                found.records.push((said, Where::Block(grid)));
            }
        }
    }
}

/// Keys a record of a difference says itself, which what a node or object says of itself does not take.
fn said_already(key: &str) -> bool {
    ["what", "text", "keys", "how", "actor", "page", "x", "y", "width", "height"].contains(&key)
}

/// A value short enough to be told with a difference: not a picture's bytes.
fn short(value: &AttrValue) -> bool {
    !matches!(value, AttrValue::Str(text) if text.len() > 200)
}

/// A record of an object — a field, a picture — with what it says of itself, by name. With what it
/// said then, it is told as an `object` whose `keys` differ, each with what it said then as `was-` and
/// its name.
fn object_said(
    registry: &Registry,
    said: Args,
    props: &ed_model::Props,
    then: Option<&ed_model::Props>,
) -> Args {
    let name = |key| registry.schema().prop(key).map(|(name, _)| name.to_string());
    let mut said = said;
    for (key, value) in props.iter().filter(|(_, value)| short(value)) {
        if let Some(name) = name(key).filter(|name| !said_already(name)) {
            said = said.with(&name, value.clone());
        }
    }
    let Some(then) = then else { return said };
    let differ = |key: &ed_model::PropKey| props.get(*key) != then.get(*key);
    let mut keys: Vec<String> =
        props.iter().chain(then.iter()).map(|(key, _)| key).filter(differ).filter_map(name).collect();
    keys.sort();
    keys.dedup();
    for (key, value) in then.iter().filter(|(key, value)| differ(key) && short(value)) {
        if let Some(name) = name(key) {
            said = said.with(&format!("was-{name}"), value.clone());
        }
    }
    said.with("what", AttrValue::Str(Arc::from("object")))
        .with("keys", AttrValue::Str(Arc::from(keys.join(" "))))
}

/// The rows and columns of a document's tables that a set holds, each with its table.
fn lines_in(doc: &Document, set: &ed_base::IdRangeSet) -> Vec<(ed_model::NodeId, &'static str)> {
    use ed_model::Body;
    let mut found = Vec::new();
    let mut stack = vec![Arc::clone(doc.root())];
    while let Some(node) = stack.pop() {
        if !node.is_live() {
            continue;
        }
        match node.body() {
            Body::Blocks(children) => stack.extend(children.iter().map(|child| Arc::clone(child.node()))),
            Body::Grid(grid) => {
                let live = |line: &&ed_model::Line| line.is_live();
                for (lines, what) in [
                    (grid.rows().filter(live).collect::<Vec<_>>(), "row"),
                    (grid.cols().filter(live).collect(), "column"),
                ] {
                    found.extend(
                        lines.iter().filter(|line| set.contains(line.id())).map(|_| (node.id(), what)),
                    );
                }
                for row in grid.rows().filter(live) {
                    stack.extend(
                        grid.cols()
                            .filter(live)
                            .filter_map(|col| grid.cell(row.id(), col.id()))
                            .map(Arc::clone),
                    );
                }
            }
            Body::Leaf | Body::Inline(_) => {}
        }
    }
    found
}

/// The places where two rows of things hold the same thing in the same order — the longest such
/// row of pairs. Rows too long to weigh against each other are paired place by place where they
/// are alike.
fn alike<T: PartialEq>(one: &[T], other: &[T]) -> Vec<(usize, usize)> {
    // What both start with and both end with is alike as it stands: only what lies between is
    // weighed, so that a long document with a change in it is still read through.
    let head = one.iter().zip(other).take_while(|(a, b)| a == b).count();
    let (one_rest, other_rest) = (one.get(head..).unwrap_or_default(), other.get(head..).unwrap_or_default());
    let tail = one_rest.iter().rev().zip(other_rest.iter().rev()).take_while(|(a, b)| a == b).count();
    if head > 0 || tail > 0 {
        let (one_mid, other_mid) = (
            one_rest.get(..one_rest.len().saturating_sub(tail)).unwrap_or_default(),
            other_rest.get(..other_rest.len().saturating_sub(tail)).unwrap_or_default(),
        );
        let mut pairs: Vec<(usize, usize)> = (0..head).map(|at| (at, at)).collect();
        pairs.extend(
            between(one_mid, other_mid)
                .into_iter()
                .map(|(a, b)| (a.saturating_add(head), b.saturating_add(head))),
        );
        let (from_one, from_other) = (one.len().saturating_sub(tail), other.len().saturating_sub(tail));
        pairs.extend((0..tail).map(|at| (from_one.saturating_add(at), from_other.saturating_add(at))));
        return pairs;
    }
    between(one, other)
}

/// [`alike`], of two rows as they stand.
fn between<T: PartialEq>(one: &[T], other: &[T]) -> Vec<(usize, usize)> {
    let (rows, cols) = (one.len(), other.len());
    if rows.saturating_mul(cols) > 4_000_000 {
        return one
            .iter()
            .zip(other)
            .enumerate()
            .filter(|(_, (a, b))| a == b)
            .map(|(at, _)| (at, at))
            .collect();
    }
    let wide = cols.saturating_add(1);
    let mut longest = vec![0_u32; rows.saturating_add(1).saturating_mul(wide)];
    let at = |row: usize, col: usize| row.saturating_mul(wide).saturating_add(col);
    for row in (0..rows).rev() {
        for col in (0..cols).rev() {
            let here = if one.get(row) == other.get(col) {
                longest
                    .get(at(row.saturating_add(1), col.saturating_add(1)))
                    .copied()
                    .unwrap_or(0)
                    .saturating_add(1)
            } else {
                let down = longest.get(at(row.saturating_add(1), col)).copied().unwrap_or(0);
                let across = longest.get(at(row, col.saturating_add(1))).copied().unwrap_or(0);
                down.max(across)
            };
            if let Some(cell) = longest.get_mut(at(row, col)) {
                *cell = here;
            }
        }
    }
    let (mut row, mut col, mut pairs) = (0, 0, Vec::new());
    while row < rows && col < cols {
        if one.get(row) == other.get(col) {
            pairs.push((row, col));
            row = row.saturating_add(1);
            col = col.saturating_add(1);
        } else if longest.get(at(row.saturating_add(1), col)) >= longest.get(at(row, col.saturating_add(1))) {
            row = row.saturating_add(1);
        } else {
            col = col.saturating_add(1);
        }
    }
    pairs
}

/// Words and the spaces between them, each a piece of its own.
fn pieces(text: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let mut from = 0;
    let mut space = None;
    for (at, sign) in text.char_indices() {
        if space.is_some_and(|space| space != sign.is_whitespace()) {
            found.push(text.get(from..at).unwrap_or(""));
            from = at;
        }
        space = Some(sign.is_whitespace());
    }
    if from < text.len() {
        found.push(text.get(from..).unwrap_or(""));
    }
    found
}

/// A block's words and spaces, each a piece, and with each piece that holds something that
/// stands for a field, a picture or a note what that thing is — so that a field put in the
/// place of another is another piece, though both stand as one sign among the words.
fn tokens<'a>(doc: &Document, block: ed_model::NodeId, text: &'a str) -> Vec<(&'a str, String)> {
    let looks = looks_of(doc, block);
    let mut at = 0_u64;
    let mut found = Vec::new();
    for piece in pieces(text) {
        let end = at.saturating_add(u64::try_from(piece.encode_utf16().count()).unwrap_or(0));
        let is = if piece.contains('\u{FFFC}') {
            let over = looks.iter().filter(|(from, to, _)| *from < end && *to > at);
            let mut said = String::new();
            for (.., props) in over {
                let _ = core::fmt::Write::write_fmt(&mut said, format_args!("{props:?}"));
            }
            said
        } else {
            String::new()
        };
        found.push((piece, is));
        at = end;
    }
    found
}

/// Whether two blocks' words are enough alike to be read word by word: at least half the words
/// of the shorter stand in the other, in their order.
fn share(old: &str, new: Option<&String>) -> bool {
    let Some(new) = new else { return false };
    let (gone, come) = (pieces(old), pieces(new));
    let words = |all: &[&str]| all.iter().filter(|piece| !piece.trim().is_empty()).count();
    let kept = alike(&gone, &come)
        .into_iter()
        .filter(|(at, _)| gone.get(*at).is_some_and(|piece| !piece.trim().is_empty()));
    let kept = kept.count();
    kept > 0 && kept.saturating_mul(2) >= words(&gone).min(words(&come))
}

/// Whether two documents share nothing of their making: no block of text of the one is a block
/// of the other. Such are two versions the old editor stored, each read in by itself.
fn unrelated(now: &Document, old: &Document) -> bool {
    let blocks = ed_api::text_nodes(old);
    !blocks.is_empty() && ed_api::text_nodes(now).iter().all(|block| old.node(*block).is_none())
}

/// The stretches of a block's text that each have one look, with where each starts and ends in
/// UTF-16 units.
fn looks_of(doc: &Document, block: ed_model::NodeId) -> Vec<(u64, u64, ed_model::Props)> {
    let Some(node) = doc.node(block) else { return Vec::new() };
    let ed_model::Body::Inline(runs) = node.body() else { return Vec::new() };
    let mut found = Vec::new();
    let mut at = 0_u64;
    for run in runs.iter().filter(|run| run.is_live()) {
        let end = at.saturating_add(u64::try_from(run.text().encode_utf16().count()).unwrap_or(0));
        found.push((at, end, run.props().clone()));
        at = end;
    }
    found
}

/// Write a stretch of an earlier block's words into a block as they looked there: each part in
/// the look it had — a field as the field it was, bold words bold. Says how many units went in.
fn write_as_it_was(
    tx: &mut ed_api::Tx<'_>,
    node: ed_model::NodeId,
    at: u64,
    words: &[u16],
    looks: &[(u64, u64, ed_model::Props)],
    (from, to): (u64, u64),
) -> u64 {
    let mut put = 0_u64;
    for (start, end, props) in looks {
        let (low, high) = ((*start).max(from), (*end).min(to));
        let part = usize::try_from(low).ok().zip(usize::try_from(high).ok());
        let Some(part) = part.filter(|_| low < high).and_then(|(low, high)| words.get(low..high)) else {
            continue;
        };
        let text = String::from_utf16_lossy(part);
        let look = ed_model::TextProps::Set(props.clone());
        if tx.insert_text(node, at.saturating_add(put), &text, look).is_ok() {
            put = put.saturating_add(high.saturating_sub(low));
        }
    }
    put
}

/// A document read against one it shares no history with, by their words: blocks that read the
/// same are the same — told as changed where their kind or settings differ, as restyled where
/// only their looks do —; of the others, those at like places that share words are read word by
/// word — what the earlier one had and this has not is put in again as it looked, struck through
/// in red, and what this has and the earlier had not is laid over in green — and a block only
/// one of them has is whole of one colour, the earlier one's put in again with its settings
/// where it stood. The document shown, what is laid over it, and what is told.
#[allow(clippy::too_many_lines, reason = "one walk through both documents, told in order")]
fn by_words(
    registry: &Registry,
    now: &Document,
    old: &Document,
) -> (Document, Vec<Marked>, Vec<(Args, Where)>) {
    use ed_model::{NodeId, NodePos};
    let units = |text: &str| u64::try_from(text.encode_utf16().count()).unwrap_or(u64::MAX);
    let word = |text: &str| AttrValue::Str(Arc::from(text));
    let (here, there) = (ed_api::text_nodes(now), ed_api::text_nodes(old));
    let read = |doc: &Document, blocks: &[NodeId]| -> Vec<String> {
        blocks.iter().map(|block| doc.text(*block).unwrap_or_default()).collect()
    };
    let (new_words, old_words) = (read(now, &here), read(old, &there));
    let root = now.root().id();
    let mut tx =
        ed_api::Tx::new(registry.schema(), &[], ActorId::new(BACK), now, 1, None, None).within(registry);
    let (mut marked, mut records) = (Vec::new(), Vec::new());
    // An object's settings then and now, for one told by its name and settings.
    let mut lay = |tx: &ed_api::Tx<'_>,
                   node: NodeId,
                   from: u64,
                   to: u64,
                   what: &str,
                   text: &str,
                   object: Option<(&ed_model::Props, &ed_model::Props)>| {
        let ends =
            tx.doc().anchor_at(node, from, Side::Before).zip(tx.doc().anchor_at(node, to, Side::After));
        let Some((from, to)) = ends.filter(|_| to > from) else { return };
        let (color, place) = match what {
            "deleted" => (DELETED, Where::Char(from)),
            "inserted" => (INSERTED, Where::Char(from)),
            "restyled" => (RESTYLED, Where::Block(node)),
            "object" => (CHANGED, Where::Char(from)),
            _ => (CHANGED, Where::Block(node)),
        };
        marked.push(Marked { from, to, color: Color(color), struck: what == "deleted", under: false });
        let mut said = Args::new().with("what", word(what)).with("text", word(text));
        if let Some((props, then)) = object {
            said = object_said(registry, said, props, Some(then));
        }
        // A block that moved says what it says of itself, its clause among it, as one that moved by its id does.
        let attrs = tx.doc().node(node).filter(|_| what == "moved").map(|node| {
            node.attrs()
                .filter_map(|(key, value, _)| {
                    Some((registry.schema().attr(key)?.0.to_string(), value?.clone()))
                })
                .collect::<Vec<_>>()
        });
        for (key, value) in
            attrs.unwrap_or_default().into_iter().filter(|(key, value)| !said_already(key) && short(value))
        {
            said = said.with(&key, value);
        }
        records.push((said, place));
    };
    // What a block is and says of itself, to tell two blocks that read the same apart.
    let settings = |doc: &Document, block: NodeId| {
        doc.node(block).map(|node| {
            let said: Vec<_> = node
                .attrs()
                .filter(|(key, ..)| registry.schema().tells_apart(*key))
                .filter_map(|(key, value, _)| Some((key, value?.clone())))
                .collect();
            (node.kind(), said)
        })
    };
    // The blocks both have, as they read; between two of them, the others pair place by place.
    let mut same = alike(&old_words, &new_words);
    // A block that reads as one the earlier had, and that the others do not pair, was moved: each
    // with the first such of the earlier, by its place in this one and in that.
    let (paired_old, paired_new): (BTreeSet<usize>, BTreeSet<usize>) = same.iter().copied().unzip();
    let mut left: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (at, text) in
        old_words.iter().enumerate().rev().filter(|(at, text)| !text.is_empty() && !paired_old.contains(at))
    {
        left.entry(text.as_str()).or_default().push(at);
    }
    let moved: BTreeMap<usize, usize> = new_words
        .iter()
        .enumerate()
        .filter(|(at, _)| !paired_new.contains(at))
        .filter_map(|(at, text)| Some((at, left.get_mut(text.as_str())?.pop()?)))
        .collect();
    let went: BTreeSet<usize> = moved.values().copied().collect();
    same.push((old_words.len(), new_words.len()));
    let (mut was, mut is) = (0_usize, 0_usize);
    let mut last: Option<NodeId> = None;
    for (to_was, to_is) in same {
        let both = to_was.saturating_sub(was).min(to_is.saturating_sub(is));
        for step in 0..to_was.saturating_sub(was).max(to_is.saturating_sub(is)) {
            let (before, after) = (was.saturating_add(step), is.saturating_add(step));
            let old_block = there.get(before).copied().filter(|_| before < to_was && !went.contains(&before));
            let old_text = old_block.and_then(|_| old_words.get(before));
            let block = here.get(after).copied().filter(|_| after < to_is);
            match (old_block.zip(old_text), block) {
                // A block of each at a like place that share words: read word by word, what the
                // earlier one had before what this one has in its place.
                (Some((old_block, old_text)), Some(block))
                    if step < both
                        && !moved.contains_key(&after)
                        && share(old_text, new_words.get(after)) =>
                {
                    let new_text = new_words.get(after).cloned().unwrap_or_default();
                    let (gone, come) = (tokens(old, old_block, old_text), tokens(now, block, &new_text));
                    let (looks, as_units) =
                        (looks_of(old, old_block), old_text.encode_utf16().collect::<Vec<u16>>());
                    let kept = alike(&gone, &come);
                    // Where the walk stands: in the earlier block's words, and in the block shown.
                    let (mut g, mut c, mut then, mut at) = (0_usize, 0_usize, 0_u64, 0_u64);
                    for (to_g, to_c) in kept.into_iter().chain([(gone.len(), come.len())]) {
                        let words =
                            |all: &[(&str, String)]| all.iter().map(|(piece, _)| *piece).collect::<String>();
                        let out = words(gone.get(g..to_g).unwrap_or_default());
                        let put = words(come.get(c..to_c).unwrap_or_default());
                        if !out.is_empty() {
                            let ends = (then, then.saturating_add(units(&out)));
                            let went = write_as_it_was(&mut tx, block, at, &as_units, &looks, ends);
                            lay(&tx, block, at, at.saturating_add(went), "deleted", &out, None);
                            at = at.saturating_add(went);
                            then = ends.1;
                        }
                        if !put.is_empty() {
                            let end = at.saturating_add(units(&put));
                            lay(&tx, block, at, end, "inserted", &put, None);
                            at = end;
                        }
                        at = at.saturating_add(come.get(to_c).map_or(0, |(piece, _)| units(piece)));
                        then = then.saturating_add(gone.get(to_g).map_or(0, |(piece, _)| units(piece)));
                        (g, c) = (to_g.saturating_add(1), to_c.saturating_add(1));
                    }
                    last = Some(block);
                }
                // Blocks that share no words, or a block only one document has: the earlier
                // one's is put in again where it stood, as it was, struck through; this one's
                // is written since, whole.
                (gone, block) => {
                    if let Some((old_block, old_text)) = gone.filter(|(_, text)| !text.is_empty()) {
                        // A block that stood among the document's own blocks stands among them
                        // again, not inside the table or the clause the block before it is in.
                        let outer = old.parent_of(old_block) == Some(old.root().id());
                        let mut under = last;
                        while let Some(up) =
                            under.and_then(|at| tx.doc().parent_of(at)).filter(|up| outer && *up != root)
                        {
                            under = Some(up);
                        }
                        let pos = under.map_or(NodePos::FirstIn(root), NodePos::After);
                        let was = old.node(old_block);
                        let made = was.as_ref().and_then(|was| tx.insert_node(was.kind(), pos).ok());
                        if let Some((new, was)) = made.zip(was) {
                            // Not its name: the block shown in its place may be called so.
                            for (attr, value, _) in was.attrs() {
                                if let Some(value) = value.filter(|_| registry.schema().tells_apart(attr)) {
                                    let _ = tx.set_attr(new, attr, Some(value.clone()));
                                }
                            }
                            let as_units: Vec<u16> = old_text.encode_utf16().collect();
                            let all = (0, units(old_text));
                            let went =
                                write_as_it_was(&mut tx, new, 0, &as_units, &looks_of(old, old_block), all);
                            lay(&tx, new, 0, went, "deleted", old_text, None);
                            last = Some(new);
                        }
                    }
                    if let Some(block) = block {
                        let text = new_words.get(after).cloned().unwrap_or_default();
                        let what = if moved.contains_key(&after) { "moved" } else { "inserted" };
                        lay(&tx, block, 0, units(&text), what, &text, None);
                        last = Some(block);
                    }
                }
            }
        }
        // The block both have, as it reads: told where it is another kind of block or says
        // other things of itself, where a field or picture in it says other things, or where only
        // the looks of its words are others.
        if let Some((block, old_block)) = here.get(to_is).copied().zip(there.get(to_was).copied()) {
            let text = new_words.get(to_is).cloned().unwrap_or_default();
            let objects: Vec<u64> = text
                .encode_utf16()
                .zip(0_u64..)
                .filter(|(unit, _)| *unit == 0xFFFC)
                .map(|(_, at)| at)
                .collect();
            let looks = |doc: &Document, block: NodeId| -> Vec<_> {
                // Stretches that follow each other in one look are one stretch, however they
                // were written; an object is told by itself.
                let mut merged: Vec<(u64, u64, String)> = Vec::new();
                for (from, to, props) in looks_of(doc, block) {
                    let look = if objects.contains(&from) { String::new() } else { format!("{props:?}") };
                    match merged.last_mut() {
                        Some(last) if last.2 == look => last.1 = to,
                        _ => merged.push((from, to, look)),
                    }
                }
                merged
            };
            let (is, was) = (looks_of(now, block), looks_of(old, old_block));
            let at = |looks: &[(u64, u64, ed_model::Props)], at: u64| {
                looks.iter().find(|(from, to, _)| *from <= at && at < *to).map(|(.., props)| props.clone())
            };
            for object in &objects {
                if let Some((props, then)) =
                    at(&is, *object).zip(at(&was, *object)).filter(|(one, other)| one != other)
                {
                    lay(
                        &tx,
                        block,
                        *object,
                        object.saturating_add(1),
                        "object",
                        "\u{FFFC}",
                        Some((&props, &then)),
                    );
                }
            }
            if settings(now, block) != settings(old, old_block) {
                lay(&tx, block, 0, units(&text), "changed", &text, None);
            } else if looks(now, block) != looks(old, old_block) {
                lay(&tx, block, 0, units(&text), "restyled", &text, None);
            }
            last = Some(block);
        }
        (was, is) = (to_was.saturating_add(1), to_is.saturating_add(1));
    }
    (tx.doc().clone(), marked, records)
}

/// Whether a block says a setting, by its name, as a value: what a restore of some blocks goes by.
fn within(name: &str, value: &str) -> impl Fn(&ed_model::Node) -> bool + use<> {
    let (key, value) = (ed_api::attr_key(&ed_api::Name::new(name)), AttrValue::Str(Arc::from(value)));
    move |node| node.attr(key) == Some(&value)
}

/// The actor that puts back what was taken out, in a document shown against an earlier version:
/// nobody's, and nothing it does is kept.
const BACK: u64 = 3;

/// The actor that answers every suggestion in a document that is only looked at: nobody's too.
const LOOKED: u64 = 4;

/// A document with what was taken out since an earlier version in its text again: each stretch
/// where it stood, and a block that went whole — with what it was and said — under the block it
/// stood under then, where that block or the one that held both is still there. Told with it:
/// for each stretch put back, which record tells of it and where it starts and ends.
fn put_back(
    registry: &Registry,
    now: &Document,
    old: &Document,
    gone: &[Gone],
) -> (Document, Vec<(usize, Anchor, Anchor)>) {
    use ed_model::{NodeId, NodePos, TextProps};
    let live: BTreeSet<NodeId> = ed_api::text_nodes(now).into_iter().collect();
    let then = ed_api::text_nodes(old);
    let order: BTreeMap<NodeId, usize> = then.iter().enumerate().map(|(at, node)| (*node, at)).collect();
    let mut tx =
        ed_api::Tx::new(registry.schema(), &[], ActorId::new(BACK), now, 1, None, None).within(registry);
    let mut back = Vec::new();
    let units = |text: &str| u64::try_from(text.encode_utf16().count()).unwrap_or(u64::MAX);
    let mut write = |tx: &mut ed_api::Tx<'_>, node: NodeId, at: u64, gone: &Gone| {
        if tx.insert_text(node, at, &gone.text, TextProps::Set(gone.props.clone())).is_err() {
            return;
        }
        let end = at.saturating_add(units(&gone.text));
        let ends = tx.doc().anchor_at(node, at, Side::Before).zip(tx.doc().anchor_at(node, end, Side::After));
        if let Some((from, to)) = ends {
            back.push((gone.record, from, to));
        }
    };
    // What stood in a block that is still there goes back into it: the later places first, and of
    // what stood at one place the later first, so that each goes in before what was put there.
    // A block all of whose text went, and that is not there itself, went whole — also where the
    // document keeps what it held as part of the block it was joined to.
    let mut went: BTreeMap<NodeId, u64> = BTreeMap::new();
    for gone in gone {
        let sum = went.entry(gone.block).or_default();
        *sum = sum.saturating_add(units(&gone.text));
    }
    let whole = |block: NodeId| !live.contains(&block) && went.get(&block).copied() == old.text_len(block);
    let place = |gone: &Gone| {
        let at = now.anchor_offset(&Anchor::Elem(gone.first?, Side::Before))?;
        (live.contains(&at.container) && !whole(gone.block)).then_some((at.container, at.offset))
    };
    let was = |gone: &Gone| (order.get(&gone.block).copied(), gone.offset);
    let mut inside: Vec<(NodeId, u64, &Gone)> =
        gone.iter().filter_map(|gone| place(gone).map(|(node, at)| (node, at, gone))).collect();
    inside.sort_by_key(|found| std::cmp::Reverse((found.0, found.1, was(found.2))));
    for (node, at, gone) in inside {
        write(&mut tx, node, at, gone);
    }
    // Blocks that went whole, in the order they stood in: each under the block before it then.
    let mut made: BTreeMap<NodeId, NodeId> = BTreeMap::new();
    let mut under: BTreeMap<NodeId, NodeId> = BTreeMap::new();
    // What holds a block that is shown now: a cell of a row that was taken out holds none.
    let mut holders: BTreeSet<NodeId> = BTreeSet::new();
    for block in &live {
        let mut up = now.parent_of(*block);
        while let Some(holder) = up.filter(|holder| holders.insert(*holder)) {
            up = now.parent_of(holder);
        }
    }
    for (at, block) in then.iter().enumerate() {
        let mut parts: Vec<&Gone> = gone.iter().filter(|gone| gone.block == *block).collect();
        let (Some(was), true) = (old.node(*block), whole(*block) && !parts.is_empty()) else {
            continue;
        };
        parts.sort_by_key(|gone| gone.offset);
        let parent = old.parent_of(*block);
        let before = then.iter().take(at).rev().find(|other| {
            old.parent_of(**other) == parent && (live.contains(*other) || made.contains_key(*other))
        });
        // What a table's row or column held that was taken out stands under the table, a block a
        // cell, in the order the cells were read: its cell is gone, and the table is there.
        let table = parent
            .filter(|cell| !holders.contains(cell))
            .and_then(|cell| old.parent_of(cell))
            .filter(|table| now.node(*table).is_some_and(|table| table.is_live()));
        let pos = match (before, parent, table) {
            (Some(before), ..) => NodePos::After(made.get(before).copied().unwrap_or(*before)),
            (None, Some(parent), _)
                if holders.contains(&parent) && now.node(parent).is_some_and(|parent| parent.is_live()) =>
            {
                NodePos::FirstIn(parent)
            }
            (None, _, Some(table)) => NodePos::After(under.get(&table).copied().unwrap_or(table)),
            _ => continue,
        };
        let Ok(new) = tx.insert_node(was.kind(), pos) else { continue };
        for (attr, value, _) in was.attrs() {
            if let Some(value) = value {
                let _ = tx.set_attr(new, attr, Some(value.clone()));
            }
        }
        made.insert(*block, new);
        if let Some(table) = table {
            under.insert(table, new);
        }
        for gone in parts {
            let end = tx.doc().text_len(new).unwrap_or(0);
            write(&mut tx, new, end, gone);
        }
    }
    (tx.doc().clone(), back)
}

impl Session {
    /// Open a document as one user. `first_counter` is the first id counter this actor has not used and
    /// `seq` the number of the last commit the snapshot holds.
    pub fn open(
        plugins: &[Arc<dyn Plugin>],
        actor: u64,
        first_counter: u64,
        seq: u64,
        snapshot: &[u8],
    ) -> Result<Self, String> {
        Self::open_as(plugins, Arc::new(AllowAll), actor, first_counter, seq, snapshot)
    }

    /// Open a document as a user who may do only what `may` allows: what else they try is refused
    /// here at once, as the server would refuse it.
    pub fn open_as(
        plugins: &[Arc<dyn Plugin>],
        may: Arc<dyn ed_model::Policy>,
        actor: u64,
        first_counter: u64,
        seq: u64,
        snapshot: &[u8],
    ) -> Result<Self, String> {
        let registry = Registry::build(plugins).map_err(|error| format!("{error:?}"))?;
        let doc = Document::from_snapshot(snapshot).map_err(|error| format!("{error:?}"))?;
        Ok(Self::of(&Arc::new(registry), may, actor, first_counter, seq, doc))
    }

    /// A document as it would read with every open suggestion answered — all taken, or all left —
    /// as a snapshot of its own: what is shown to look at before anything is answered. The
    /// document it was made from is not touched. With no plugin that knows suggestions, or none
    /// open, it is the document as it stands.
    pub fn answered(plugins: &[Arc<dyn Plugin>], snapshot: &[u8], taken: bool) -> Result<Vec<u8>, String> {
        let registry = Registry::build(plugins).map_err(|error| format!("{error:?}"))?;
        let doc = Document::from_snapshot(snapshot).map_err(|error| format!("{error:?}"))?;
        let mut tx = ed_api::Tx::new(registry.schema(), &[], ActorId::new(LOOKED), &doc, 1, None, None)
            .within(&registry);
        let command = if taken { "accept-suggestion" } else { "reject-suggestion" };
        match tx.run(command, &Args::new()) {
            Ok(_) | Err(ed_api::CommandError::Unknown(_)) => {}
            Err(error) => return Err(format!("{error:?}")),
        }
        // What the plugins set right after any change is set right here too — a note whose
        // number went, a table left last — so that this reads as the answered document would.
        registry.normalise(&mut tx).map_err(|error| format!("{error:?}"))?;
        Ok(tx.doc().snapshot())
    }

    /// An earlier version's later one opened to be read against it: what was taken out since
    /// stands in the text again where it was, struck through in red — blocks that went whole
    /// under the block they stood under — and what was written since is laid over in green, as
    /// `compare` lays it. `differences` tells them. The document shown is nobody's: it is not the
    /// one anyone writes in, and nothing done here is for a server.
    pub fn open_against(
        plugins: &[Arc<dyn Plugin>],
        may: Arc<dyn ed_model::Policy>,
        snapshot: &[u8],
        old: &[u8],
    ) -> Result<Self, String> {
        let registry = Arc::new(Registry::build(plugins).map_err(|error| format!("{error:?}"))?);
        let now = Document::from_snapshot(snapshot).map_err(|error| format!("{error:?}"))?;
        let old = Document::from_snapshot(old).map_err(|error| format!("{error:?}"))?;
        // Two documents that share no history — versions the old editor stored, each read in by
        // itself — are read against each other by their words.
        if unrelated(&now, &old) {
            let (shown, marked, records) = by_words(&registry, &now, &old);
            let mut session = Self::of(&registry, may, 7, 1, 0, shown);
            session.mark_compared(marked);
            session.against = records;
            return Ok(session);
        }
        let mut differs = differences(&registry, &now, &old, false);
        let (shown, back) = put_back(&registry, &now, &old, &differs.gone);
        for (record, from, to) in back {
            differs.marked.push(Marked { from, to, color: Color(DELETED), struck: true, under: false });
            // What was taken out is told where it stands again; told once, where its first part is.
            if let Some((_, place)) =
                differs.records.get_mut(record).filter(|(_, place)| *place == Where::Nowhere)
            {
                *place = Where::Char(from);
            }
        }
        let mut session = Self::of(&registry, may, 7, 1, 0, shown);
        session.mark_compared(differs.marked);
        session.against = differs.records;
        Ok(session)
    }

    fn of(
        registry: &Arc<Registry>,
        may: Arc<dyn ed_model::Policy>,
        actor: u64,
        first_counter: u64,
        seq: u64,
        doc: Document,
    ) -> Self {
        let replica = Replica::new(ActorId::new(actor), doc, seq, may);
        let editor = Editor::new(Arc::clone(registry), replica, first_counter);
        let pages = Paginator::new(Arc::clone(registry.layouts()), Policy::default(), a4());
        let mut view = View::new(editor, pages);
        view.press(Motion::DocStart, false);
        let mut session = Self {
            view,
            fonts: Fonts::new(),
            by_digest: BTreeMap::new(),
            outbox: Vec::new(),
            suggests: false,
            suggests_as: None,
            elsewhere: false,
            against: Vec::new(),
            compared: Vec::new(),
            looks: true,
            marked_as: BTreeMap::new(),
        };
        // What the document came with — open suggestions, comments — shows from the start.
        session.mark_suggested();
        session
    }

    /// How the document differs from the earlier version it was opened against (`open_against`),
    /// told as `compare` tells; nothing for a document opened by itself.
    pub fn differences(&self) -> Vec<u8> {
        let doc = self.view.editor().view();
        let records = self.against.iter().filter(|(said, _)| self.tells(said));
        let records = records.map(|(said, place)| place.told(doc, said.clone())).collect();
        let mut out = Out::default();
        self.told(records, None, &mut out);
        out.0
    }

    pub fn view(&self) -> &View {
        &self.view
    }

    /// From now on the user may do what this allows: the seat they hold was changed while they
    /// sat in it. What else they try is refused here at once, as the server refuses it.
    pub fn seat_as(&mut self, may: Arc<dyn ed_model::Policy>) {
        self.view.edit(|editor| editor.set_policy(may));
    }

    /// How many steps there are to take back: a mark for `join_since`.
    pub fn steps(&self) -> u32 {
        u32::try_from(self.view.editor().steps()).unwrap_or(u32::MAX)
    }

    /// Make one step of what was done since a mark: several commands taken back together.
    pub fn join_since(&mut self, mark: u32) {
        let mark = usize::try_from(mark).unwrap_or(usize::MAX);
        self.view.edit(|editor| editor.join_since(mark));
    }

    /// Keep plugins quiet from now on, their names with spaces between: an editor that offers less
    /// than the document can hold. Their commands are unknown here and nothing typed or pasted
    /// makes what they make; what the document holds of theirs is shown as ever.
    pub fn keep_quiet(&mut self, plugins: &str) {
        let names: Vec<Name> = plugins.split_whitespace().map(Name::new).collect();
        self.view.edit(|editor| editor.keep_quiet(names));
    }

    fn fonts_changed(&mut self) {
        let fonts = Arc::new(self.fonts.clone());
        // The fonts change; what else the pages read — this view's stand-ins, a reading layout — stays.
        self.view.set_up(|pages| pages.set_resources(pages.resources().clone().with(fonts)));
    }

    /// Give the editor a font file under a family name. `false` if the bytes are not a font.
    pub fn add_font(&mut self, family: &str, bold: bool, italic: bool, bytes: Vec<u8>) -> bool {
        self.add_font_at(family, bold, italic, bytes, 0)
    }

    /// As `add_font`, a file of many weights read at `weight` (400 is regular, 700 bold) and not
    /// at the one it starts from; nought, or a file of one weight, is the file as it is.
    pub fn add_font_at(
        &mut self,
        family: &str,
        bold: bool,
        italic: bool,
        bytes: Vec<u8>,
        weight: u16,
    ) -> bool {
        let Some(font) = Font::at_weight(bytes, (weight != 0).then_some(weight)) else {
            return false;
        };
        // The font drawn heavier or slanted, for a family with no file for that, has the same shapes.
        for (heavy, slanted) in [(false, false), (true, false), (false, true), (true, true)] {
            let styled = font.styled(heavy, slanted);
            self.by_digest.insert(styled.digest(), styled);
        }
        self.fonts.add(family, bold, italic, font);
        self.fonts_changed();
        true
    }

    /// Text no named font has a glyph for is looked for in this family next.
    pub fn fall_back_to(&mut self, family: &str) {
        self.fonts.fall_back_to(family);
        self.fonts_changed();
    }

    fn sent(&mut self, txn: Option<Txn>) -> Done {
        match txn {
            Some(txn) => {
                self.outbox.push(txn);
                Done::Changed
            }
            None => Done::Nothing,
        }
    }

    fn receive(&mut self, bytes: &[u8]) -> Option<Done> {
        let mut input = In(bytes);
        let mut commits = Vec::new();
        while !input.is_empty() {
            commits.push(Commit::decode(input.bytes()?).ok()?);
        }
        Some(match self.view.edit(|editor| editor.receive(&commits)) {
            Ok(Received::Changed) => Done::Changed,
            Ok(Received::Unchanged) => Done::Nothing,
            Err(error) => Done::Refused(format!("{error:?}")),
        })
    }

    /// While the user suggests: see that what a command writes next goes into a suggestion — the one
    /// being written, or a new one where the caret was put elsewhere since. One that still holds
    /// nothing is used again, so that moving about opens none.
    fn suggest_here(&mut self) {
        if !self.suggests {
            return;
        }
        let who = self.suggests_as.clone();
        let editor = self.view.editor();
        let current = editor.suggesting();
        let empty = current
            .and_then(|id| editor.view().suggestion(id))
            .is_some_and(|open| open.done.is_empty() && open.proposed.is_empty());
        if current.is_none() || (self.elsewhere && !empty) {
            let txn = self.view.edit(|editor| editor.start_suggesting(who));
            self.outbox.extend(txn);
        }
        self.elsewhere = false;
    }

    /// Lay colours over what the open suggestions wrote and what they would take out: green behind
    /// the one, red behind the other, a red stroke where a block would be joined to the one before.
    fn mark_suggested(&mut self) {
        // What the plugins want laid behind the text: what comments are about, what suggestions
        // wrote and would take out.
        let doc = self.view.editor().view().clone();
        let over = self.view.editor().registry().laid_over(&doc);
        let over = over.into_iter().map(|laid| Marked {
            from: laid.from,
            to: laid.to,
            color: laid.color,
            struck: laid.struck,
            under: false,
        });
        self.view.set_marked(LAID_OVER, over.collect());
    }

    /// A record: put other words in place of one of the places the last search found — or, with
    /// no words, take the place's words away. Nothing where the place is gone.
    fn replace_found(&mut self, input: &mut In<'_>) -> Option<Done> {
        let index = usize::try_from(input.word()?).ok()?;
        let words = input.str()?;
        self.elsewhere = true;
        if !self.view.pick_found(index) {
            return Some(Done::Nothing);
        }
        self.suggest_here();
        let (name, args) = if words.is_empty() {
            ("delete-backward", Args::new())
        } else {
            ("insert-text", Args::new().with("text", AttrValue::Str(Arc::from(words))))
        };
        Some(match self.view.run(&Name::new(name), &args) {
            Ok(Ran::NotApplicable) => Done::Nothing,
            Ok(Ran::Selected) => Done::Selected,
            Ok(Ran::Sent(txn)) => self.sent(Some(txn)),
            Err(error) => Done::Refused(format!("{error:?}")),
        })
    }

    /// The records that pick by something other than a place of a page: one end to another as
    /// `selection` told them earlier (17), or one of the places the last search found, counted
    /// from none (16).
    fn picks(&mut self, code: u32, input: &mut In<'_>) -> Option<Done> {
        self.elsewhere = true;
        let moved = if code == 17 {
            let (anchor, head) = (Self::end(input)?, Self::end(input)?);
            self.view.select_ends(anchor, head)
        } else {
            self.view.pick_found(usize::try_from(input.word()?).ok()?)
        };
        Some(if moved { Done::Selected } else { Done::Nothing })
    }

    /// How this user's view shows the document, which changes nothing in it: laid out to be read
    /// on a small screen (15), with something folded away (19), or with room kept after a block (20).
    fn shows(&mut self, code: u32, input: &mut In<'_>) -> Option<Done> {
        if code == 20 {
            // Keep room after a block, named by its id, in this view alone: a length, or none.
            let (node, room) = (input.str()?.parse::<ed_model::NodeId>().ok()?, input.word()?);
            let room = (room > 0).then(|| Au(i32::try_from(room).unwrap_or(i32::MAX)));
            self.view.keep_room_after(node, room);
            return Some(Done::Nothing);
        }
        if code == 19 || code == 21 {
            // Fold what a name means — a clause, down to its title, or with 21 title and all — in
            // this view alone, or with a flag of no show it whole again.
            let (name, folded) = (input.str()?, input.flag()?);
            self.view.fold_as(name, folded, code == 21);
            return Some(Done::Nothing);
        }
        // Lay the document out to be read on a small screen — one column on the sheet given,
        // without what belongs to print — or, with a flag of no, as it is printed. The document
        // does not change, as with a zoom.
        let reading = input.flag()?;
        let geometry = sheet(input)?;
        self.view.set_up(|pages| {
            pages.set_reading(reading);
            pages.set_geometry(geometry);
        });
        Some(Done::Nothing)
    }

    /// One record. `None` if it cannot be read.
    fn one(&mut self, input: &mut In<'_>) -> Option<Done> {
        let moved = |moved: bool| if moved { Done::Selected } else { Done::Nothing };
        Some(match input.word()? {
            1 => {
                let (page, x, y) = (input.word()?, input.au()?, input.au()?);
                let extend = input.flag()?;
                self.elsewhere |= !extend;
                moved(self.view.click(usize::try_from(page).ok()?, x, y, extend))
            }
            2 => {
                let motion = motion(input.word()?)?;
                let extend = input.flag()?;
                self.elsewhere |= !extend;
                moved(self.view.press(motion, extend))
            }
            3 => {
                let name = Name::new(input.str()?);
                let args = args(input)?;
                self.suggest_here();
                let stood = self.view.editor().selection();
                match self.view.run(&name, &args) {
                    Ok(Ran::NotApplicable) => Done::Nothing,
                    Ok(Ran::Selected) => {
                        // A command that put the caret elsewhere — a block picked by its name —
                        // is as a press there: what is suggested next is a suggestion of its own.
                        self.elsewhere |= self.view.editor().selection() != stood;
                        Done::Selected
                    }
                    Ok(Ran::Sent(txn)) => self.sent(Some(txn)),
                    Err(error) => Done::Refused(format!("{error:?}")),
                }
            }
            4 => {
                let txn = self.view.write(Editor::undo);
                self.sent(txn)
            }
            5 => {
                let txn = self.view.write(Editor::redo);
                self.sent(txn)
            }
            6 => {
                self.view.layout(usize::try_from(input.word()?).ok()?);
                Done::Nothing
            }
            7 => {
                let geometry = sheet(input)?;
                self.view.set_up(|pages| pages.set_geometry(geometry));
                Done::Changed
            }
            8 => self.receive(input.bytes()?)?,
            9 => {
                let (page, x, y) = (input.word()?, input.au()?, input.au()?);
                let what = match input.word()? {
                    0 => Pick::Word,
                    1 => Pick::Block,
                    2 => Pick::More,
                    _ => return None,
                };
                moved(self.view.pick(usize::try_from(page).ok()?, x, y, what))
            }
            10 => {
                self.view.edit(Editor::break_step);
                Done::Nothing
            }
            // Turn what is picked round: its other end is the one that moves now.
            13 => moved(self.view.turn()),
            code @ (16 | 17) => self.picks(code, input)?,
            18 => self.replace_found(input)?,
            code @ (15 | 19 | 20 | 21) => self.shows(code, input)?,
            14 => {
                // From now on what the user writes is suggested, under the name they give; or, with
                // a flag of no, written as before.
                let (on, who) = (input.flag()?, input.str()?);
                self.suggests_as = (on && !who.is_empty()).then(|| AttrValue::Str(Arc::from(who)));
                self.suggests = on;
                self.elsewhere = true;
                if !on {
                    self.view.edit(Editor::stop_suggesting);
                }
                Done::Nothing
            }
            code @ (12 | 22) => {
                // Make the document read again as an earlier version of itself did: its snapshot; with
                // 22, only its own blocks that say a setting — a name and a value — as those that did.
                let snapshot = input.bytes()?;
                let within = if code == 22 { Some(within(input.str()?, input.str()?)) } else { None };
                let Ok(old) = Document::from_snapshot(snapshot) else {
                    return Some(Done::Refused("a version that cannot be read".to_owned()));
                };
                match self.view.write(|editor| editor.restore(&old, within.as_ref().map(|one| one as _))) {
                    Ok(txn) => self.sent(txn),
                    Err(reason) => Done::Refused(reason),
                }
            }
            11 => {
                // Start again from the server's document, after too long away to be told what was
                // missed: the last commit it holds, the last of this user's it had taken, the document.
                let (seq, acked) = (input.long()?, input.long()?);
                let Ok(doc) = Document::from_snapshot(input.bytes()?) else {
                    return Some(Done::Refused("a document that cannot be read".to_owned()));
                };
                self.view.edit(|editor| editor.reset(doc, seq, acked));
                Done::Changed
            }
            _ => return None,
        })
    }

    /// Do what a request asks, record by record, and say how things stand afterwards.
    pub fn dispatch(&mut self, request: &[u8]) -> Vec<u8> {
        let mut input = In(request);
        let selection = self.view.editor().selection();
        let folded = (self.view.folded(), self.view.folded_whole());
        let mut done = Vec::new();
        while !input.is_empty() {
            let Some(one) = self.one(&mut input) else {
                done.push(Done::Refused("a request that cannot be read".to_owned()));
                break;
            };
            done.push(one);
        }
        if done.contains(&Done::Changed) {
            self.mark_suggested();
        }
        let caret = self.view.caret_box();
        let pages = self.view.pages();
        let mut flags = 0;
        if done.contains(&Done::Changed) {
            flags |= DOC_CHANGED;
        }
        if self.view.editor().selection() != selection {
            flags |= SELECTION_CHANGED;
        }
        if pages.is_complete() {
            flags |= PAGES_COMPLETE;
        }
        if pages.gave_up() {
            flags |= PAGES_GAVE_UP;
        }
        if (self.view.folded(), self.view.folded_whole()) != folded {
            flags |= FOLDS_CHANGED;
        }
        if pages.sections().nth(1).is_some() {
            flags |= SECTIONS;
        }
        let mut out = Out::default();
        out.word(MAGIC);
        out.word(VERSION);
        out.word(flags);
        out.count(pages.pages().len());
        let sheet = pages.geometry();
        out.au(sheet.width);
        out.au(sheet.height);
        let (page, at) = caret.map_or((NOWHERE, [Au::ZERO; 4]), |(page, at)| {
            (u32::try_from(page).unwrap_or(NOWHERE), [at.x, at.y, at.width, at.height])
        });
        out.word(page);
        for length in at {
            out.au(length);
        }
        out.count(done.len());
        for one in &done {
            match one {
                Done::Nothing => out.word(0),
                Done::Selected => out.word(1),
                Done::Changed => out.word(2),
                Done::Refused(reason) => {
                    out.word(3);
                    out.bytes(reason.as_bytes());
                }
            }
        }
        out.0
    }

    fn painted(&self, page: u32) -> Option<List> {
        self.view.show(usize::try_from(page).ok()?)
    }

    /// What one page shows, as the bytes of `ed-display`. Empty if there is no such page.
    pub fn page(&self, page: u32) -> Vec<u8> {
        self.painted(page).map(|list| encode(&list)).unwrap_or_default()
    }

    /// For each of `count` pages from `first`, 16 bytes that change when what the page shows changes.
    /// Pages not made yet are left out.
    pub fn digests(&self, first: u32, count: u32) -> Vec<u8> {
        let mut out = Vec::new();
        for page in first..first.saturating_add(count) {
            let Some(list) = self.painted(page) else {
                break;
            };
            out.extend_from_slice(&list.digest().to_le_bytes());
        }
        out
    }

    /// The marks of caret and picked text on one page: the list to draw under the page's content, as a
    /// run of bytes, then the list to draw over it.
    pub fn overlay(&self, page: u32) -> Vec<u8> {
        let overlay = self.view.overlay(usize::try_from(page).unwrap_or(usize::MAX));
        let mut out = Out::default();
        out.bytes(&encode(&overlay.behind));
        out.bytes(&encode(&overlay.front));
        out.0
    }

    /// The tables ruled on one page, as words: their count, then for each its box (`x y width height`,
    /// 1/64 point from the sheet's corner), the count of its lines across and where each stands from
    /// the box's top, the number in the table of each row between them, and for each row the count
    /// of its upright lines and where each stands from the box's left edge.
    pub fn grids(&self, page: u32) -> Vec<u8> {
        let pages = self.view.pages();
        let mut out = Out::default();
        let Some(made) = pages.pages().get(usize::try_from(page).unwrap_or(usize::MAX)) else {
            out.count(0);
            return out.0;
        };
        let boxes = ed_layout::boxes_of_page(made);
        let grids = ed_layout::grids_in(&boxes, made.sheet.rtl);
        out.count(grids.len());
        for (_, at, grid) in grids {
            for side in [at.x, at.y, at.width, at.height] {
                out.au(side);
            }
            out.count(grid.tops.len());
            for top in &grid.tops {
                out.au(*top);
            }
            for row in grid.rows.iter().take(grid.tops.len().saturating_sub(1)) {
                out.count(*row);
            }
            for edges in grid.edges.iter().take(grid.tops.len().saturating_sub(1)) {
                out.count(edges.len());
                for x in edges {
                    out.au(*x);
                }
            }
        }
        out.0
    }

    /// Where the two ends of what is picked stand: for each — the end that stays, then the end that
    /// moves — its page and its caret's `x`, `y` and height, a word each. Empty where nothing is
    /// picked. What draws the two handles a finger takes hold of.
    pub fn ends(&mut self) -> Vec<u8> {
        let mut out = Out::default();
        for (page, at) in self.view.ends().into_iter().flatten() {
            out.count(page);
            out.au(at.x);
            out.au(at.y);
            out.au(at.height);
        }
        out.0
    }

    /// The room this view keeps after blocks: their count, then each block's id and the room, in
    /// 1/64 point.
    pub fn rooms_after(&self) -> Vec<u8> {
        let rooms = self.view.rooms_after();
        let mut out = Out::default();
        out.count(rooms.len());
        for (node, room) in rooms {
            out.bytes(node.to_string().as_bytes());
            out.au(room);
        }
        out.0
    }

    /// The names of what this view has folded whole, title and all: their count, then each name.
    pub fn folded_whole(&self) -> Vec<u8> {
        let names = self.view.folded_whole();
        let mut out = Out::default();
        out.count(names.len());
        for name in names {
            out.bytes(name.as_bytes());
        }
        out.0
    }

    /// The names of what this view has folded away — clauses, each down to its title: their
    /// count, then each name.
    pub fn folded(&self) -> Vec<u8> {
        let names = self.view.folded();
        let mut out = Out::default();
        out.count(names.len());
        for name in names {
            out.bytes(name.as_bytes());
        }
        out.0
    }

    /// Draw no caret, or draw it again: what a page says of a document its user only reads.
    pub fn show_caret(&mut self, shown: bool) {
        self.view.set_caretless(!shown);
    }

    /// The two ends of what is picked, as blocks are named and counted in: the end that stays,
    /// then the end that moves — each its block's id and how far into the block's text, in
    /// UTF-16 units, with spaces between. Empty with no caret.
    pub fn picked_ends(&self) -> String {
        let end = |at: Hit| format!("{} {}", at.node, at.offset);
        match (self.view.anchor(), self.view.head()) {
            (Some(anchor), Some(head)) => format!("{} {}", end(anchor), end(head)),
            _ => String::new(),
        }
    }

    /// Where the user's caret or picked text is, to tell the others: two ends, each a word (0 the start
    /// of a block, 1 before a character, 2 after one) and the block's or the character's id as two
    /// numbers of two words. Empty with no caret.
    pub fn selection(&self) -> Vec<u8> {
        let mut out = Out::default();
        let Some(selection) = self.view.editor().selection() else {
            return out.0;
        };
        for end in [selection.anchor, selection.head] {
            let (kind, id) = match end {
                Anchor::Start(node) => (0, node),
                Anchor::Elem(id, Side::Before) => (1, id),
                Anchor::Elem(id, Side::After) => (2, id),
            };
            out.word(kind);
            out.long(id.actor().get());
            out.long(id.counter());
        }
        out.0
    }

    /// Show where another user is, as their `selection` says, in a colour (red, green, blue and how
    /// solid, a byte each), under a number of the caller's choosing; with nothing for a selection, show
    /// them no longer. `false` for a selection that cannot be read, which shows nothing.
    pub fn show_other(&mut self, who: u64, selection: &[u8], color: u32) -> bool {
        if selection.is_empty() {
            self.view.set_other(who, None);
            return true;
        }
        let mut input = In(selection);
        let ends = Self::end(&mut input).zip(Self::end(&mut input)).filter(|_| input.is_empty());
        let other =
            ends.map(|(anchor, head)| Other { selection: Selection { anchor, head }, color: Color(color) });
        self.view.set_other(who, other);
        other.is_some()
    }

    /// The first place the last search found that starts at the caret or after it, counted from
    /// none; the largest number there is where every place is before the caret.
    pub fn found_onward(&self) -> u32 {
        self.view.found_onward().and_then(|index| u32::try_from(index).ok()).unwrap_or(u32::MAX)
    }

    /// Draw a line under stretches of text, as one group in place of what the group showed
    /// before: words that are not spelt as any a dictionary knows. The request: the group's
    /// name, the colour, a count, and for each stretch the number of its block among the blocks
    /// of text in reading order — as `blocks` tells them — and where it starts and ends in the
    /// block in UTF-16 units. The answer is how many are shown. Nothing of it is the document's.
    pub fn underline(&mut self, request: &[u8]) -> u32 {
        let mut input = In(request);
        let Some((group, (color, count))) = input.str().zip(input.word().zip(input.word())) else {
            return 0;
        };
        let doc = self.view.editor().view();
        let blocks = ed_api::text_nodes(doc);
        let mut marked = Vec::new();
        for _ in 0..count {
            let Some((index, (from, to))) = input.word().zip(input.word().zip(input.word())) else {
                return 0;
            };
            let Some(node) = usize::try_from(index).ok().and_then(|index| blocks.get(index)).copied() else {
                continue;
            };
            let end = doc.text_len(node).unwrap_or(0);
            let (from, to) = (u64::from(from).min(end), u64::from(to).min(end));
            let ends = doc.anchor_at(node, from, Side::Before).zip(doc.anchor_at(node, to, Side::After));
            if let Some((from, to)) = ends.filter(|_| from < to) {
                marked.push(Marked { from, to, color: Color(color), struck: false, under: true });
            }
        }
        let shown = u32::try_from(marked.len()).unwrap_or(u32::MAX);
        self.view.set_marked(group, marked);
        shown
    }

    /// Where a caret would stand at a place of a page (`x` and `y` in 1/64 point), without putting
    /// it there: five words — whether the place lies in the picked text, then the page and the
    /// caret's `x`, `y` and height. Empty where there is no text to stand in.
    pub fn aim(&mut self, page: u32, x: i32, y: i32) -> Vec<u8> {
        let mut out = Out::default();
        let found = usize::try_from(page).ok().and_then(|page| self.view.aim(page, Au(x), Au(y)));
        if let Some((page, caret, inside)) = found {
            out.word(u32::from(inside));
            out.count(page);
            out.au(caret.x);
            out.au(caret.y);
            out.au(caret.height);
        }
        out.0
    }

    /// Each page made, as JSON: its sheet in 1/64 point (`width`, `height`, `top`, `bottom`,
    /// `start`, `end`, `rtl`), the number it shows (`shown`), the block its section starts at
    /// (`section`, null in the document's own), and the block of the document its text starts in
    /// (`first`) with whether an earlier page holds that block's start (`continues`) and the block
    /// after it (`next`) (ADR 0068).
    pub fn page_sheets(&self) -> String {
        let pages = self.view.pages();
        let doc = self.view.editor().view();
        let id = |node: Option<ed_model::NodeId>| {
            node.map_or_else(|| "null".to_owned(), |node| format!("\"{node}\""))
        };
        let order: Vec<ed_model::NodeId> = match doc.root().body() {
            ed_model::Body::Blocks(children) => children
                .iter()
                .map(ed_model::Child::node)
                .filter(|child| child.is_live() && !ed_api::is_hidden(child))
                .map(|child| child.id())
                .collect(),
            _ => Vec::new(),
        };
        let after = |node: Option<ed_model::NodeId>| {
            let at = order.iter().position(|found| Some(*found) == node)?;
            order.get(at.saturating_add(1)).copied()
        };
        let each: Vec<String> = pages
            .pages()
            .iter()
            .map(|page| {
                let sheet = page.sheet;
                let (first, continues) = page.first_block().map_or((None, false), |(node, more)| (Some(node), more));
                format!(
                    r#"{{"width":{},"height":{},"top":{},"bottom":{},"start":{},"end":{},"rtl":{},"shown":{},"section":{},"first":{},"continues":{},"next":{}}}"#,
                    sheet.width.0,
                    sheet.height.0,
                    sheet.top.0,
                    sheet.bottom.0,
                    sheet.start.0,
                    sheet.end.0,
                    sheet.rtl,
                    page.shown,
                    id(page.section),
                    id(first),
                    continues,
                    id(after(first))
                )
            })
            .collect();
        format!("[{}]", each.join(","))
    }

    /// The sheet the pages are made on now — the document's own where it says one —: its width
    /// and height, the margins at its top and bottom, at the edge lines start at and at the
    /// other, in 1/64 point, and a word that says whether lines start at the right.
    pub fn sheet(&self) -> Vec<u8> {
        let geometry = self.view.pages().geometry();
        let mut out = Out::default();
        for length in
            [geometry.width, geometry.height, geometry.top, geometry.bottom, geometry.start, geometry.end]
        {
            out.au(length);
        }
        out.word(u32::from(geometry.rtl));
        out.0
    }

    /// Where the text at a place of a page leads, if it leads anywhere: the address, or nothing.
    /// For a pointer that says so before the text is clicked.
    pub fn link_at(&mut self, page: u32, x: i32, y: i32) -> String {
        let found = usize::try_from(page).ok().and_then(|page| self.view.sign_at(page, Au(x), Au(y)));
        let Some((node, offset)) = found else {
            return String::new();
        };
        let doc = self.view.editor().view();
        let link = ed_api::prop_key(&Name::new("link"), true);
        let said = doc.ids_between(node, offset, offset.saturating_add(1)).and_then(|ids| {
            ids.iter().find_map(|range| {
                doc.char_props(range).iter().find_map(|(_, props)| match props.get(link) {
                    Some(AttrValue::Str(address)) => Some(address.to_string()),
                    _ => None,
                })
            })
        });
        said.unwrap_or_default()
    }

    /// Look for words in all the text that is shown and lay a colour over every place they stand
    /// at. The request: the words, a word of flags (1: capitals are other letters than small
    /// ones; 2: whole words only) and the colour. The answer is how many places were found, at
    /// most five thousand; looking for no words finds none and takes the colour away. Arabic is
    /// read over its short vowels and lengthened joins, and every shape of alef is an alef.
    pub fn find(&mut self, request: &[u8]) -> u32 {
        let mut input = In(request);
        let Some((words, (flags, color))) = input.str().zip(input.word().zip(input.word())) else {
            return 0;
        };
        let wanted = ed_engine::Wanted { words, exact_case: flags & 1 != 0, whole_words: flags & 2 != 0 };
        u32::try_from(self.view.find(&wanted, Color(color))).unwrap_or(u32::MAX)
    }

    /// Lay colours over stretches of text for the application — what a note is about, what a search
    /// found — as one group, in place of what the group showed before. The request: the group's name,
    /// a count, and for each stretch the name of its block (as the product's `blocks` question knows
    /// it), where it starts and ends in the block in UTF-16 units (past the end is the end), and its
    /// colour. The answer is how many are shown: a stretch whose block is not there, or that holds
    /// nothing, is not. Nothing of it is the document's: it is not stored and nobody else sees it.
    pub fn mark(&mut self, request: &[u8]) -> u32 {
        let mut input = In(request);
        let Some((group, count)) = input.str().zip(input.word()) else {
            return 0;
        };
        let editor = self.view.editor();
        let doc = editor.view();
        let mut marked = Vec::new();
        let mut asked_as = Vec::new();
        for index in 0..count {
            let Some(((name, from), (to, color))) =
                input.str().zip(input.word()).zip(input.word().zip(input.word()))
            else {
                return 0;
            };
            let asked = Args::new().with("ref", AttrValue::Str(Arc::from(name)));
            let found = editor.registry().ask(&Name::new("blocks"), doc, &asked).unwrap_or_default();
            let Some((node, _)) = found.first().and_then(|block| block.at) else {
                continue;
            };
            let end = doc.text_len(node).unwrap_or(0);
            let (from, to) = (u64::from(from).min(end), u64::from(to).min(end));
            let ends = doc.anchor_at(node, from, Side::Before).zip(doc.anchor_at(node, to, Side::After));
            if let Some((from, to)) = ends.filter(|_| from < to) {
                marked.push(Marked { from, to, color: Color(color), struck: false, under: false });
                asked_as.push(index);
            }
        }
        let shown = u32::try_from(marked.len()).unwrap_or(u32::MAX);
        self.view.set_marked(group, marked);
        if asked_as.is_empty() {
            self.marked_as.remove(group);
        } else {
            self.marked_as.insert(group.to_owned(), asked_as);
        }
        shown
    }

    /// A click on a highlighted part of a proposed wording, in page coordinates.
    pub fn preview_target(&self, page: u32, x: i32, y: i32) -> u32 {
        let Some(list) = self.painted(page) else { return 0 };
        list.targets
            .iter()
            .rev()
            .find_map(|(rect, target)| {
                let inside = rect.x.0 <= x
                    && x < rect.x.plus(rect.width).0
                    && rect.y.0 <= y
                    && y < rect.y.plus(rect.height).0;
                inside.then_some(*target)
            })
            .unwrap_or(0)
    }

    fn preview_marks(input: &mut In<'_>, words: &str) -> Option<Vec<ed_layout::StandInMark>> {
        let mut marks = Vec::new();
        let mut last = 0;
        for _ in 0..input.word()? {
            let from = usize::try_from(input.word()?).ok()?;
            let to = usize::try_from(input.word()?).ok()?;
            let color = Color(input.word()?);
            let target = input.word()?;
            if from < last || from >= to || words.get(from..to).is_none() || target == 0 {
                return None;
            }
            marks.push(ed_layout::StandInMark { from, to, color, target });
            last = to;
        }
        Some(marks)
    }

    /// Show words in place of stretches of blocks in this view alone — what a reviewer proposed in
    /// place of a paragraph's words, say — in place of those shown before. The request: a count,
    /// and for each the name of its block (as the product's `blocks` question knows it), where the
    /// stretch starts and ends in UTF-16 units (the same where words are put in and nothing taken
    /// out), the words, their ink and the colour behind them (0 for the text's own), and 1 where
    /// they are struck through. Bit 1 adds a count of marks, then a start byte, end byte,
    /// colour and nonzero click target per mark. The answer is how many stretches are shown.
    pub fn stand_in(&mut self, request: &[u8]) -> u32 {
        let mut input = In(request);
        let Some(count) = input.word() else {
            return 0;
        };
        let editor = self.view.editor();
        let doc = editor.view();
        let mut all: BTreeMap<ed_model::NodeId, Vec<ed_layout::StandIn>> = BTreeMap::new();
        let mut shown = 0_u32;
        for _ in 0..count {
            let Some((((name, from), (to, words)), ((ink, behind), struck))) = input
                .str()
                .zip(input.word())
                .zip(input.word().zip(input.str()))
                .zip(input.word().zip(input.word()).zip(input.word()))
            else {
                return 0;
            };
            let marks = if struck & 2 == 0 {
                Vec::new()
            } else {
                let Some(marks) = Self::preview_marks(&mut input, words) else { return 0 };
                marks
            };
            let asked = Args::new().with("ref", AttrValue::Str(Arc::from(name)));
            let found = editor.registry().ask(&Name::new("blocks"), doc, &asked).unwrap_or_default();
            let Some((node, _)) = found.first().and_then(|block| block.at) else {
                continue;
            };
            let end = doc.text_len(node).unwrap_or(0);
            let (from, to) = (u64::from(from).min(end), u64::from(to).min(end));
            if from > to || (from == to && words.is_empty()) {
                continue;
            }
            let colour = |value: u32| (value != 0).then_some(Color(value));
            let list = all.entry(node).or_default();
            if list.iter().any(|one| {
                (from < one.to && one.from < to) || (from == to && one.from == from && one.to == to)
            }) {
                continue;
            }
            list.push(ed_layout::StandIn {
                from,
                to,
                words: Arc::from(words),
                ink: colour(ink),
                behind: colour(behind),
                struck: struck & 1 != 0,
                marks,
            });
            shown = shown.saturating_add(1);
        }
        for list in all.values_mut() {
            list.sort_by_key(|one| (one.from, one.to));
        }
        self.view.set_up(|pages| pages.set_stand_ins(ed_layout::StandIns(all)));
        shown
    }

    /// Pick nothing and stand nowhere: what an application's own side puts back after it
    /// picked a block to read it, where no caret stood before.
    pub fn deselect(&mut self) {
        self.view.edit(|editor| editor.select(None));
    }

    /// Which stretches of a group the caret stands in or at an end of, each by its place among
    /// those the application asked for: wherever the text they were laid over is now.
    pub fn marked_at(&self, group: &str) -> Vec<u32> {
        let asked_as = self.marked_as.get(group);
        let which = |shown: usize| asked_as.and_then(|asked| asked.get(shown)).copied();
        self.view.marked_at(group).into_iter().filter_map(which).collect()
    }

    /// Where the others' carets stand on a page, for writing their names beside them: a count, then
    /// for each their number (two words) and the caret's place and size, in 1/64 point.
    pub fn others(&self, page: u32) -> Vec<u8> {
        let others = self.view.others(usize::try_from(page).unwrap_or(usize::MAX));
        let mut out = Out::default();
        out.count(others.len());
        for (who, rect) in others {
            out.long(who);
            for side in [rect.x, rect.y, rect.width, rect.height] {
                out.au(side);
            }
        }
        out.0
    }

    /// What the shell adds when it draws a font's glyphs, the font's digest in four words, low
    /// first: 1 where they are drawn heavier, 2 where they are slanted, 3 for both; nought for a
    /// font drawn as its file is, or one not known. A family with no bold or italic file is
    /// drawn so (`ed_text::Font::styled`).
    pub fn font_look(&self, request: &[u8]) -> u32 {
        let look = Self::digest(&mut In(request)).and_then(|digest| self.by_digest.get(&digest)?.look());
        look.map_or(0, |look| u32::from(look.heavy) | u32::from(look.slanted) << 1)
    }

    /// A font's digest as requests say it: four words, low first.
    fn digest(input: &mut In<'_>) -> Option<u128> {
        let mut digest = 0_u128;
        for shift in [0_u32, 32, 64, 96] {
            digest |= u128::from(input.word()?) << shift;
        }
        Some(digest)
    }

    /// The shapes of glyphs. The request is a font's digest in four words, low first, then glyph ids. The
    /// reply is the font's units per em, then per glyph a count of words and that many words: a step's
    /// kind (0 move, 1 line, 2 curve with one control point, 3 curve with two, 4 close) and its numbers as
    /// 32-bit floats, in font units with y upwards. Empty if the font is not known.
    pub fn outlines(&self, request: &[u8]) -> Vec<u8> {
        let mut input = In(request);
        let Some(font) = Self::digest(&mut input).and_then(|digest| self.by_digest.get(&digest)) else {
            return Vec::new();
        };
        let mut out = Out::default();
        out.word(font.units_per_em());
        while let Some(glyph) = input.word() {
            let mut steps = Out::default();
            for seg in font.outline(glyph) {
                let kind = match seg {
                    Seg::Move(_) => 0,
                    Seg::Line(_) => 1,
                    Seg::Quad(_) => 2,
                    Seg::Cubic(_) => 3,
                    Seg::Close => 4,
                };
                steps.word(kind);
                for number in seg.numbers() {
                    steps.word(number.to_bits());
                }
            }
            out.count(steps.0.len() / 4);
            out.0.extend_from_slice(&steps.0);
        }
        out.0
    }

    /// One end of what is picked, as `Session::selection` writes it.
    fn end(input: &mut In<'_>) -> Option<Anchor> {
        let kind = input.word()?;
        let id = ElemId::new(ActorId::new(input.long()?), input.long()?).ok()?;
        Some(match kind {
            0 => Anchor::Start(id),
            1 => Anchor::Elem(id, Side::Before),
            2 => Anchor::Elem(id, Side::After),
            _ => return None,
        })
    }

    /// What a toolbar shows: a word of flags (1 there is something to undo, 2 something to redo), the
    /// name of the kind of the caret's block (empty with no caret), then three lists, each a count and
    /// its entries. The properties all the picked text shares, or the next
    /// text typed would get: name, type, value, as the arguments of a command are written. The names of
    /// properties only part of the picked text has. The attributes of the caret's block: name, type,
    /// value.
    pub fn look(&self) -> Vec<u8> {
        let editor = self.view.editor();
        let schema = editor.registry().schema();
        let look = self.view.look();
        let mut out = Out::default();
        let history = editor.session();
        out.word(u32::from(history.can_undo()) | u32::from(history.can_redo()) << 1);
        let kind = look.kind.and_then(|kind| schema.name_of(kind));
        out.bytes(kind.map_or("", Name::as_str).as_bytes());
        let props: Vec<_> =
            look.props.iter().filter_map(|(key, value)| Some((schema.prop(*key)?.0, value))).collect();
        out.count(props.len());
        for (name, found) in props {
            out.bytes(name.as_str().as_bytes());
            value(&mut out, found);
        }
        let mixed: Vec<_> = look.mixed.iter().filter_map(|key| Some(schema.prop(*key)?.0)).collect();
        out.count(mixed.len());
        for name in mixed {
            out.bytes(name.as_str().as_bytes());
        }
        let attrs: Vec<_> =
            look.attrs.iter().filter_map(|(key, value)| Some((schema.attr(*key)?.0, value))).collect();
        // The size the caret's block gives its text where the text says none of its own, told
        // among what the block says (`size-shown`): what a list of sizes shows there.
        let shown = self.view.head().and_then(|at| {
            let block = editor.view().node(at.node)?;
            Some(AttrValue::Int(i64::from(editor.registry().starts_as(&block)?.size.0)))
        });
        // Where the caret stands: its block's own id, as `blocks` tells it, and how far into
        // the block's text, told among what the block says (`block-id`, `offset`).
        let stands = self.view.head().map(|at| {
            let offset = AttrValue::Int(i64::try_from(at.offset).unwrap_or(i64::MAX));
            (AttrValue::Str(Arc::from(at.node.to_string())), offset)
        });
        let told =
            usize::from(shown.is_some()).saturating_add(stands.as_ref().map_or(0, |_| 2)).saturating_add(4);
        out.count(attrs.len().saturating_add(told));
        for (name, found) in attrs {
            out.bytes(name.as_str().as_bytes());
            value(&mut out, found);
        }
        if let Some(size) = &shown {
            out.bytes(b"size-shown");
            value(&mut out, size);
        }
        // How the text is seen, its block's look with its own (`bold-seen` and the like): null where
        // part of it is so and part is not.
        let seen = [b"bold-seen".as_slice(), b"italic-seen", b"underline-seen", b"strike-seen"];
        for (name, shown) in seen.into_iter().zip(look.shown) {
            out.bytes(name);
            value(&mut out, &shown.map_or(AttrValue::Null, AttrValue::Bool));
        }
        if let Some((block, offset)) = &stands {
            out.bytes(b"block-id");
            value(&mut out, block);
            out.bytes(b"offset");
            value(&mut out, offset);
        }
        out.0
    }

    /// What a plugin says about the document. The request is the question's name and its arguments, as
    /// a command's are written. The reply: a word that is 1, the count of records, and each record a
    /// count of names with their values; or a single word 0 for a question nobody answers, or one that
    /// cannot be read.
    /// A record about a place in the text also says the `kind` of the block it is in, and, if its page
    /// is made, where it stands: `page`, `x`, `y`, `width`, `height` — the box of the object there, or
    /// of a caret at that place. Asked with `on-page` (a page's number, counted from none), only
    /// the records about what stands on that page are told, each with the `index` it has among
    /// all of them: what a page under the mouse is asked about, in a document of any length.
    pub fn ask(&self, request: &[u8]) -> Vec<u8> {
        let mut input = In(request);
        let asked = input.str().map(Name::new).zip(args(&mut input));
        let editor = self.view.editor();
        let on = asked.as_ref().and_then(|(_, args)| match args.get("on-page") {
            Some(AttrValue::Int(page)) => usize::try_from(*page).ok(),
            _ => None,
        });
        let answer = asked.and_then(|(name, args)| {
            editor.registry().ask_with_labels(&name, editor.view(), &args, Some(self.view.pages().labels()))
        });
        let mut out = Out::default();
        let Some(records) = answer else {
            out.word(0);
            return out.0;
        };
        self.told(records, on, &mut out);
        out.0
    }

    /// For controls over whole blocks, the text blocks in reading order without
    /// copying their text. Each has its id, kind, UTF-16 length, start caret if
    /// laid out, and a frame for every page it occupies. Include the end caret
    /// for the requested kind so its controls need no lookup per block.
    pub fn block_positions(&self, ends_of: &str) -> Vec<u8> {
        #[derive(Default)]
        struct Position {
            start: Option<(usize, ed_api::display::Rect)>,
            frames: Vec<(usize, ed_api::display::Rect)>,
        }
        let editor = self.view.editor();
        let blocks = ed_api::text_blocks(editor.view());
        let mut positions = std::collections::BTreeMap::new();
        for (page, sheet) in self.view.pages().pages().iter().enumerate() {
            for (part, area) in ed_layout::boxes_of_page(sheet) {
                let at = positions.entry(part.node).or_insert_with(Position::default);
                if at.start.is_none()
                    && let Some(place) = part.payload.as_ref().and_then(|p| p.caret(area, 0, Affinity::After))
                {
                    at.start = Some((page, place));
                }
                if at.frames.last().is_none_or(|(last, _)| *last != page) {
                    at.frames.push((page, area));
                }
            }
        }
        let mut out = Out::default();
        out.count(blocks.len());
        let rect = |out: &mut Out, page: usize, at: ed_api::display::Rect| {
            out.count(page);
            for side in [at.x, at.y, at.width, at.height] {
                out.au(side);
            }
        };
        let mut places = self.view.pages().places();
        for block in blocks {
            let node = block.id();
            let kind = editor.registry().schema().name_of(block.kind());
            out.bytes(node.to_string().as_bytes());
            out.bytes(kind.map_or("", |name| name.as_str()).as_bytes());
            let length = block.summary().visible_utf16;
            out.long(length);
            if kind.is_some_and(|k| k.as_str() == ends_of)
                && let Some((page, end)) =
                    places.caret(Hit { node, offset: length, affinity: Affinity::After })
            {
                rect(&mut out, page, end);
            } else {
                out.word(NOWHERE);
            }
            let position = positions.remove(&node).unwrap_or_default();
            if let Some((page, start)) = position.start {
                rect(&mut out, page, start);
            } else {
                out.word(NOWHERE);
            }
            out.count(position.frames.len());
            for (page, frame) in position.frames {
                rect(&mut out, page, frame);
            }
        }
        out.0
    }

    /// Write records as an answer: a word that is 1, their count, and each with the kind of its block
    /// and where it stands added.
    fn told(&self, records: Vec<ed_api::Told>, on: Option<usize>, out: &mut Out) {
        let editor = self.view.editor();
        // Asked about one page: only what is about a node that has a part on it, each record with
        // the place it has among all of them.
        let records: Vec<(usize, ed_api::Told)> = match on {
            None => records.into_iter().enumerate().collect(),
            Some(page) => {
                let pages = self.view.pages();
                let there: BTreeSet<ed_model::NodeId> =
                    pages.pages().get(page).map_or_else(BTreeSet::new, |page| {
                        ed_layout::boxes_of_page(page).iter().map(|(part, _)| part.node).collect()
                    });
                let about = |record: &ed_api::Told| record.of.or(record.at.map(|(node, _)| node));
                let on_it = |record: &ed_api::Told| {
                    if record.object
                        && let Some((node, offset)) = record.at
                        && let Some(assigned) = pages.pinned_page(node, offset)
                    {
                        return assigned == page;
                    }
                    about(record).is_some_and(|node| there.contains(&node))
                };
                records.into_iter().enumerate().filter(|(_, record)| on_it(record)).collect()
            }
        };
        out.word(1);
        out.count(records.len());
        // The records of one answer are about many places of few pages: a page's boxes are made once.
        let mut pages = self.view.pages().places();
        for (index, record) in records {
            // Where the record's object stands, if its page is made: in 1/64 point from the sheet's
            // top left corner, as a caret's place is.
            // An object's box; for what is no object, the caret's box at that place.
            let placed = record.at.and_then(|(node, offset)| {
                let object = if record.object { pages.object(node, offset) } else { None };
                object.or_else(|| pages.caret(Hit { node, offset, affinity: Affinity::After }))
            });
            // An object that stands on several lines — a field whose words flow — says where it
            // stands on the lines after its first: `x y width height` of each, with `;` between.
            let more = record.at.filter(|_| record.object).map_or_else(Vec::new, |(node, offset)| {
                pages.object_boxes(node, offset).into_iter().skip(1).collect()
            });
            // A record about a whole node stands where the node's box does.
            let stands = record.of.and_then(|node| pages.frame(node)).or(placed);
            let about = record.of.or(record.at.map(|(node, _)| node));
            let kind = about.and_then(|node| editor.view().node(node)).map(|node| node.kind());
            let kind = kind.and_then(|kind| editor.registry().schema().name_of(kind));
            let mut said = record.said;
            if on.is_some() {
                said = said.with("index", AttrValue::Int(i64::try_from(index).unwrap_or(i64::MAX)));
            }
            if let Some(kind) = kind {
                said = said.with("kind", AttrValue::Str(Arc::from(kind.as_str())));
            }
            // A record about the start of a block of text says the box of each of its parts, on
            // every page: `page x y width height` of each, with `;` between.
            let whole = record.at.filter(|(node, offset)| {
                record.of.is_none() && *offset == 0 && editor.view().text_len(*node).is_some()
            });
            if let Some((node, _)) = whole {
                let parts: Vec<String> = pages
                    .frames(node)
                    .iter()
                    .map(|(page, rect)| {
                        format!("{page} {} {} {} {}", rect.x.0, rect.y.0, rect.width.0, rect.height.0)
                    })
                    .collect();
                if !parts.is_empty() {
                    said = said.with("frames", AttrValue::Str(Arc::from(parts.join(";"))));
                }
            }
            if !more.is_empty() {
                let lines: Vec<String> = more
                    .iter()
                    .map(|rect| format!("{} {} {} {}", rect.x.0, rect.y.0, rect.width.0, rect.height.0))
                    .collect();
                said = said.with("lines", AttrValue::Str(Arc::from(lines.join(";"))));
            }
            if let Some((page, rect)) = stands {
                let sides = [("x", rect.x), ("y", rect.y), ("width", rect.width), ("height", rect.height)];
                said = said.with("page", AttrValue::Int(i64::try_from(page).unwrap_or(i64::MAX)));
                for (name, side) in sides {
                    said = said.with(name, AttrValue::Int(i64::from(side.0)));
                }
            }
            out.count(said.iter().count());
            for (name, found) in said.iter() {
                out.bytes(name.as_bytes());
                value(out, found);
            }
        }
    }

    /// Show how the document differs from an earlier version of itself — its snapshot, as the server
    /// keeps saved versions — and tell it. On the pages: what was written since is laid over in green,
    /// what only changed its look in yellow, a block whose kind or setting changed or that was moved
    /// in blue, and where something was taken out stands a red stroke. The answer is as a question's:
    /// a record each, `what` (`inserted`, `deleted`, `restyled`, `changed`, `moved`), the `text` it
    /// is about, and where it stands. No snapshot shows the differences no longer. A single word 0
    /// for a snapshot that cannot be read. Nothing of it is the document's.
    pub fn compare(&mut self, snapshot: &[u8]) -> Vec<u8> {
        let mut out = Out::default();
        if snapshot.is_empty() {
            self.mark_compared(Vec::new());
            self.told(Vec::new(), None, &mut out);
            return out.0;
        }
        let Ok(old) = Document::from_snapshot(snapshot) else {
            out.word(0);
            return out.0;
        };
        let now = self.view.editor().view().clone();
        let registry = self.view.editor().registry();
        let (marked, records) = if unrelated(&now, &old) {
            // Read by their words, as `open_against` reads them: only what lies on this one's text is laid over it.
            let (_, marked, records) = by_words(registry, &now, &old);
            (marked.into_iter().filter(|one| now.anchor_offset(&one.from).is_some()).collect(), records)
        } else {
            let differs = differences(registry, &now, &old, true);
            (differs.marked, differs.records)
        };
        let records = records.iter().filter(|(said, _)| self.tells(said));
        let records = records.map(|(said, place)| place.told(&now, said.clone())).collect();
        self.mark_compared(marked);
        self.told(records, None, &mut out);
        out.0
    }

    /// Whether what only changed its look is shown and told, in `compare` and `differences`: yellow
    /// on the pages and `restyled` records. An object whose settings changed is told either way.
    pub fn show_looks(&mut self, on: bool) {
        self.looks = on;
        let marked = core::mem::take(&mut self.compared);
        self.mark_compared(marked);
    }

    fn mark_compared(&mut self, marked: Vec<Marked>) {
        let shown = marked.iter().filter(|one| self.looks || one.color != Color(RESTYLED)).copied().collect();
        self.view.set_marked(COMPARED, shown);
        self.compared = marked;
    }

    fn tells(&self, said: &Args) -> bool {
        self.looks || said.get("what") != Some(&AttrValue::Str(Arc::from("restyled")))
    }

    /// What going back to an earlier version would change, told as `compare` tells it but before
    /// anything is done: what would come back is `inserted`, what would go `deleted`. Nothing is
    /// marked and no record has a place. A single word 0 for a snapshot that cannot be read.
    /// With a setting's `name`, only the document's own blocks that say it as `value` would go back.
    pub fn restore_preview(&self, snapshot: &[u8], name: &str, value: &str) -> Vec<u8> {
        let mut out = Out::default();
        let Ok(old) = Document::from_snapshot(snapshot) else {
            out.word(0);
            return out.0;
        };
        let now = self.view.editor().view();
        let old = if name.is_empty() {
            old
        } else if let Some(after) = self.view.editor().session().restored(&old, &within(name, value)) {
            after
        } else {
            out.word(0);
            return out.0;
        };
        let records = if unrelated(&old, now) {
            by_words(self.view.editor().registry(), &old, now).2
        } else {
            differences(self.view.editor().registry(), &old, now, false).records
        };
        let records = records.into_iter().map(|(said, _)| Where::Nowhere.told(now, said)).collect();
        self.told(records, None, &mut out);
        out.0
    }

    /// What a reader sees of the document, as a hash: equal for two documents that read the same
    /// under the same ids. Hexadecimal.
    pub fn visible_hash(&self) -> String {
        format!("{:032x}", self.view.editor().view().visible_hash())
    }

    pub fn picked_text(&self) -> String {
        self.view.picked_text()
    }

    /// Whether the document has nothing in it: one block of text, and that empty. Where a page
    /// shows words that say what to write.
    pub fn is_empty(&self) -> bool {
        let doc = self.view.editor().view();
        let texts = ed_api::text_nodes(doc);
        texts.len() == 1 && texts.first().is_some_and(|only| doc.text_len(*only) == Some(0))
    }

    /// Whether the caret stands in a block of plain text with nothing in it and nothing is picked:
    /// where a page shows words that say what can be written there.
    pub fn at_empty(&self) -> bool {
        let editor = self.view.editor();
        let doc = editor.view();
        let caret = editor.selection().filter(|picked| picked.anchor == picked.head);
        let block = caret.and_then(|caret| doc.anchor_offset(&caret.head)).map(|at| at.container);
        let plain = ed_api::kind_id(&ed_api::Name::new("paragraph"));
        block.is_some_and(|block| {
            doc.text_len(block) == Some(0)
                && doc.node(block).is_some_and(|node| {
                    node.kind() == plain && node.attrs().all(|(_, value, _)| value.is_none())
                })
        })
    }

    /// Whether a command, asked for as a question is, would do something if it were run now: what
    /// a toolbar greys its button by. Nothing is changed.
    pub fn can(&self, request: &[u8]) -> bool {
        let mut input = In(request);
        let asked = input.str().map(Name::new).zip(args(&mut input));
        asked.is_some_and(|(name, args)| self.view.editor().can(&name, &args))
    }

    /// The text of the caret's block from the block's start to the caret, where nothing is picked:
    /// what a page reads to know that a sign was typed at the start of a line — a `/` that opens a
    /// menu. Nothing where text is picked or there is no caret.
    pub fn before_caret(&self) -> String {
        let editor = self.view.editor();
        let Some(picked) = editor.selection().filter(|picked| picked.anchor == picked.head) else {
            return String::new();
        };
        let doc = editor.view();
        let Some(at) = doc.anchor_offset(&picked.head) else {
            return String::new();
        };
        let text = doc.text(at.container).unwrap_or_default();
        let mut units = 0_u64;
        let before = text.chars().take_while(|c| {
            let inside = units < at.offset;
            units = units.saturating_add(u64::try_from(c.len_utf16()).unwrap_or(1));
            inside
        });
        before.collect()
    }

    /// The whole document as HTML, with its looks, titles, lists and tables.
    pub fn html(&self) -> String {
        let editor = self.view.editor();
        ed_html::read(&editor.registry().prose(editor.view(), self.view.pages().geometry()).body)
    }

    /// The whole document as words alone, a block a line.
    pub fn text(&self) -> String {
        let editor = self.view.editor();
        ed_html::plain(&editor.registry().prose(editor.view(), self.view.pages().geometry()).body)
    }

    /// What is picked as HTML, with its looks, titles, lists and tables: what a browser's
    /// clipboard carries beside the plain text, so that it is pasted as it was. Nothing where
    /// nothing is picked.
    pub fn picked_html(&self) -> String {
        let editor = self.view.editor();
        let Some(picked) = editor.selection().filter(|picked| picked.anchor != picked.head) else {
            return String::new();
        };
        let doc = editor.view();
        let mut spans = ed_api::picked_spans(doc, &picked, Some(editor.registry()));
        // A block what is picked only touches the start of is not copied — unless it is a cell
        // picked whole with nothing in it.
        let ends = spans.first().zip(spans.last()).map(|(first, last)| (first.0, last.0));
        let cells = ends.is_some_and(|(first, last)| editor.registry().picked(doc, first, last).is_some());
        if spans.len() > 1 && !cells && spans.last().is_some_and(|(_, _, to)| *to == 0) {
            spans.pop();
        }
        let sheet = self.view.pages().geometry();
        ed_html::write(&editor.registry().prose_picked(doc, &spans, sheet))
    }

    /// The transactions made here since the last call, each a run of bytes, for the server.
    pub fn take_outbox(&mut self) -> Vec<u8> {
        let mut out = Out::default();
        for txn in self.outbox.drain(..) {
            out.bytes(&txn.encode());
        }
        out.0
    }

    /// Everything made here that the server has not confirmed, oldest first, as `take_outbox` gives
    /// transactions: what to send again after the connection was cut. Nothing is left in the outbox.
    pub fn unconfirmed(&mut self) -> Vec<u8> {
        self.outbox.clear();
        let mut out = Out::default();
        for txn in self.view.editor().session().replica().unconfirmed() {
            out.bytes(&txn.encode());
        }
        out.0
    }

    /// The number of the last commit of the server this editor has.
    pub fn seq(&self) -> u64 {
        self.view.editor().session().replica().seq()
    }

    /// The document as the user sees it now.
    pub fn snapshot(&self) -> Vec<u8> {
        self.view.editor().view().snapshot()
    }
}

/// The calls a browser makes, over one product's plugins. `$plugins` gives the plugins, `$blank` an
/// empty document for them, and `$seated` what the holder of a seat of the product may do. The crate that calls this depends on `wasm-bindgen` itself.
#[macro_export]
macro_rules! export {
    ($plugins:path, $blank:path, $blank_by:path, $seated:path) => {
        use wasm_bindgen::prelude::*;

        #[wasm_bindgen]
        #[derive(Debug)]
        pub struct Engine($crate::Session);

        #[wasm_bindgen]
        impl Engine {
            /// `actor`, `first_counter` and `seq` as decimal numbers: they do not fit a JS number.
            /// `seat` is the seat the server's welcome named, or nothing where it named none.
            #[wasm_bindgen(constructor)]
            pub fn open(
                actor: u64,
                first_counter: u64,
                seq: u64,
                snapshot: &[u8],
                seat: &str,
            ) -> Result<Engine, JsError> {
                $crate::Session::open_as(&$plugins(), $seated(seat), actor, first_counter, seq, snapshot)
                    .map(Engine)
                    .map_err(|reason| JsError::new(&reason))
            }

            /// A version of a document opened to be read against an earlier one: what was taken
            /// out since stands in its text again, struck through. Not a document to write in.
            pub fn against(snapshot: &[u8], old: &[u8], seat: &str) -> Result<Engine, JsError> {
                $crate::Session::open_against(&$plugins(), $seated(seat), snapshot, old)
                    .map(Engine)
                    .map_err(|reason| JsError::new(&reason))
            }

            pub fn differences(&self) -> Vec<u8> {
                self.0.differences()
            }

            pub fn restore_preview(&self, snapshot: &[u8], name: &str, value: &str) -> Vec<u8> {
                self.0.restore_preview(snapshot, name, value)
            }

            pub fn visible_hash(&self) -> String {
                self.0.visible_hash()
            }

            pub fn show_looks(&mut self, on: bool) {
                self.0.show_looks(on);
            }

            /// A document as it would read with every open suggestion taken, or every one left.
            pub fn answered(snapshot: &[u8], taken: bool) -> Result<Vec<u8>, JsError> {
                $crate::Session::answered(&$plugins(), snapshot, taken)
                    .map_err(|reason| JsError::new(&reason))
            }

            /// The user holds another seat from now on: what the server said.
            pub fn reseat(&mut self, seat: &str) {
                self.0.seat_as($seated(seat));
            }

            pub fn steps(&self) -> u32 {
                self.0.steps()
            }

            pub fn join_since(&mut self, mark: u32) {
                self.0.join_since(mark);
            }

            /// Keep plugins quiet, their names with spaces between.
            pub fn keep_quiet(&mut self, plugins: &str) {
                self.0.keep_quiet(plugins);
            }

            /// The snapshot of an empty document.
            pub fn blank() -> Vec<u8> {
                $blank().map(|doc| doc.snapshot()).unwrap_or_default()
            }

            /// The snapshot of an empty document started by the writer said: what a page that
            /// keeps its documents itself starts each new one from.
            pub fn blank_by(founder: u64) -> Vec<u8> {
                $blank_by(founder).map(|doc| doc.snapshot()).unwrap_or_default()
            }

            pub fn add_font(&mut self, family: &str, bold: bool, italic: bool, bytes: Vec<u8>) -> bool {
                self.0.add_font(family, bold, italic, bytes)
            }

            /// A file of many weights, read at one of them.
            pub fn add_font_at(
                &mut self,
                family: &str,
                bold: bool,
                italic: bool,
                bytes: Vec<u8>,
                weight: u16,
            ) -> bool {
                self.0.add_font_at(family, bold, italic, bytes, weight)
            }

            /// The weights a font file holds where it holds many: the lightest, the one it starts
            /// from, the heaviest. Empty for a file of one weight.
            pub fn font_weights(bytes: &[u8]) -> Vec<u16> {
                $crate::font_weights(bytes)
            }

            pub fn fall_back_to(&mut self, family: &str) {
                self.0.fall_back_to(family);
            }

            pub fn dispatch(&mut self, request: &[u8]) -> Vec<u8> {
                self.0.dispatch(request)
            }

            pub fn page(&self, page: u32) -> Vec<u8> {
                self.0.page(page)
            }

            pub fn digests(&self, first: u32, count: u32) -> Vec<u8> {
                self.0.digests(first, count)
            }

            pub fn overlay(&self, page: u32) -> Vec<u8> {
                self.0.overlay(page)
            }

            pub fn block_positions(&self, ends_of: &str) -> Vec<u8> {
                self.0.block_positions(ends_of)
            }

            pub fn grids(&self, page: u32) -> Vec<u8> {
                self.0.grids(page)
            }

            pub fn outlines(&self, request: &[u8]) -> Vec<u8> {
                self.0.outlines(request)
            }

            pub fn font_look(&self, request: &[u8]) -> u32 {
                self.0.font_look(request)
            }

            pub fn ends(&mut self) -> Vec<u8> {
                self.0.ends()
            }

            pub fn selection(&self) -> Vec<u8> {
                self.0.selection()
            }

            pub fn picked_ends(&self) -> String {
                self.0.picked_ends()
            }

            pub fn rooms_after(&self) -> Vec<u8> {
                self.0.rooms_after()
            }

            pub fn folded_whole(&self) -> Vec<u8> {
                self.0.folded_whole()
            }

            pub fn folded(&self) -> Vec<u8> {
                self.0.folded()
            }

            pub fn show_caret(&mut self, shown: bool) {
                self.0.show_caret(shown);
            }

            pub fn show_other(&mut self, who: u64, selection: &[u8], color: u32) -> bool {
                self.0.show_other(who, selection, color)
            }

            pub fn others(&self, page: u32) -> Vec<u8> {
                self.0.others(page)
            }

            pub fn mark(&mut self, request: &[u8]) -> u32 {
                self.0.mark(request)
            }

            pub fn marked_at(&self, group: &str) -> Vec<u32> {
                self.0.marked_at(group)
            }

            pub fn preview_target(&self, page: u32, x: i32, y: i32) -> u32 {
                self.0.preview_target(page, x, y)
            }
            pub fn stand_in(&mut self, request: &[u8]) -> u32 {
                self.0.stand_in(request)
            }

            pub fn deselect(&mut self) {
                self.0.deselect();
            }

            pub fn find(&mut self, request: &[u8]) -> u32 {
                self.0.find(request)
            }

            pub fn aim(&mut self, page: u32, x: i32, y: i32) -> Vec<u8> {
                self.0.aim(page, x, y)
            }

            pub fn found_onward(&self) -> u32 {
                self.0.found_onward()
            }

            pub fn underline(&mut self, request: &[u8]) -> u32 {
                self.0.underline(request)
            }

            pub fn link_at(&mut self, page: u32, x: i32, y: i32) -> String {
                self.0.link_at(page, x, y)
            }

            pub fn sheet(&self) -> Vec<u8> {
                self.0.sheet()
            }

            pub fn page_sheets(&self) -> String {
                self.0.page_sheets()
            }

            pub fn picked_text(&self) -> String {
                self.0.picked_text()
            }

            pub fn picked_html(&self) -> String {
                self.0.picked_html()
            }

            pub fn html(&self) -> String {
                self.0.html()
            }

            pub fn text(&self) -> String {
                self.0.text()
            }

            pub fn before_caret(&self) -> String {
                self.0.before_caret()
            }

            pub fn can(&self, request: &[u8]) -> bool {
                self.0.can(request)
            }

            pub fn is_empty(&self) -> bool {
                self.0.is_empty()
            }

            pub fn at_empty(&self) -> bool {
                self.0.at_empty()
            }

            pub fn ask(&self, request: &[u8]) -> Vec<u8> {
                self.0.ask(request)
            }

            pub fn compare(&mut self, snapshot: &[u8]) -> Vec<u8> {
                self.0.compare(snapshot)
            }

            pub fn look(&self) -> Vec<u8> {
                self.0.look()
            }

            pub fn take_outbox(&mut self) -> Vec<u8> {
                self.0.take_outbox()
            }

            pub fn snapshot(&self) -> Vec<u8> {
                self.0.snapshot()
            }

            pub fn unconfirmed(&mut self) -> Vec<u8> {
                self.0.unconfirmed()
            }

            pub fn seq(&self) -> u64 {
                self.0.seq()
            }
        }

        /// The sequencer of a term the application granted this page (ADR 0082).
        #[wasm_bindgen]
        #[derive(Debug)]
        pub struct Host($crate::host::Sequencing);

        #[wasm_bindgen]
        impl Host {
            #[wasm_bindgen(constructor)]
            #[allow(clippy::too_many_arguments, reason = "each is what the application said")]
            pub fn resume(
                snapshot: &[u8],
                seq: u64,
                term: u64,
                repair_next: u64,
                acked: &str,
                writers: &str,
                seats: &str,
            ) -> Result<Host, JsError> {
                $crate::host::Sequencing::resume(
                    &$plugins(),
                    $seated,
                    snapshot,
                    seq,
                    term,
                    repair_next,
                    acked,
                    writers,
                    seats,
                )
                .map(Host)
                .map_err(|reason| JsError::new(&reason))
            }

            pub fn submit(&mut self, txn: &[u8]) -> Vec<u8> {
                self.0.submit(txn)
            }

            pub fn log_since(&self, seq: u64) -> Vec<u8> {
                self.0.log_since(seq)
            }

            pub fn unsaved(&self) -> Vec<u8> {
                self.0.unsaved()
            }

            pub fn saved(&mut self, seq: u64) {
                self.0.saved(seq);
            }

            pub fn seq(&self) -> u64 {
                self.0.seq()
            }

            pub fn term(&self) -> u64 {
                self.0.term()
            }

            pub fn repair_next(&self) -> u64 {
                self.0.repair_next()
            }

            pub fn state_hash(&self) -> String {
                self.0.state_hash()
            }

            pub fn acked(&self) -> String {
                self.0.acked()
            }

            pub fn snapshot(&self) -> Vec<u8> {
                self.0.snapshot()
            }

            pub fn carried(commit: &[u8], own: u32) -> Vec<u8> {
                $crate::host::Sequencing::carried(commit, own)
            }
        }
    };
}
