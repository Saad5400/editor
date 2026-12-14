//! Titles: a block of text with a level from 1 to 6, set larger and bold and kept with what follows it.

use std::sync::Arc;

use ed_api::base::Au;
use ed_api::inline::{BlockStyle, TextStyle};
use ed_api::layout::{Keep, Rules};
use ed_api::model::{AttrKey, AttrValue, Node, NodeId};
use ed_api::{
    Applied, Args, AttrSpec, CommandError, Content, Name, NodeSpec, Plugin, RegisterError, Registrar, Scope,
    Tx, ValueType, attr_key, kind_id,
};
use ed_plugin_editing as editing;
use ed_plugin_paragraph as paragraph;

pub const ID: &str = "heading";
pub const NODE: &str = "heading";
/// 1 for the largest title to 6 for the smallest.
pub const LEVEL: &str = "level";
/// Make the caret's block a title of `level`, or with no level or level 0 a paragraph again.
pub const SET_HEADING: &str = "set-heading";

/// On a title: `true` if it is counted and has its number before it — `1.` for a first level,
/// `1.1.` for a second under it, and so on down. Nowhere is the number itself stored.
pub const NUMBERED: &str = "heading-numbered";
/// Say whether the titles among the picked blocks are numbered: `value` true or false.
pub const SET_NUMBERED: &str = "set-heading-numbered";

pub const LEVELS: i64 = 6;
/// The room a title's number stands in: this much for a first level, and as much again as
/// `NUMBER_STEP` for every level below it, whose numbers are longer.
pub const NUMBER_ROOM: Au = Au::points(28);
pub const NUMBER_STEP: Au = Au::points(16);
/// The text size of each level, in points.
const SIZES: [i32; 6] = [20, 16, 14, 12, 12, 12];

#[derive(Clone, Copy, Debug, Default)]
pub struct Heading;

pub fn plugin() -> Arc<dyn Plugin> {
    Arc::new(Heading)
}

fn level_key() -> AttrKey {
    static LEVEL_KEY: std::sync::LazyLock<AttrKey> = std::sync::LazyLock::new(|| attr_key(&Name::new(LEVEL)));
    *LEVEL_KEY
}

/// A title's level, whatever is stored: a value out of range counts as the nearest level.
fn level(node: &Node) -> Option<usize> {
    let AttrValue::Int(level) = node.attr(level_key())? else {
        return None;
    };
    usize::try_from((*level).clamp(1, LEVELS)).ok()
}

fn numbered(node: &Node) -> bool {
    static KEY: std::sync::LazyLock<AttrKey> = std::sync::LazyLock::new(|| attr_key(&Name::new(NUMBERED)));
    node.attr(*KEY) == Some(&AttrValue::Bool(true))
}

/// What the titles among the children of one node are numbered with: each level counts on under
/// the title above it and starts again under the next one. A level nothing was counted at yet is
/// left out of the number, so a document whose titles start at the second level starts at `1.`.
fn labels(children: &[Arc<Node>]) -> Vec<Option<Arc<str>>> {
    let mut counts = [0_u64; 6];
    let label = |node: &Arc<Node>| -> Option<Arc<str>> {
        let level = level(node).filter(|_| numbered(node))?;
        let (upto, below) = counts.split_at_mut(level);
        let own = upto.last_mut()?;
        *own = own.saturating_add(1);
        below.fill(0);
        let mut said = String::new();
        for count in upto.iter().filter(|count| **count > 0) {
            said.push_str(&count.to_string());
            said.push('.');
        }
        Some(Arc::from(said))
    };
    children.iter().map(label).collect()
}

/// The erase key at the start of a title makes it a paragraph before it takes anything away.
fn erase(
    tx: &mut ed_api::Tx<'_>,
    heading: ed_api::model::KindId,
    plain: ed_api::model::KindId,
) -> Result<Applied, CommandError> {
    let Some((block, 0, 0)) = tx.span() else {
        return Ok(Applied::NotApplicable);
    };
    if tx.doc().node(block).is_none_or(|found| found.kind() != heading) {
        return Ok(Applied::NotApplicable);
    }
    tx.set_kind(block, plain)?;
    tx.set_attr(block, level_key(), None)?;
    tx.set_attr(block, attr_key(&Name::new(NUMBERED)), None)?;
    Ok(Applied::Yes)
}

/// The marks of a title typed at the start of a plain paragraph, with a space after them: the
/// marks go and the paragraph is a title of as many levels as there were marks.
fn by_marker(
    tx: &mut Tx<'_>,
    args: &Args,
    heading: ed_api::model::KindId,
    plain: ed_api::model::KindId,
) -> Result<Applied, CommandError> {
    let spaced = matches!(args.get("text"), Some(AttrValue::Str(text)) if &**text == " ");
    let Some((block, from, to)) = tx.span().filter(|_| spaced && args.get("replace").is_none()) else {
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
            // A title that says the size of its text is of that size, whatever its level.
            if let Some(points) = size.filter(|_| paragraph::text_size(node).is_none()) {
                style.size = Au::points(*points);
            }
        });
        r.attr(AttrSpec {
            name: Name::new(NUMBERED),
            value: ValueType::Bool,
            on: Scope::Only(vec![node.clone()]),
        })?;
        r.labels(labels);
        // A title's number stands in room of its own before the title's text.
        r.block_style(|node, style| {
            if let Some(level) = level(node).filter(|_| numbered(node)) {
                let steps = i32::try_from(level.saturating_sub(1)).unwrap_or(0);
                let room = NUMBER_ROOM.plus(Au(NUMBER_STEP.0.saturating_mul(steps)));
                style.indent_start = style.indent_start.plus(room);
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
        // One to six `#` and a space typed at the start of a paragraph make it a title of that
        // level; the key that ends a paragraph, pressed after them, does as the space does.
        r.before(&Name::new(editing::INSERT_TEXT), move |tx, args| by_marker(tx, args, heading, plain));
        r.before(&Name::new(editing::SPLIT_BLOCK), move |tx, _| {
            // Only where the marks are all the paragraph holds: with words after them the key
            // cuts the paragraph, as ever.
            let alone = tx.span().is_some_and(|(block, _, to)| tx.doc().text_len(block) == Some(to));
            if !alone {
                return Ok(Applied::NotApplicable);
            }
            by_marker(tx, &Args::new().with("text", AttrValue::Str(Arc::from(" "))), heading, plain)
        });
        r.before(&Name::new(editing::DELETE_BACKWARD), move |tx, _| erase(tx, heading, plain));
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
                // A paragraph has no number of a title's.
                if level.is_none() {
                    tx.set_attr(*block, attr_key(&Name::new(NUMBERED)), None)?;
                }
            }
            Ok(if blocks.is_empty() { Applied::NotApplicable } else { Applied::Yes })
        })?;
        r.command(&Name::new(SET_NUMBERED), move |tx, args| {
            let on = match args.get("value") {
                Some(AttrValue::Bool(on)) => *on,
                _ => return Err(CommandError::BadArg(Arc::from("value"))),
            };
            let doc = tx.doc();
            let differs = |block: &NodeId| {
                doc.node(*block).is_some_and(|found| found.kind() == heading && numbered(&found) != on)
            };
            let blocks: Vec<NodeId> = tx.blocks().into_iter().filter(differs).collect();
            for block in &blocks {
                tx.set_attr(*block, attr_key(&Name::new(NUMBERED)), on.then_some(AttrValue::Bool(true)))?;
            }
            Ok(if blocks.is_empty() { Applied::NotApplicable } else { Applied::Yes })
        })?;
        Ok(())
    }
}
