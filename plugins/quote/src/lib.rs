//! Quotes: blocks of text set in from the side where their lines start, with a line down that side.
//! A quote is any block of text that says it is one: a paragraph, a title, an item of a list.

use std::sync::Arc;

use ed_api::base::Au;
use ed_api::display::Color;
use ed_api::model::{AttrKey, AttrValue, Node};
use ed_api::{
    Applied, Args, AttrSpec, CommandError, Name, Plugin, RegisterError, Registrar, Scope, Tx, ValueType,
    attr_key, kind_id,
};
use ed_plugin_paragraph as paragraph;

pub const ID: &str = "quote";
/// On a block of text: it is a quote.
pub const QUOTE: &str = "quote";
/// Make the blocks that are picked, or the caret's, quotes; where all of them are, make them plain
/// again.
pub const TOGGLE_QUOTE: &str = "toggle-quote";

/// The room a quote is set in by, and how far into that room its line stands.
pub const ROOM: Au = Au::points(18);
pub const LINE_AT: Au = Au::points(4);
pub const COLOR: Color = Color(0xB4B4_B4FF);

#[derive(Clone, Copy, Debug, Default)]
pub struct Quote;

pub fn plugin() -> Arc<dyn Plugin> {
    Arc::new(Quote)
}

fn key() -> AttrKey {
    attr_key(&Name::new(QUOTE))
}

pub fn is_quote(node: &Node) -> bool {
    node.attr(key()) == Some(&AttrValue::Bool(true))
}

fn toggle(tx: &mut Tx<'_>) -> Result<Applied, CommandError> {
    let blocks: Vec<Arc<Node>> = tx.spans().iter().filter_map(|(node, ..)| tx.doc().node(*node)).collect();
    if blocks.is_empty() {
        return Ok(Applied::NotApplicable);
    }
    let all = blocks.iter().all(|block| is_quote(block));
    for block in &blocks {
        tx.set_attr(block.id(), key(), (!all).then_some(AttrValue::Bool(true)))?;
    }
    Ok(Applied::Yes)
}

/// The caret's block, if it is a quote, nothing is picked, and the caret is at its start — and,
/// with `empty`, nothing is in it.
fn at_start(tx: &Tx<'_>, empty: bool) -> Option<Arc<Node>> {
    let (node, from, to) = tx.span()?;
    let found = tx.doc().node(node).filter(|found| is_quote(found))?;
    let fits = from == 0 && to == 0 && (!empty || tx.doc().text_len(node) == Some(0));
    fits.then_some(found)
}

/// A space typed after `>` that is all there is in a plain paragraph makes it a quote.
fn start_by_typing(tx: &mut Tx<'_>, args: &Args) -> Result<Applied, CommandError> {
    let spaced = matches!(args.get("text"), Some(AttrValue::Str(text)) if &**text == " ");
    let Some((node, from, to)) = tx.span().filter(|_| spaced && args.get("replace").is_none()) else {
        return Ok(Applied::NotApplicable);
    };
    let plain = kind_id(&Name::new(paragraph::NODE));
    let fits = tx.doc().node(node).is_some_and(|found| found.kind() == plain && !is_quote(&found));
    if !fits || (from, to) != (1, 1) || tx.doc().text(node).as_deref() != Some(">") {
        return Ok(Applied::NotApplicable);
    }
    tx.delete_text(node, 0, 1)?;
    tx.set_attr(node, key(), Some(AttrValue::Bool(true)))?;
    tx.place_caret(node, 0)?;
    Ok(Applied::Yes)
}

impl Plugin for Quote {
    fn id(&self) -> Name {
        Name::new(ID)
    }

    fn requires(&self) -> Vec<Name> {
        vec![Name::new(paragraph::ID)]
    }

    fn register(&self, r: &mut Registrar<'_>) -> Result<(), RegisterError> {
        let on = Scope::Only(vec![Name::new(paragraph::TEXT_BLOCK)]);
        r.attr(AttrSpec { name: Name::new(QUOTE), value: ValueType::Bool, on })?;
        // The line stands in the room the quote is set in by, whatever else sets the block in.
        r.block_style(|node, style| {
            if is_quote(node) {
                // Where the block has a label — an item of a list — the line stands before the
                // label's room, and the label between the line and the words.
                let before = style.indent_start.minus(style.label_room);
                style.barred = Some((COLOR, before.plus(LINE_AT)));
                style.indent_start = style.indent_start.plus(ROOM);
            }
        });
        r.command(&Name::new(TOGGLE_QUOTE), |tx, _| toggle(tx))?;
        r.before(&Name::new("insert-text"), start_by_typing);
        // The key that ends a paragraph, pressed after the sign, does as the space does.
        r.before(&Name::new("split-block"), |tx, _| {
            // Only where the marker is all the paragraph holds: with words after it the key
            // cuts the paragraph, as ever.
            let alone = tx.span().is_some_and(|(block, _, to)| tx.doc().text_len(block) == Some(to));
            if !alone {
                return Ok(Applied::NotApplicable);
            }
            start_by_typing(tx, &Args::new().with("text", AttrValue::Str(Arc::from(" "))))
        });
        // The key that starts a new block, in a quote with nothing in it, and the key that takes
        // back, at a quote's start, make the block plain again.
        for (name, empty) in [("split-block", true), ("delete-backward", false)] {
            r.before(&Name::new(name), move |tx, _| match at_start(tx, empty) {
                Some(block) => {
                    tx.set_attr(block.id(), key(), None)?;
                    Ok(Applied::Yes)
                }
                None => Ok(Applied::NotApplicable),
            });
        }
        Ok(())
    }
}
