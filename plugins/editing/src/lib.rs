//! Writing: typing, erasing in both directions, a new block, a line break. Works on any block of text,
//! whatever its kind.

use std::sync::Arc;

use ed_api::inline::graphemes;
use ed_api::model::{AttrValue, Body, Document, Node, NodeId, Op, TextProps};
use ed_api::{Applied, CommandError, Name, Plugin, RegisterError, Registrar, Tx};

pub const ID: &str = "editing";

/// Put `text` at the caret, in place of what is picked. With `replace`, in place of that many UTF-16
/// units before the caret instead: for text that changes while it is being composed.
pub const INSERT_TEXT: &str = "insert-text";
pub const INSERT_LINE_BREAK: &str = "insert-line-break";
/// Erase what is picked, or the sign before the caret; with `word` true the word before it.
pub const DELETE_BACKWARD: &str = "delete-backward";
/// Erase what is picked, or the sign after the caret; with `word` true the word after it.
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

/// A node and the nodes it is inside, outwards to the root.
fn chain(doc: &Document, node: NodeId) -> Vec<NodeId> {
    let mut up = vec![node];
    let mut at = node;
    while let Some(holder) = doc.parent_of(at) {
        up.push(holder);
        at = holder;
    }
    up
}

/// Delete a node: a block of text with its text, anything else by itself, so that what it holds stays
/// as it was for undo.
fn drop_node(tx: &mut Tx<'_>, node: &Node) -> Result<(), CommandError> {
    if matches!(node.body(), Body::Inline(_)) {
        tx.delete_node(node.id())?;
        return Ok(());
    }
    let mut elems = ed_api::base::IdRangeSet::new();
    elems.insert_id(node.id());
    let op = tx.fresh(1)?;
    tx.push(Op::Delete { op, elems })?;
    Ok(())
}

