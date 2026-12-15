//! The paragraph: the plain block of text. Also how any block of text is set: its alignment, direction,
//! indents, spacing, line height and what keeps it on one page.

use std::sync::Arc;

use ed_api::inline::{Align, Base, BlockStyle, Leading, TextStyle};
use ed_api::layout::Au;
use ed_api::model::{AttrKey, AttrValue, Document, Node, NodeId, NodePos, TextProps};
use ed_api::{
    Applied, Args, AttrSpec, CommandError, Content, Name, NodeSpec, Plugin, RegisterError, Registrar, Scope,
    Told, Tx, ValueType,
};

pub const ID: &str = "paragraph";
pub const NODE: &str = "paragraph";
/// The group of everything that can stand where a paragraph can.
pub const BLOCK: &str = "block";
/// The group of every block that holds text and is set like a paragraph.
pub const TEXT_BLOCK: &str = "text-block";

pub const ALIGN: &str = "align";
pub const DIRECTION: &str = "dir";
pub const INDENT_START: &str = "indent-start";
pub const INDENT_END: &str = "indent-end";
pub const FIRST_LINE: &str = "first-line";
pub const HANGING: &str = "hanging";
pub const SPACE_BEFORE: &str = "space-before";
pub const SPACE_AFTER: &str = "space-after";
pub const LINE_PERCENT: &str = "line-percent";
pub const LINE_EXACT: &str = "line-exact";
/// The height of a line in thousandths of the size of its largest text, as a web page counts it.
pub const LINE_OF_SIZE: &str = "line-of-size";
/// No line of the block is less tall than this length, whichever of the three it says.
pub const LINE_LEAST: &str = "line-least";
/// The size of the block's text where the text says none of its own, in 1/64 point: what its
/// empty line is as large as, and what is typed into it.
pub const TEXT_SIZE: &str = "text-size";

/// A colour behind the whole block: red, green, blue and opacity, one byte each.
pub const BLOCK_FILL: &str = "block-fill";
/// Lines along the block's edges: the letters of those that have one — `t` above it, `b` below
/// it, `s` at the side its lines start at, `e` at the side they end at — and their colour.
pub const BLOCK_EDGES: &str = "block-edges";
pub const EDGE_COLOR: &str = "edge-color";
/// Say the colour behind the blocks picked: `value`, or nothing for none.
pub const SET_BLOCK_FILL: &str = "set-block-fill";
/// Say the lines along the edges of the blocks picked: `value` as `BLOCK_EDGES` is written, or
/// nothing for none; `color` their colour, black where it is not said.
pub const SET_BLOCK_EDGES: &str = "set-block-edges";

/// The edges a word names, if it names edges and nothing else, each once.
pub fn edges_of(said: &str) -> Option<u8> {
    use ed_api::inline::{EDGE_BOTTOM, EDGE_END, EDGE_START, EDGE_TOP};
    let mut which = 0_u8;
    for letter in said.chars() {
        let edge = match letter {
            't' => EDGE_TOP,
            'b' => EDGE_BOTTOM,
            's' => EDGE_START,
            'e' => EDGE_END,
            _ => return None,
        };
        if which & edge != 0 {
            return None;
        }
        which |= edge;
    }
    (which != 0).then_some(which)
}

fn is_color(value: &AttrValue) -> bool {
    matches!(value, AttrValue::Int(color) if u32::try_from(*color).is_ok())
}

fn set_block_fill(tx: &mut Tx<'_>, args: &Args) -> Result<Applied, CommandError> {
    let value = match args.get("value") {
        None | Some(AttrValue::Null) => None,
        Some(value) if is_color(value) => Some(value.clone()),
        Some(_) => return Err(CommandError::BadArg(Arc::from("value"))),
    };
    let blocks = tx.blocks();
    for node in &blocks {
        tx.set_attr(*node, key(BLOCK_FILL), value.clone())?;
    }
    Ok(if blocks.is_empty() { Applied::NotApplicable } else { Applied::Yes })
}

fn set_block_edges(tx: &mut Tx<'_>, args: &Args) -> Result<Applied, CommandError> {
    let value = match args.get("value") {
        None | Some(AttrValue::Null) => None,
        Some(AttrValue::Str(said)) if edges_of(said).is_some() => Some(AttrValue::Str(Arc::clone(said))),
        Some(_) => return Err(CommandError::BadArg(Arc::from("value"))),
    };
    let color = match args.get("color") {
        None | Some(AttrValue::Null) => None,
        Some(color) if is_color(color) => Some(color.clone()),
        Some(_) => return Err(CommandError::BadArg(Arc::from("color"))),
    };
    let blocks = tx.blocks();
    for node in &blocks {
        tx.set_attr(*node, key(BLOCK_EDGES), value.clone())?;
        tx.set_attr(*node, key(EDGE_COLOR), color.clone().filter(|_| value.is_some()))?;
    }
    Ok(if blocks.is_empty() { Applied::NotApplicable } else { Applied::Yes })
}

/// The stops the block's tabs go to: up to eight, each `at:kind` or `at:kind:d` with `;` between —
/// `at` how far from the edge the block's lines start at, in 1/64 point; `kind` what the text
/// after the tab does there: `s` starts, `c` stands with its middle, `e` ends; `d`, dots lead up
/// to it. A tab past the last stop goes to the next of one every 36 points, as where none is said.
pub const TABS: &str = "tabs";
/// Say the stops of the blocks picked: `value` as `TABS` is written, or nothing to take them away.
pub const SET_TABS: &str = "set-tabs";

