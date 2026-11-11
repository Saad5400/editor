//! Writing: typing, erasing in both directions, a new block, a line break. Works on any block of text,
//! whatever its kind.

use std::sync::Arc;

use ed_api::inline::graphemes;
use ed_api::model::{Body, Document, Node, NodeId, TextProps};
use ed_api::{Applied, CommandError, Name, Plugin, RegisterError, Registrar, Tx};

pub const ID: &str = "editing";

pub const INSERT_TEXT: &str = "insert-text";
pub const INSERT_LINE_BREAK: &str = "insert-line-break";
pub const DELETE_BACKWARD: &str = "delete-backward";
pub const DELETE_FORWARD: &str = "delete-forward";
pub const SPLIT_BLOCK: &str = "split-block";
/// What the tab key does where no plugin has another use for it: a tab in the text.
pub const TAB: &str = "tab";
/// The tab key with shift: nothing, unless a plugin has a use for it.
pub const BACK_TAB: &str = "back-tab";

#[derive(Clone, Copy, Debug, Default)]
pub struct Editing;

pub fn plugin() -> Arc<dyn Plugin> {
    Arc::new(Editing)
}

fn units(text: &str) -> u64 {
    u64::try_from(text.encode_utf16().count()).unwrap_or(u64::MAX)
}

/// A UTF-16 offset of a text as a byte offset.
fn byte(text: &str, offset: u64) -> Option<usize> {
    let mut passed = 0u64;
    for (at, c) in text.char_indices() {
        if passed >= offset {
            return (passed == offset).then_some(at);
        }
        passed = passed.saturating_add(u64::try_from(c.len_utf16()).unwrap_or(2));
    }
    (passed == offset).then_some(text.len())
}

fn is_text(node: &Node) -> bool {
    node.is_live() && matches!(node.body(), Body::Inline(_))
}

/// The shown siblings of a node, in order, and where the node is among them.
fn siblings(doc: &Document, node: NodeId) -> Option<(Vec<Arc<Node>>, usize)> {
    let holder = doc.node(doc.parent_of(node)?)?;
    let Body::Blocks(children) = holder.body() else {
        return None;
    };
    let shown: Vec<Arc<Node>> =
        children.iter().map(|child| Arc::clone(child.node())).filter(|child| child.is_live()).collect();
    let at = shown.iter().position(|child| child.id() == node)?;
    Some((shown, at))
}

/// Remove what is selected, if anything, and leave the caret there. `Ok(None)` when there is no caret, or
/// a selection this
/// plugin cannot remove: its two ends are in blocks that are not side by side in one holder.
fn erase_selection(tx: &mut Tx<'_>) -> Result<Option<(NodeId, u64)>, CommandError> {
    let Some(selection) = tx.selection() else {
        return Ok(None);
    };
    let place = |tx: &Tx<'_>, anchor| tx.doc().anchor_offset(anchor).map(|at| (at.container, at.offset));
    let (Some(anchor), Some(head)) = (place(tx, &selection.anchor), place(tx, &selection.head)) else {
        return Ok(None);
    };
    if anchor.0 == head.0 {
        let (from, to) = (anchor.1.min(head.1), anchor.1.max(head.1));
        tx.delete_text(anchor.0, from, to)?;
        tx.place_caret(anchor.0, from)?;
        return Ok(Some((anchor.0, from)));
    }
    let order = (tx.doc().position(&selection.anchor), tx.doc().position(&selection.head));
    let (first, last) = if order.0 <= order.1 { (anchor, head) } else { (head, anchor) };
    let Some((shown, from)) = siblings(tx.doc(), first.0) else {
        return Ok(None);
    };
    let Some(to) = shown.iter().position(|node| node.id() == last.0).filter(|to| *to > from) else {
        return Ok(None);
    };
    let end = tx.doc().text_len(first.0).unwrap_or(first.1);
    tx.delete_text(first.0, first.1, end)?;
    for between in shown.get(from.saturating_add(1)..to).unwrap_or(&[]) {
        tx.delete_node(between.id())?;
    }
    tx.delete_text(last.0, 0, last.1)?;
    tx.join(last.0)?;
    tx.place_caret(first.0, first.1)?;
    Ok(Some(first))
}