/// Remove what is selected, if anything, and leave the caret there. `Ok(None)` when there is no caret.
///
/// Picked text goes wherever it is. Whole blocks between the two ends go with it when they lie side by
/// side with the blocks that hold the ends: a table between two paragraphs goes, the cells of a table
/// the selection only reaches into are emptied and stay. The two end blocks are joined into one when
/// they are themselves side by side.
fn erase_selection(tx: &mut Tx<'_>) -> Result<Option<(NodeId, u64)>, CommandError> {
    let spans = tx.spans();
    let (Some(first), Some(last)) = (spans.first().copied(), spans.last().copied()) else {
        return Ok(None);
    };
    let caret = (first.0, first.1);
    if spans.len() == 1 {
        tx.delete_text(first.0, first.1, first.2)?;
        tx.place_caret(first.0, first.1)?;
        return Ok(Some(caret));
    }
    // The innermost node both ends are inside, and its two children that hold them.
    let doc = tx.doc().clone();
    let (up_first, up_last) = (chain(&doc, first.0), chain(&doc, last.0));
    let holder = up_first.iter().find(|id| up_last.contains(id)).copied();
    let under = |up: &[NodeId]| {
        let at = up.iter().position(|id| Some(*id) == holder)?;
        up.get(at.checked_sub(1)?).copied()
    };
    let (from, to) = (under(&up_first), under(&up_last));
    let mut between: Vec<Arc<Node>> = Vec::new();
    if let Some(Body::Blocks(children)) = holder.and_then(|id| doc.node(id)).as_deref().map(Node::body) {
        let mut inside = false;
        for child in children.iter().map(ed_api::model::Child::node).filter(|child| child.is_live()) {
            if Some(child.id()) == to {
                break;
            }
            if inside {
                between.push(Arc::clone(child));
            }
            inside |= Some(child.id()) == from;
        }
    }
    for (node, start, end) in &spans {
        let goes_whole = chain(&doc, *node).iter().any(|id| between.iter().any(|gone| gone.id() == *id));
        if !goes_whole && end > start {
            tx.delete_text(*node, *start, *end)?;
        }
    }
    for node in &between {
        drop_node(tx, node)?;
    }
    if from == Some(first.0) && to == Some(last.0) {
        tx.join(last.0)?;
    }
    tx.place_caret(first.0, first.1)?;
    Ok(Some(caret))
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
    let picked = match tx.spans().as_slice() {
        [(node, from, to)] if to > from => Some((*node, *to, tx.doc().text_len(*node).unwrap_or(0))),
        _ => None,
    };
    let Some((node, at)) = erase_selection(tx)? else {
        return Ok(Applied::NotApplicable);
    };
    // Where what was picked is only proposed to go, it stands there still: what is written in
    // its place comes after it, as changes that are tracked are read — the old words, then the new.
    let at = match picked {
        Some((held, to, before)) if held == node => {
            let gone = before.saturating_sub(tx.doc().text_len(node).unwrap_or(0));
            to.saturating_sub(gone).max(at)
        }
        _ => at,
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

/// Put text in place of the `replace` UTF-16 units before the caret: what a keyboard that composes
/// — a word being spelt out, an accent waiting for its letter — does as the composed text changes.
/// The new text has the look of what it replaces, and all of it is one step to undo with the typing
/// around it. Only at a caret, with that much text before it in its block, and never cutting a sign
/// in two; no text at all takes what was composed away.
fn recompose(tx: &mut Tx<'_>, text: &str, replace: u64) -> Result<Applied, CommandError> {
    let bad = |name: &str| CommandError::BadArg(Arc::from(name));
    if !text.is_empty() && !typable(text) {
        return Err(bad("text"));
    }
    let [(node, from, to)] = tx.spans()[..] else {
        return Ok(Applied::NotApplicable);
    };
    let start = to.checked_sub(replace).filter(|_| from == to).ok_or_else(|| bad("replace"))?;
    let whole = tx.doc().text(node).is_some_and(|written| byte(&written, start).is_some());
    if !whole {
        return Err(bad("replace"));
    }
    tx.step("type", true);
    let look = tx.doc().inherited_at(node, to).unwrap_or_default();
    tx.delete_text(node, start, to)?;
    if !text.is_empty() {
        tx.insert_text(node, start, text, TextProps::Set(look.with(tx.carried())))?;
    }
    tx.place_caret(node, start.saturating_add(units(text)))?;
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

/// Whether a command asks for a whole word: `word` true.
fn whole_word(args: &ed_api::Args) -> Result<bool, CommandError> {
    match args.get("word") {
        None | Some(AttrValue::Null | AttrValue::Bool(false)) => Ok(false),
        Some(AttrValue::Bool(true)) => Ok(true),
        Some(_) => Err(CommandError::BadArg(Arc::from("word"))),
    }
}

/// A sign that is part of a word: a letter, a digit, or a mark written on one.
fn of_word(c: char) -> bool {
    c.is_alphanumeric()
        || matches!(c, '\u{0300}'..='\u{036F}' | '\u{0610}'..='\u{061A}' | '\u{064B}'..='\u{065F}' | '\u{0670}' | '\u{0640}' | '\'' | '\u{2019}')
}

/// How many UTF-16 units before an offset the erase key removes with the word key held: the
/// spaces before the caret and the word before them, or one sign that is neither.
fn word_back(text: &str, offset: usize) -> u64 {
    let before = text.get(..offset).unwrap_or("");
    let bare = before.trim_end_matches(|c: char| c.is_whitespace() && c != '\n');
    let word = bare.trim_end_matches(of_word);
    let kept = if word.len() < bare.len() {
        word.len()
    } else {
        bare.char_indices().next_back().map_or(0, |(at, _)| at)
    };
    units(before.get(kept..).unwrap_or(""))
}

/// The same after an offset: the word the caret is in or before, and the spaces after it.
fn word_forward(text: &str, offset: usize) -> u64 {
    let after = text.get(offset..).unwrap_or("");
    let rest = after.trim_start_matches(of_word);
    let rest = if rest.len() < after.len() {
        rest
    } else {
        let mut signs = after.chars();
        signs.next();
        signs.as_str()
    };
    let rest = rest.trim_start_matches(|c: char| c.is_whitespace() && c != '\n');
    units(after.get(..after.len().saturating_sub(rest.len())).unwrap_or(""))
}

fn delete_backward(tx: &mut Tx<'_>, word: bool) -> Result<Applied, CommandError> {
    if picked(tx) {
        return Ok(if erase_selection(tx)?.is_some() { Applied::Yes } else { Applied::NotApplicable });
    }
    let Some((node, at)) = tx.head() else {
        return Ok(Applied::NotApplicable);
    };
    let text = tx.doc().text(node).unwrap_or_default();
    if let Some(here) = byte(&text, at).filter(|here| *here > 0) {
        let start = at.saturating_sub(if word { word_back(&text, here) } else { step_back(&text, here) });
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

fn delete_forward(tx: &mut Tx<'_>, word: bool) -> Result<Applied, CommandError> {
    if picked(tx) {
        return Ok(if erase_selection(tx)?.is_some() { Applied::Yes } else { Applied::NotApplicable });
    }
    let Some((node, at)) = tx.head() else {
        return Ok(Applied::NotApplicable);
    };
    let text = tx.doc().text(node).unwrap_or_default();
    if let Some(here) = byte(&text, at).filter(|here| *here < text.len()) {
        let far = if word { word_forward(&text, here) } else { step_forward(&text, here) };
        tx.delete_text(node, at, at.saturating_add(far))?;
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
            let replace = match args.get("replace") {
                None => 0,
                Some(AttrValue::Int(units)) if *units >= 0 => u64::try_from(*units).unwrap_or(0),
                Some(_) => return Err(CommandError::BadArg(Arc::from("replace"))),
            };
            if replace > 0 {
                return recompose(tx, text, replace);
            }
            if !typable(text) {
                return Err(CommandError::BadArg(Arc::from("text")));
            }
            insert(tx, text, true)
        })?;
        r.command(&Name::new(INSERT_LINE_BREAK), |tx, _| insert(tx, "\n", false))?;
        r.command(&Name::new(TAB), |tx, _| insert(tx, "\t", false))?;
        r.command(&Name::new(BACK_TAB), |_, _| Ok(Applied::NotApplicable))?;
        r.command(&Name::new(DELETE_BACKWARD), |tx, args| delete_backward(tx, whole_word(args)?))?;
        r.command(&Name::new(DELETE_FORWARD), |tx, args| delete_forward(tx, whole_word(args)?))?;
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