/// The stops a word says, if it says stops and nothing else.
pub fn tabs_of(said: &str) -> Option<ed_api::inline::Tabs> {
    use ed_api::inline::{Stop, TabKind};
    let mut stops = Vec::new();
    for part in said.split(';') {
        let mut fields = part.split(':');
        let at: i64 = fields.next()?.parse().ok()?;
        let kind = match fields.next()? {
            "s" => TabKind::Start,
            "c" => TabKind::Center,
            "e" => TabKind::End,
            _ => return None,
        };
        let dots = match fields.next() {
            None => false,
            Some("d") => true,
            Some(_) => return None,
        };
        if fields.next().is_some() || !(1..=LONGEST).contains(&at) {
            return None;
        }
        stops.push(Stop { at: Au(i32::try_from(at).ok()?), kind, dots });
    }
    ed_api::inline::Tabs::new(&stops)
}

fn set_tabs(tx: &mut Tx<'_>, args: &Args) -> Result<Applied, CommandError> {
    let value = match args.get("value") {
        None | Some(AttrValue::Null) => None,
        Some(AttrValue::Str(said)) if tabs_of(said).is_some() => Some(AttrValue::Str(Arc::clone(said))),
        Some(_) => return Err(CommandError::BadArg(Arc::from("value"))),
    };
    let blocks = tx.blocks();
    for node in &blocks {
        tx.set_attr(*node, key(TABS), value.clone())?;
    }
    Ok(if blocks.is_empty() { Applied::NotApplicable } else { Applied::Yes })
}

/// The size a block says for its text, within what a size may be.
pub fn text_size(node: &Node) -> Option<Au> {
    match node.attr(key(TEXT_SIZE)) {
        Some(AttrValue::Int(size)) => i32::try_from((*size).clamp(64, 400 * 64)).ok().map(Au),
        _ => None,
    }
}
pub const KEEP_NEXT: &str = "keep-next";
/// The block's letters are set without the font's kerning, as Word sets text its file does not ask to kern.
pub const NO_KERN: &str = "no-kern";
pub const KEEP_LINES: &str = "keep-lines";
pub const PAGE_BREAK: &str = "page-break-before";

/// The name the application knows a block by, for what it keeps about the block outside the document:
/// notes, tasks, a search index. It stays with the first half when a block is split.
pub const REF: &str = "ref";

/// Give the caret's block the name `value`, or with nothing take its name away. A name another block
/// has is refused.
pub const SET_REF: &str = "set-ref";
/// Make the text of the block named `ref` be `text`, writing anew only what differs.
pub const WRITE_BLOCK: &str = "write-block";
/// Put a paragraph after the block named `after` — or, where none is named, last in the document:
/// with `text`, and known by the name `ref`, if said.
pub const ADD_BLOCK: &str = "add-block";
pub const PICK_BLOCK: &str = "pick-block";
/// Take the block named `ref` out of the document.
pub const REMOVE_BLOCK: &str = "remove-block";
/// The character that stands in the text for an object: a field, a picture.
const OBJECT: char = '\u{FFFC}';
/// Move the caret's block — or every block picked, together — one place up among its neighbours,
/// or one place down: past the block before them, or the one after. A block in a table's cell moves
/// within the cell.
pub const MOVE_BLOCK_UP: &str = "move-block-up";
pub const MOVE_BLOCK_DOWN: &str = "move-block-down";
/// Move the caret's block — or the blocks picked, together — to where another block stands: `to` is
/// that block's number among the blocks of text in reading order, counted from none, as `blocks`
/// tells them; with `after` true they go after it, otherwise before it. Only among the blocks that
/// stand beside them under the same holder: a block is not carried into a table's cell or out of one.
pub const MOVE_BLOCK: &str = "move-block";
pub const SET_ALIGN: &str = "set-align";
pub const SET_DIRECTION: &str = "set-direction";
pub const SET_INDENT: &str = "set-indent";
pub const SET_SPACING: &str = "set-spacing";
/// Say how tall the lines of the blocks picked are, one of three ways: `percent` of what their
/// font asks for, `exact` (a length), or `of-size` — thousandths of the size of their text, as a
/// web page counts it; saying one takes the others away, saying none takes all three. `least`, a
/// length no line is less tall than, stands beside any of them; nothing for it takes it away.
pub const SET_LINE_HEIGHT: &str = "set-line-height";
/// Say the size of the text of the blocks picked where the text says none of its own: `value` in
/// 1/64 point, or nothing to take it away.
pub const SET_TEXT_SIZE: &str = "set-text-size";
pub const SET_KEEP: &str = "set-keep";

/// No length in a paragraph's setting is read as more than this.
const LONGEST: i64 = 4000 * 64;
/// The command sets no exact line height below a point; layout would not go below it either.
const SHORTEST_LINE: Au = Au::points(1);
/// A line is never less than a quarter or more than ten times its font's height.
const PERCENT: (i64, i64) = (25, 1000);
/// Nor less than a quarter or more than ten times the size of its text, in thousandths.
const OF_SIZE: (i64, i64) = (250, 10_000);

