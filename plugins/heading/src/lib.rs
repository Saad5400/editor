//! Titles: a block of text with a level from 1 to 6, set larger and bold and kept with what follows it.

use std::sync::Arc;

use ed_api::base::Au;
use ed_api::inline::{BlockStyle, TextStyle};
use ed_api::layout::{Keep, Rules};
use ed_api::model::{AttrKey, AttrValue, Node, NodeId};
use ed_api::{
    Applied, AttrSpec, CommandError, Content, Name, NodeSpec, Plugin, RegisterError, Registrar, Scope,
    ValueType, attr_key, kind_id,
};
use ed_plugin_editing as editing;
use ed_plugin_paragraph as paragraph;

pub const ID: &str = "heading";
pub const NODE: &str = "heading";
/// 1 for the largest title to 6 for the smallest.
pub const LEVEL: &str = "level";
/// Make the caret's block a title of `level`, or with no level or level 0 a paragraph again.
pub const SET_HEADING: &str = "set-heading";

pub const LEVELS: i64 = 6;
/// The text size of each level, in points.
const SIZES: [i32; 6] = [20, 16, 14, 12, 12, 12];

#[derive(Clone, Copy, Debug, Default)]
pub struct Heading;

pub fn plugin() -> Arc<dyn Plugin> {
    Arc::new(Heading)
}

fn level_key() -> AttrKey {
    attr_key(&Name::new(LEVEL))
}

/// A title's level, whatever is stored: a value out of range counts as the nearest level.
fn level(node: &Node) -> Option<usize> {
    let AttrValue::Int(level) = node.attr(level_key())? else {
        return None;
    };
    usize::try_from((*level).clamp(1, LEVELS)).ok()
}

impl Plugin for Heading {
    fn id(&self) -> Name {
        Name::new(ID)
    }

    fn requires(&self) -> Vec<Name> {
        vec![Name::new(paragraph::ID)]
    }

    fn register(&self, r: &mut Registrar<'_>) -> Result<(), RegisterError> {
        let node = Name::new(NODE);
        let groups = vec![Name::new(paragraph::BLOCK), Name::new(paragraph::TEXT_BLOCK)];
        r.node(NodeSpec { name: node.clone(), content: Content::Text, groups })?;
        r.attr(AttrSpec {
            name: Name::new(LEVEL),
            value: ValueType::Int,
            on: Scope::Only(vec![node.clone()]),
        })?;
        let text = TextStyle { bold: true, ..TextStyle::default() };
        let keep = Keep { with_next: true, ..Keep::default() };
        let rules = Rules { keep, space_before: Au::points(12), space_after: Au::points(6) };
        r.text_layout(&node, text, BlockStyle { rules, ..BlockStyle::default() })?;
        r.node_text_style(|node, style| {
            let size = level(node).and_then(|level| SIZES.get(level.checked_sub(1)?));
            if let Some(points) = size {
                style.size = Au::points(*points);
            }
        });
        // A title is a title of its level for whoever makes an outline.
        let titled = kind_id(&node);
        r.title(move |node| {
            let level = level(node).filter(|_| node.kind() == titled)?;
            u8::try_from(level).ok()
        });
        r.followed_by(&node, &Name::new(paragraph::NODE));
        let (heading, plain) = (kind_id(&node), kind_id(&Name::new(paragraph::NODE)));
        // One to six `#` and a space typed at the start of a paragraph make it a title of that level.
        r.before(&Name::new(editing::INSERT_TEXT), move |tx, args| {
            let spaced = matches!(args.get("text"), Some(AttrValue::Str(text)) if &**text == " ");
            let Some((block, from, to)) = tx.span().filter(|_| spaced && args.get("replace").is_none())
            else {
                return Ok(Applied::NotApplicable);
            };
            let is_plain = tx.doc().node(block).is_some_and(|found| found.kind() == plain);
            let text = tx.doc().text(block).unwrap_or_default();
            let marks = text.chars().take_while(|c| *c == '#').count();
            let asked = i64::try_from(marks).ok().filter(|level| (1..=LEVELS).contains(level));
            let Some(asked) =
                asked.filter(|level| is_plain && from == to && u64::try_from(*level).ok() == Some(from))
            else {
                return Ok(Applied::NotApplicable);
            };
            tx.delete_text(block, 0, from)?;
            tx.set_kind(block, heading)?;
            tx.set_attr(block, level_key(), Some(AttrValue::Int(asked)))?;
            tx.place_caret(block, 0)?;
            Ok(Applied::Yes)
        });
        r.command(&Name::new(SET_HEADING), move |tx, args| {
            let level = match args.get("level") {
                None | Some(AttrValue::Null | AttrValue::Int(0)) => None,
                Some(AttrValue::Int(level)) if (1..=LEVELS).contains(level) => Some(*level),
                Some(_) => return Err(CommandError::BadArg(Arc::from("level"))),
            };
            // Only paragraphs and titles are turned into the other; blocks of other kinds stay.
            let doc = tx.doc();
            let ours = |block: &NodeId| {
                doc.node(*block).is_some_and(|found| found.kind() == heading || found.kind() == plain)
            };
            let blocks: Vec<NodeId> = tx.blocks().into_iter().filter(ours).collect();
            for block in &blocks {
                tx.set_kind(*block, if level.is_some() { heading } else { plain })?;
                tx.set_attr(*block, level_key(), level.map(AttrValue::Int))?;
            }
            Ok(if blocks.is_empty() { Applied::NotApplicable } else { Applied::Yes })
        })?;
        Ok(())
    }
}