fn picked(tx: &Tx<'_>) -> bool {
    tx.selection().is_some_and(|selection| selection.anchor != selection.head)
        && tx.span().is_none_or(|(_, from, to)| from != to)
}

/// Text a user can type: no control characters but the tab and the line break.
fn typable(text: &str) -> bool {
    !text.is_empty() && text.chars().all(|c| !c.is_control() || c == '\t' || c == '\n')
}

/// Put text at the caret, in place of what is picked. With `typed`, letters typed one after another
/// are undone together.
fn insert(tx: &mut Tx<'_>, text: &str, typed: bool) -> Result<Applied, CommandError> {
    let Some((node, at)) = erase_selection(tx)? else {
        return Ok(Applied::NotApplicable);
    };
    if typed {
        tx.step("type", true);
    }
    let props = match tx.carried() {
        [] => TextProps::Inherit,
        carried => TextProps::Set(tx.doc().inherited_at(node, at).unwrap_or_default().with(carried)),
    };
    tx.insert_text(node, at, text, props)?;
    tx.place_caret(node, at.saturating_add(units(text)))?;
    Ok(Applied::Yes)
}

/// Characters that make one sign out of several: erasing one of them alone would leave a broken sign.
fn bound(c: char) -> bool {
    matches!(c, '\u{200D}' | '\u{FE00}'..='\u{FE0F}' | '\u{20E3}' | '\r') || u32::from(c) > 0xFFFF
}

/// How many UTF-16 units before an offset one press of the erase key removes: the last mark of a letter
/// with marks, so that a vowel sign can be corrected alone, but the whole of a sign made of several.
fn step_back(text: &str, offset: usize) -> u64 {
    let stops = graphemes(text);
    let start = stops.iter().copied().rfind(|stop| *stop < offset).unwrap_or(0);
    let cluster = text.get(start..offset).unwrap_or("");
    let last = cluster.chars().next_back().map_or(0, char::len_utf16);
    let whole = cluster.chars().any(bound);
    if whole { units(cluster) } else { u64::try_from(last).unwrap_or(1) }
}

/// How many UTF-16 units after an offset the forward erase key removes: one whole sign.
fn step_forward(text: &str, offset: usize) -> u64 {
    let stops = graphemes(text);
    let end = stops.iter().copied().find(|stop| *stop > offset).unwrap_or(text.len());
    units(text.get(offset..end).unwrap_or(""))
}

fn delete_backward(tx: &mut Tx<'_>) -> Result<Applied, CommandError> {
    if picked(tx) {
        return Ok(if erase_selection(tx)?.is_some() { Applied::Yes } else { Applied::NotApplicable });
    }
    let Some((node, at)) = tx.head() else {
        return Ok(Applied::NotApplicable);
    };
    let text = tx.doc().text(node).unwrap_or_default();
    if let Some(here) = byte(&text, at).filter(|here| *here > 0) {
        let start = at.saturating_sub(step_back(&text, here));
        tx.delete_text(node, start, at)?;
        tx.place_caret(node, start)?;
        tx.step("erase-back", true);
        return Ok(Applied::Yes);
    }
    // At the start of a block: join it to the block of text before it.
    let before = siblings(tx.doc(), node).and_then(|(shown, index)| {
        shown.get(index.checked_sub(1)?).filter(|left| is_text(left)).map(|left| left.id())
    });
    let Some(left) = before else {
        return Ok(Applied::NotApplicable);
    };
    let end = tx.doc().text_len(left).unwrap_or(0);
    tx.join(node)?;
    tx.place_caret(left, end)?;
    Ok(Applied::Yes)
}