const LENGTHS: [&str; 6] = [INDENT_START, INDENT_END, FIRST_LINE, HANGING, SPACE_BEFORE, SPACE_AFTER];
const FLAGS: [&str; 3] = [KEEP_NEXT, KEEP_LINES, PAGE_BREAK];

/// The block of text the application knows by a name, if there is one: the first in reading order.
/// A block nobody named is known by its own `id`, as `BLOCKS` tells it.
pub fn find(doc: &Document, name: &str) -> Option<NodeId> {
    let blocks = ed_api::text_blocks(doc);
    by_name(&blocks, name).map(|node| node.id())
}

fn by_name<'a>(blocks: &'a [Arc<Node>], name: &str) -> Option<&'a Arc<Node>> {
    let attr = key(REF);
    blocks
        .iter()
        .find(|node| matches!(node.attr(attr), Some(AttrValue::Str(said)) if &**said == name))
        .or_else(|| {
            let id = name.parse::<NodeId>().ok()?;
            blocks.iter().find(|node| node.id() == id)
        })
}

/// A question: every block of text in reading order, each with its `text`, its own `id` — which
/// stays its while the document lives, and names it wherever a `ref` is asked for — and, if it has
/// one, the name the application knows it by (`ref`). Asked with `ref`: only the block of that name
/// — and with an `offset` besides, in UTF-16 units, the record is about that place in it. Each
/// record is about the start of its block, so whoever lays the document out adds where it stands.
pub const BLOCKS: &str = "blocks";

/// The text a block holds.
fn text_of(block: &Node) -> String {
    match block.body() {
        ed_api::model::Body::Inline(runs) => {
            runs.iter().filter(|run| run.is_live()).map(ed_api::model::TextRun::text).collect()
        }
        _ => String::new(),
    }
}

/// The answer to `BLOCKS`.
fn told(doc: &Document, args: &Args) -> Vec<Told> {
    let blocks = ed_api::text_blocks(doc);
    let (shown, single) = match args.get("ref") {
        Some(AttrValue::Str(name)) => {
            let Some(node) = by_name(&blocks, name) else { return Vec::new() };
            (std::slice::from_ref(node), true)
        }
        _ => (blocks.as_slice(), false),
    };
    let mut found = Vec::with_capacity(shown.len());
    let reference = key(REF);
    for block in shown {
        let node = block.id();
        let name = match block.attr(reference).cloned() {
            Some(AttrValue::Str(name)) => Some(name),
            _ => None,
        };
        let mut said = Args::new()
            .with("text", AttrValue::Str(Arc::from(text_of(block))))
            .with("id", AttrValue::Str(Arc::from(node.to_string())));
        if let Some(name) = name {
            said = said.with("ref", AttrValue::Str(name));
        }
        // Asked about a place in the one block: where that place stands, not the block's start.
        let place = match (single, args.get("offset")) {
            (true, Some(AttrValue::Int(offset))) => {
                u64::try_from(*offset).unwrap_or(0).min(doc.text_len(node).unwrap_or(0))
            }
            _ => 0,
        };
        found.push(Told { object: false, said, at: Some((node, place)), of: None });
    }
    found
}

/// The picked blocks and the neighbours a move is about: the first and the last picked, their holder,
/// and the block shown before them and the one after, where there is one. `None` unless what is
/// picked stands side by side under one holder. What is not shown — the blocks at the head of pages
/// — is no neighbour.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Beside {
    pub first: NodeId,
    pub last: NodeId,
    pub holder: NodeId,
    pub before: Option<NodeId>,
    pub after: Option<NodeId>,
}

pub fn beside(tx: &Tx<'_>) -> Option<Beside> {
    let picked = tx.blocks();
    let (first, last) = (picked.first().copied()?, picked.last().copied()?);
    let doc = tx.doc();
    let holder = doc.node(doc.parent_of(first)?)?;
    let ed_api::model::Body::Blocks(children) = holder.body() else {
        return None;
    };
    let shown: Vec<NodeId> = children
        .iter()
        .map(ed_api::model::Child::node)
        .filter(|node| node.is_live() && !ed_api::is_hidden(node))
        .map(|node| node.id())
        .collect();
    let place = |node: NodeId| shown.iter().position(|found| *found == node);
    let (from, to) = (place(first)?, place(last)?);
    // Every picked block is one of the neighbours between the first and the last.
    let run = shown.get(from..=to)?;
    if !picked.iter().all(|block| run.contains(block)) {
        return None;
    }
    let at = |index: Option<usize>| index.and_then(|index| shown.get(index)).copied();
    Some(Beside {
        first,
        last,
        holder: holder.id(),
        before: at(from.checked_sub(1)),
        after: at(to.checked_add(1)),
    })
}

/// Move the picked blocks one place among the blocks beside them: it is the neighbour that goes
/// round them, so the caret and what is picked stay where they are in their text.
fn move_blocks(tx: &mut Tx<'_>, down: bool) -> Result<Applied, CommandError> {
    let Some(at) = beside(tx) else {
        return Ok(Applied::NotApplicable);
    };
    let moved = if down {
        // The block after them goes before them.
        at.after.map(|next| {
            let pos = at.before.map_or(NodePos::FirstIn(at.holder), NodePos::After);
            (next, pos)
        })
    } else {
        // The block before them goes after them.
        at.before.map(|before| (before, NodePos::After(at.last)))
    };
    let Some((node, pos)) = moved else {
        return Ok(Applied::NotApplicable);
    };
    tx.push(ed_api::model::Op::Move { node, pos })?;
    Ok(Applied::Yes)
}

/// Move the picked blocks to where another block stands.
fn move_to(tx: &mut Tx<'_>, args: &Args) -> Result<Applied, CommandError> {
    let bad = |name: &str| CommandError::BadArg(Arc::from(name));
    let to = usize::try_from(args.int("to")?).map_err(|_| bad("to"))?;
    let after = match args.get("after") {
        None | Some(AttrValue::Null | AttrValue::Bool(false)) => false,
        Some(AttrValue::Bool(true)) => true,
        Some(_) => return Err(bad("after")),
    };
    let Some(at) = beside(tx) else {
        return Ok(Applied::NotApplicable);
    };
    let doc = tx.doc();
    let Some(aimed) = ed_api::text_nodes(doc).get(to).copied() else {
        return Err(bad("to"));
    };
    // The neighbour the block aimed at is, or is inside: a table counts as the block it is.
    let mut target = Some(aimed);
    while let Some(node) = target.filter(|node| doc.parent_of(*node) != Some(at.holder)) {
        target = doc.parent_of(node);
    }
    let (Some(target), Some(holder)) = (target, doc.node(at.holder)) else {
        return Ok(Applied::NotApplicable);
    };
    let ed_api::model::Body::Blocks(children) = holder.body() else {
        return Ok(Applied::NotApplicable);
    };
    let shown: Vec<NodeId> = children
        .iter()
        .map(ed_api::model::Child::node)
        .filter(|node| node.is_live() && !ed_api::is_hidden(node))
        .map(|node| node.id())
        .collect();
    let place = |node: NodeId| shown.iter().position(|found| *found == node);
    let (Some(from), Some(until), Some(aim)) = (place(at.first), place(at.last), place(target)) else {
        return Ok(Applied::NotApplicable);
    };
    // Dropped on themselves, or where they already stand, they stay.
    let stays = (from..=until).contains(&aim)
        || (after && aim.checked_add(1) == Some(from))
        || (!after && until.checked_add(1) == Some(aim));
    if stays {
        return Ok(Applied::NotApplicable);
    }
    let moved: Vec<NodeId> = shown.get(from..=until).map(<[NodeId]>::to_vec).unwrap_or_default();
    // Where the first of them goes: after the target, or after what stands before it.
    let mut last =
        if after { Some(target) } else { aim.checked_sub(1).and_then(|before| shown.get(before)).copied() };
    for block in moved {
        let pos = last.map_or(NodePos::FirstIn(at.holder), NodePos::After);
        tx.push(ed_api::model::Op::Move { node: block, pos })?;
        last = Some(block);
    }
    Ok(Applied::Yes)
}

/// Whether a block may be known by this name.
pub fn nameable(name: &str) -> bool {
    !name.is_empty() && name.len() <= 128 && !name.chars().any(char::is_control)
}

/// The block a command names in one of its arguments.
fn named(tx: &Tx<'_>, args: &Args, arg: &str) -> Result<NodeId, CommandError> {
    find(tx.doc(), args.str(arg)?).ok_or_else(|| CommandError::BadArg(Arc::from(arg)))
}

/// Text a command may write: no signs that steer but tabs and line breaks, and no character that
/// stands for an object — a field, a picture — which only their own commands make.
fn writable(text: &str) -> bool {
    text.chars().all(|c| (!c.is_control() || c == '\t' || c == '\n') && c != OBJECT)
}

fn units(text: &str) -> u64 {
    u64::try_from(text.encode_utf16().count()).unwrap_or(u64::MAX)
}

/// Make the text of the block named `ref` be `text`, changing no more than differs: what the two
/// have in common at the start and at the end stays as it is — its look, its fields and pictures, the
/// carets of those writing there — and only the middle is written anew, in the look of what it
/// replaces. The new text may hold an object only where the old one keeps it.
fn write_block(tx: &mut Tx<'_>, args: &Args) -> Result<Applied, CommandError> {
    let bad = || CommandError::BadArg(Arc::from("text"));
    let node = named(tx, args, "ref")?;
    let new = args.str("text")?;
    let old = tx.doc().text(node).ok_or_else(bad)?;
    let same_start: usize =
        old.chars().zip(new.chars()).take_while(|(a, b)| a == b).map(|(a, _)| a.len_utf8()).sum();
    let (old_rest, new_rest) = (old.get(same_start..).unwrap_or(""), new.get(same_start..).unwrap_or(""));
    let same_end: usize = old_rest
        .chars()
        .rev()
        .zip(new_rest.chars().rev())
        .take_while(|(a, b)| a == b)
        .map(|(a, _)| a.len_utf8())
        .sum();
    let middle = |rest: &str| rest.get(..rest.len().saturating_sub(same_end)).map(str::to_owned);
    let (Some(gone), Some(written)) = (middle(old_rest), middle(new_rest)) else {
        return Err(bad());
    };
    if !writable(&written) {
        return Err(bad());
    }
    let from = units(old.get(..same_start).unwrap_or(""));
    let to = from.saturating_add(units(&gone));
    // The look of the first letter that goes; where none goes, of the letter before.
    let first = gone.chars().next().map_or(0, char::len_utf16);
    let look = tx.doc().inherited_at(node, from.saturating_add(u64::try_from(first).unwrap_or(0)));
    tx.delete_text(node, from, to)?;
    if !written.is_empty() {
        let props = match look {
            Some(look) => TextProps::Set(look),
            None => TextProps::Inherit,
        };
        tx.insert_text(node, from, &written, props)?;
    }
    Ok(Applied::Yes)
}