fn delete_forward(tx: &mut Tx<'_>) -> Result<Applied, CommandError> {
    if picked(tx) {
        return Ok(if erase_selection(tx)?.is_some() { Applied::Yes } else { Applied::NotApplicable });
    }
    let Some((node, at)) = tx.head() else {
        return Ok(Applied::NotApplicable);
    };
    let text = tx.doc().text(node).unwrap_or_default();
    if let Some(here) = byte(&text, at).filter(|here| *here < text.len()) {
        tx.delete_text(node, at, at.saturating_add(step_forward(&text, here)))?;
        tx.place_caret(node, at)?;
        tx.step("erase-on", true);
        return Ok(Applied::Yes);
    }
    // At the end of a block: join the block of text after it to it.
    let after = siblings(tx.doc(), node).and_then(|(shown, index)| {
        shown.get(index.saturating_add(1)).filter(|right| is_text(right)).map(|right| right.id())
    });
    let Some(right) = after else {
        return Ok(Applied::NotApplicable);
    };
    tx.join(right)?;
    tx.place_caret(node, at)?;
    Ok(Applied::Yes)
}

/// An empty block split off the end of `from` becomes the kind that follows `from`'s kind, if its plugin
/// named one, and lets go of the attributes that kind may not carry.
fn follow(tx: &mut Tx<'_>, from: NodeId, new: NodeId) -> Result<(), CommandError> {
    let kind = tx.doc().node(from).map(|node| node.kind());
    let Some(next) = kind.and_then(|kind| tx.schema().follower(kind)) else {
        return Ok(());
    };
    tx.set_kind(new, next)?;
    let Some(node) = tx.doc().node(new) else {
        return Ok(());
    };
    let schema = tx.schema();
    let gone: Vec<_> = node
        .attrs()
        .filter(|(key, value, _)| value.is_some_and(|value| !schema.admits_attr(next, *key, value)))
        .map(|(key, ..)| key)
        .collect();
    for key in gone {
        tx.set_attr(new, key, None)?;
    }
    Ok(())
}

impl Plugin for Editing {
    fn id(&self) -> Name {
        Name::new(ID)
    }

    fn register(&self, r: &mut Registrar<'_>) -> Result<(), RegisterError> {
        r.command(&Name::new(INSERT_TEXT), |tx, args| {
            let text = args.str("text")?;
            if !typable(text) {
                return Err(CommandError::BadArg(Arc::from("text")));
            }
            insert(tx, text, true)
        })?;
        r.command(&Name::new(INSERT_LINE_BREAK), |tx, _| insert(tx, "\n", false))?;
        r.command(&Name::new(TAB), |tx, _| insert(tx, "\t", false))?;
        r.command(&Name::new(BACK_TAB), |_, _| Ok(Applied::NotApplicable))?;
        r.command(&Name::new(DELETE_BACKWARD), |tx, _| delete_backward(tx))?;
        r.command(&Name::new(DELETE_FORWARD), |tx, _| delete_forward(tx))?;
        r.command(&Name::new(SPLIT_BLOCK), |tx, _| {
            let Some((node, at)) = erase_selection(tx)? else {
                return Ok(Applied::NotApplicable);
            };
            // A block that starts empty has no text to take a look from: the caret carries the look of
            // the place the block was split at.
            let look = tx.doc().inherited_at(node, at).unwrap_or_default().with(tx.carried());
            let new = tx.split(node, at)?;
            tx.place_caret(new, 0)?;
            let schema = tx.schema();
            let stay: Vec<_> = tx.doc().node(new).map_or_else(Vec::new, |made| {
                made.attrs().filter(|(key, ..)| schema.stays_at_split(*key)).map(|(key, ..)| key).collect()
            });
            for key in stay {
                tx.set_attr(new, key, None)?;
            }
            if tx.doc().text_len(new) == Some(0) {
                follow(tx, node, new)?;
                tx.carry(look.iter().map(|(key, value)| (key, Some(value.clone()))).collect());
            }
            Ok(Applied::Yes)
        })?;
        Ok(())
    }
}