/// Put a new paragraph after the block named `after`, holding `text` if any is said, and known by the
/// name `ref` if one is said — a name no block has.
fn add_block(tx: &mut Tx<'_>, args: &Args) -> Result<Applied, CommandError> {
    let bad = |name: &str| CommandError::BadArg(Arc::from(name));
    // Where no block is named, the new one comes last in the document: what the application's own
    // side writes with, which has no caret and, in a new document, no named block.
    let after = match args.get("after") {
        None | Some(AttrValue::Null) => {
            let ed_api::model::Body::Blocks(children) = tx.doc().root().body() else {
                return Ok(Applied::NotApplicable);
            };
            let shown = children.iter().map(ed_api::model::Child::node);
            let last = shown.filter(|node| node.is_live()).last();
            match last {
                Some(last) => last.id(),
                None => return Ok(Applied::NotApplicable),
            }
        }
        Some(_) => named(tx, args, "after")?,
    };
    let text = match args.get("text") {
        None | Some(AttrValue::Null) => "",
        Some(AttrValue::Str(text)) if writable(text) => text,
        Some(_) => return Err(bad("text")),
    };
    let name = match args.get("ref") {
        None | Some(AttrValue::Null) => None,
        Some(AttrValue::Str(name)) if nameable(name) && find(tx.doc(), name).is_none() => Some(name),
        Some(_) => return Err(bad("ref")),
    };
    let block = tx.insert_node(ed_api::kind_id(&Name::new(NODE)), NodePos::After(after))?;
    if !text.is_empty() {
        tx.insert_text(block, 0, text, TextProps::Inherit)?;
    }
    if let Some(name) = name {
        tx.set_attr(block, key(REF), Some(AttrValue::Str(Arc::clone(name))))?;
    }
    Ok(Applied::Yes)
}

/// Take the block named `ref` out of the document.
fn remove_block(tx: &mut Tx<'_>, args: &Args) -> Result<Applied, CommandError> {
    let node = named(tx, args, "ref")?;
    tx.delete_node(node)?;
    Ok(Applied::Yes)
}

/// Pick text of the block named `ref` — from `from` to `to`, in UTF-16 units; all of it with neither
/// said, a caret at `from` with no `to` — so that the commands about what is picked are about it.
/// With `through`, the name of a block after it, what is picked goes on to that block's end.
fn pick_block(tx: &mut Tx<'_>, args: &Args) -> Result<Applied, CommandError> {
    let node = named(tx, args, "ref")?;
    let end = tx.doc().text_len(node).unwrap_or(0);
    let offset = |name: &str| match args.get(name) {
        None | Some(AttrValue::Null) => Ok(None),
        Some(AttrValue::Int(at)) => Ok(Some(u64::try_from(*at).unwrap_or(0).min(end))),
        Some(_) => Err(CommandError::BadArg(Arc::from(name))),
    };
    let (from, to) = (offset("from")?, offset("to")?);
    let (from, to) = match (from, to) {
        (None, None) => (0, end),
        (from, to) => (from.unwrap_or(0), to.or(from).unwrap_or(0)),
    };
    let at = |offset| {
        let found = tx.doc().anchor_at(node, offset, ed_api::model::Side::After);
        found.ok_or_else(|| CommandError::BadArg(Arc::from("from")))
    };
    let (anchor, head) = (at(from.min(to))?, at(from.max(to))?);
    // With `through`, a later block's name: from the place said in the first — its start, with
    // none said — to that block's end, whatever blocks lie between.
    let head = match args.get("through") {
        None | Some(AttrValue::Null) => head,
        Some(_) => {
            let last = named(tx, args, "through")?;
            let end = tx.doc().text_len(last).unwrap_or(0);
            let found = tx.doc().anchor_at(last, end, ed_api::model::Side::After);
            found.ok_or_else(|| CommandError::BadArg(Arc::from("through")))?
        }
    };
    let anchor =
        if args.get("through").is_some_and(|said| *said != AttrValue::Null) { at(from)? } else { anchor };
    tx.select(Some(ed_api::Selection { anchor, head }));
    Ok(Applied::Yes)
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Paragraph;

pub fn plugin() -> Arc<dyn Plugin> {
    Arc::new(Paragraph)
}

fn key(name: &str) -> AttrKey {
    ed_api::attr_key(&Name::new(name))
}

/// A length in 1/64 point, read from an attribute. Whatever is stored, the answer is a sane length.
fn length(node: &Node, name: &str) -> Option<Au> {
    match node.attr(key(name)) {
        Some(AttrValue::Int(value)) => Some(Au(i32::try_from((*value).clamp(0, LONGEST)).unwrap_or(0))),
        _ => None,
    }
}

fn flag(node: &Node, name: &str) -> bool {
    matches!(node.attr(key(name)), Some(AttrValue::Bool(true)))
}

fn word<'a>(node: &'a Node, name: &str) -> Option<&'a str> {
    match node.attr(key(name)) {
        Some(AttrValue::Str(text)) => Some(text),
        _ => None,
    }
}

/// What a node's attributes say about how its text is set.
fn set(node: &Node, style: &mut BlockStyle) {
    match word(node, ALIGN) {
        Some("start") => style.align = Align::Start,
        Some("center") => style.align = Align::Center,
        Some("end") => style.align = Align::End,
        Some("justify") => style.align = Align::Justify,
        _ => {}
    }
    match word(node, DIRECTION) {
        Some("ltr") => style.base = Base::Ltr,
        Some("rtl") => style.base = Base::Rtl,
        _ => {}
    }
    let lengths = [
        (INDENT_START, &mut style.indent_start),
        (INDENT_END, &mut style.indent_end),
        (FIRST_LINE, &mut style.first_line),
        (HANGING, &mut style.hanging),
        (SPACE_BEFORE, &mut style.rules.space_before),
        (SPACE_AFTER, &mut style.rules.space_after),
    ];
    for (name, field) in lengths {
        if let Some(found) = length(node, name) {
            *field = found;
        }
    }
    if let Some(AttrValue::Int(percent)) = node.attr(key(LINE_PERCENT)) {
        let percent = (*percent).clamp(PERCENT.0, PERCENT.1);
        style.leading = Leading::Percent(u32::try_from(percent).unwrap_or(100));
    }
    if let Some(exact) = length(node, LINE_EXACT) {
        style.leading = Leading::Exact(exact);
    }
    if let Some(AttrValue::Str(said)) = node.attr(key(TABS))
        && let Some(tabs) = tabs_of(said)
    {
        style.tabs = tabs;
    }
    if let Some(AttrValue::Int(color)) = node.attr(key(BLOCK_FILL))
        && let Ok(color) = u32::try_from(*color)
    {
        style.fill = Some(ed_api::display::Color(color));
    }
    if let Some(AttrValue::Str(said)) = node.attr(key(BLOCK_EDGES))
        && let Some(which) = edges_of(said)
    {
        let color = match node.attr(key(EDGE_COLOR)) {
            Some(AttrValue::Int(color)) => u32::try_from(*color).unwrap_or(0xFF),
            _ => 0xFF,
        };
        style.edges = Some((ed_api::display::Color(color), which));
    }
    if let Some(least) = length(node, LINE_LEAST) {
        style.least = least;
    }
    if let Some(AttrValue::Int(share)) = node.attr(key(LINE_OF_SIZE)) {
        let share = (*share).clamp(OF_SIZE.0, OF_SIZE.1);
        style.leading = Leading::OfSize(u32::try_from(share).unwrap_or(1000));
    }
    style.rules.keep.with_next |= flag(node, KEEP_NEXT);
    style.rules.keep.together |= flag(node, KEEP_LINES);
    style.rules.keep.break_before |= flag(node, PAGE_BREAK);
}

/// Set an attribute to a word from a list, or clear it when no word is given, on every block picked.
fn set_word(tx: &mut Tx<'_>, args: &Args, name: &str, allowed: &[&str]) -> Result<Applied, CommandError> {
    let value = match args.get("value") {
        None | Some(AttrValue::Null) => None,
        Some(AttrValue::Str(text)) if allowed.contains(&&**text) => Some(AttrValue::Str(Arc::clone(text))),
        Some(_) => return Err(CommandError::BadArg(Arc::from("value"))),
    };
    let blocks = tx.blocks();
    for node in &blocks {
        tx.set_attr(*node, key(name), value.clone())?;
    }
    Ok(if blocks.is_empty() { Applied::NotApplicable } else { Applied::Yes })
}

/// Set each named attribute an argument is given for, on every block picked; an argument of nothing
/// clears it.
fn set_each(
    tx: &mut Tx<'_>,
    args: &Args,
    names: &[&str],
    admit: fn(&AttrValue) -> bool,
) -> Result<Applied, CommandError> {
    let mut changes = Vec::new();
    for name in names {
        let value = match args.get(name) {
            None => continue,
            Some(AttrValue::Null) => None,
            Some(value) if admit(value) => Some(value.clone()),
            Some(_) => return Err(CommandError::BadArg(Arc::from(*name))),
        };
        changes.push((key(name), value));
    }
    let blocks = tx.blocks();
    for node in &blocks {
        for (key, value) in &changes {
            tx.set_attr(*node, *key, value.clone())?;
        }
    }
    Ok(if blocks.is_empty() { Applied::NotApplicable } else { Applied::Yes })
}

/// What a block of text may say of how it is set, beside where its lines stand and start: the
/// names its settings are stored under, for whoever brings blocks with their settings from
/// elsewhere.
pub const SETTINGS: [&str; 19] = [
    INDENT_START,
    INDENT_END,
    FIRST_LINE,
    HANGING,
    SPACE_BEFORE,
    SPACE_AFTER,
    LINE_PERCENT,
    LINE_EXACT,
    LINE_OF_SIZE,
    LINE_LEAST,
    TEXT_SIZE,
    TABS,
    BLOCK_FILL,
    BLOCK_EDGES,
    EDGE_COLOR,
    KEEP_NEXT,
    KEEP_LINES,
    PAGE_BREAK,
    NO_KERN,
];

/// Whether a setting of `SETTINGS` may have this value, as the commands that say it would take it.
pub fn admits(name: &str, value: &AttrValue) -> bool {
    let within =
        |least: i64, most: i64| matches!(value, AttrValue::Int(said) if (least..=most).contains(said));
    match name {
        INDENT_START | INDENT_END | FIRST_LINE | HANGING | SPACE_BEFORE | SPACE_AFTER | LINE_LEAST => {
            is_length(value)
        }
        LINE_PERCENT => within(PERCENT.0, PERCENT.1),
        LINE_EXACT => within(i64::from(SHORTEST_LINE.0), LONGEST),
        LINE_OF_SIZE => within(OF_SIZE.0, OF_SIZE.1),
        TEXT_SIZE => within(64, 400 * 64),
        TABS => matches!(value, AttrValue::Str(said) if tabs_of(said).is_some()),
        BLOCK_FILL | EDGE_COLOR => is_color(value),
        BLOCK_EDGES => matches!(value, AttrValue::Str(said) if edges_of(said).is_some()),
        KEEP_NEXT | KEEP_LINES | PAGE_BREAK | NO_KERN => matches!(value, AttrValue::Bool(true)),
        _ => false,
    }
}

fn is_length(value: &AttrValue) -> bool {
    matches!(value, AttrValue::Int(length) if (0..=LONGEST).contains(length))
}

fn is_flag(value: &AttrValue) -> bool {
    matches!(value, AttrValue::Bool(_))
}

/// A line height is one of three things; setting one clears the others.
fn set_line_height(tx: &mut Tx<'_>, args: &Args) -> Result<Applied, CommandError> {
    let lengths = (i64::from(SHORTEST_LINE.0), LONGEST);
    let kinds = [
        ("percent", LINE_PERCENT, PERCENT),
        ("exact", LINE_EXACT, lengths),
        ("of-size", LINE_OF_SIZE, OF_SIZE),
    ];
    let least = match args.get("least") {
        None => None,
        Some(AttrValue::Null) => Some(None),
        Some(AttrValue::Int(least)) if (0..=LONGEST).contains(least) => Some(Some(AttrValue::Int(*least))),
        Some(_) => return Err(CommandError::BadArg(Arc::from("least"))),
    };
    let said: Vec<_> = kinds.iter().filter(|(arg, ..)| args.get(arg).is_some()).collect();
    let set = match said.as_slice() {
        [] => None,
        [(arg, attr, (least, most))] => match args.get(arg) {
            Some(AttrValue::Int(value)) if (*least..=*most).contains(value) => {
                Some((*attr, AttrValue::Int(*value)))
            }
            _ => return Err(CommandError::BadArg(Arc::from(*arg))),
        },
        [(arg, ..), ..] => return Err(CommandError::BadArg(Arc::from(*arg))),
    };
    let blocks = tx.blocks();
    for node in &blocks {
        // Only the least height said: how the lines are counted stays.
        if least.is_none() || !said.is_empty() {
            for (_, attr, _) in kinds {
                let value = set.as_ref().filter(|(name, _)| *name == attr).map(|(_, value)| value.clone());
                tx.set_attr(*node, key(attr), value)?;
            }
        }
        if let Some(least) = &least {
            tx.set_attr(*node, key(LINE_LEAST), least.clone())?;
        }
    }
    Ok(if blocks.is_empty() { Applied::NotApplicable } else { Applied::Yes })
}

/// The size of the blocks' text where the text says none.
fn set_text_size(tx: &mut Tx<'_>, args: &Args) -> Result<Applied, CommandError> {
    let size = match args.get("value") {
        None | Some(AttrValue::Null) => None,
        Some(AttrValue::Int(size)) if (64..=400 * 64).contains(size) => Some(AttrValue::Int(*size)),
        Some(_) => return Err(CommandError::BadArg(Arc::from("value"))),
    };
    let blocks = tx.blocks();
    for node in &blocks {
        tx.set_attr(*node, key(TEXT_SIZE), size.clone())?;
    }
    Ok(if blocks.is_empty() { Applied::NotApplicable } else { Applied::Yes })
}

impl Plugin for Paragraph {
    fn id(&self) -> Name {
        Name::new(ID)
    }

    fn register(&self, r: &mut Registrar<'_>) -> Result<(), RegisterError> {
        let node = Name::new(NODE);
        let groups = vec![Name::new(BLOCK), Name::new(TEXT_BLOCK)];
        r.node(NodeSpec { name: node.clone(), content: Content::Text, groups })?;
        r.text_layout(&node, TextStyle::default(), BlockStyle::default())?;
        // A block of text of any kind may say the size of its text.
        r.node_text_style(|node, style| {
            if let Some(size) = text_size(node) {
                style.size = size;
            }
            style.kern &= !flag(node, NO_KERN);
        });
        let on = || Scope::Only(vec![Name::new(TEXT_BLOCK)]);
        for name in [ALIGN, DIRECTION] {
            r.attr(AttrSpec { name: Name::new(name), value: ValueType::Str, on: on() })?;
        }
        for name in LENGTHS.into_iter().chain([LINE_PERCENT, LINE_EXACT, LINE_OF_SIZE, LINE_LEAST, TEXT_SIZE])
        {
            r.attr(AttrSpec { name: Name::new(name), value: ValueType::Int, on: on() })?;
        }
        for name in FLAGS.into_iter().chain([NO_KERN]) {
            r.attr(AttrSpec { name: Name::new(name), value: ValueType::Bool, on: on() })?;
        }
        // A page break before a block is before its first half.
        r.stays_at_split(&Name::new(PAGE_BREAK));
        r.attr(AttrSpec { name: Name::new(REF), value: ValueType::Str, on: on() })?;
        r.stays_at_split(&Name::new(REF));
        // The settings HTML has no word for go along where a block is written out; tabs' `;` as `,`.
        r.sets(|node| {
            let said: Vec<String> = SETTINGS
                .into_iter()
                .filter(|name| ![BLOCK_FILL, BLOCK_EDGES, EDGE_COLOR].contains(name))
                .filter_map(|name| match node.attr(key(name)) {
                    Some(AttrValue::Int(value)) => Some(format!("{name}={value}")),
                    Some(AttrValue::Bool(true)) => Some(format!("{name}=1")),
                    Some(AttrValue::Str(value)) if name == TABS => {
                        Some(format!("{name}={}", value.replace(';', ",")))
                    }
                    _ => None,
                })
                .collect();
            (!said.is_empty()).then(|| said.join(";"))
        });
        // Two versions read in by themselves name their blocks and space them by what stands
        // around each: neither says the block itself was changed.
        for name in [REF, SPACE_BEFORE, SPACE_AFTER] {
            r.no_difference(&Name::new(name));
        }
        r.command(&Name::new(SET_REF), |tx, args| {
            let value = match args.get("value") {
                None | Some(AttrValue::Null) => None,
                Some(AttrValue::Str(name)) if nameable(name) => Some(AttrValue::Str(Arc::clone(name))),
                Some(_) => return Err(CommandError::BadArg(Arc::from("value"))),
            };
            let Some((block, _)) = tx.head() else {
                return Ok(Applied::NotApplicable);
            };
            let known = tx.doc().node(block).and_then(|node| node.attr(key(REF)).cloned());
            if known == value {
                return Ok(Applied::NotApplicable);
            }
            if let Some(AttrValue::Str(name)) = &value
                && find(tx.doc(), name).is_some()
            {
                return Err(CommandError::BadArg(Arc::from("value")));
            }
            tx.set_attr(block, key(REF), value)?;
            Ok(Applied::Yes)
        })?;
        r.answer(&Name::new(BLOCKS), told)?;
        r.command(&Name::new(WRITE_BLOCK), write_block)?;
        r.command(&Name::new(ADD_BLOCK), add_block)?;
        r.command(&Name::new(PICK_BLOCK), pick_block)?;
        r.command(&Name::new(REMOVE_BLOCK), remove_block)?;
        r.block_style(set);
        r.command(&Name::new(MOVE_BLOCK), move_to)?;
        r.command(&Name::new(MOVE_BLOCK_UP), |tx, _| move_blocks(tx, false))?;
        r.command(&Name::new(MOVE_BLOCK_DOWN), |tx, _| move_blocks(tx, true))?;
        r.command(&Name::new(SET_ALIGN), |tx, args| {
            set_word(tx, args, ALIGN, &["start", "center", "end", "justify"])
        })?;
        r.command(&Name::new(SET_DIRECTION), |tx, args| set_word(tx, args, DIRECTION, &["ltr", "rtl"]))?;
        r.command(&Name::new(SET_INDENT), |tx, args| {
            set_each(tx, args, &[INDENT_START, INDENT_END, FIRST_LINE, HANGING], is_length)
        })?;
        r.command(&Name::new(SET_SPACING), |tx, args| {
            set_each(tx, args, &[SPACE_BEFORE, SPACE_AFTER], is_length)
        })?;
        r.command(&Name::new(SET_KEEP), |tx, args| set_each(tx, args, &FLAGS, is_flag))?;
        r.command(&Name::new(SET_LINE_HEIGHT), set_line_height)?;
        r.command(&Name::new(SET_TEXT_SIZE), set_text_size)?;
        r.attr(AttrSpec {
            name: Name::new(TABS),
            value: ValueType::Str,
            on: Scope::Only(vec![Name::new(TEXT_BLOCK)]),
        })?;
        r.command(&Name::new(SET_TABS), set_tabs)?;
        let blocks = || Scope::Only(vec![Name::new(TEXT_BLOCK)]);
        r.attr(AttrSpec { name: Name::new(BLOCK_FILL), value: ValueType::Int, on: blocks() })?;
        r.attr(AttrSpec { name: Name::new(BLOCK_EDGES), value: ValueType::Str, on: blocks() })?;
        r.attr(AttrSpec { name: Name::new(EDGE_COLOR), value: ValueType::Int, on: blocks() })?;
        r.command(&Name::new(SET_BLOCK_FILL), set_block_fill)?;
        r.command(&Name::new(SET_BLOCK_EDGES), set_block_edges)?;
        Ok(())
    }
}
