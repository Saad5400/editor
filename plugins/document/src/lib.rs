//! The document: the node everything else is inside, holding blocks one under another.

use std::sync::Arc;

use ed_api::base::Au;
use ed_api::layout::{Flow, Geometry, Model};
use ed_api::model::{AttrValue, Node, NodePos};
use ed_api::{
    Applied, AttrSpec, CommandError, Content, Name, NodeSpec, Plugin, Problem, RegisterError, Registrar,
    Scope, Touched, ValueType, attr_key, kind_id,
};
use ed_plugin_paragraph as paragraph;

pub const ID: &str = "document";
pub const NODE: &str = "doc";

/// The sheet the document is written on, each a length in 1/64 point on the root node.
pub const PAGE_WIDTH: &str = "page-width";
pub const PAGE_HEIGHT: &str = "page-height";
pub const MARGIN_TOP: &str = "margin-top";
pub const MARGIN_BOTTOM: &str = "margin-bottom";
/// The margin at the edge where lines start, and the one where they end.
pub const MARGIN_START: &str = "margin-start";
pub const MARGIN_END: &str = "margin-end";
/// Whether the sheet starts at the right: `ltr` or `rtl`.
pub const PAGE_DIRECTION: &str = "page-dir";
/// Set any of the above; an argument of nothing takes a setting away.
pub const SET_PAGE: &str = "set-page";

const LENGTHS: [&str; 6] = [PAGE_WIDTH, PAGE_HEIGHT, MARGIN_TOP, MARGIN_BOTTOM, MARGIN_START, MARGIN_END];
/// The smallest and largest side of a sheet, and the largest margin, a command sets.
const SIDE: (i64, i64) = (72 * 64, 5000 * 64);
const MARGIN: i64 = 2000 * 64;
/// The room for text a sheet always has, across and down, however large its margins.
const ROOM: Au = Au::points(36);

/// A length stored on the root, as far as it makes sense: between `least` and `most`.
fn length(root: &Node, name: &str, least: i64, most: i64) -> Option<Au> {
    match root.attr(attr_key(&Name::new(name))) {
        Some(AttrValue::Int(value)) => i32::try_from((*value).clamp(least, most)).ok().map(Au),
        _ => None,
    }
}

/// Two margins that leave room between them on a side of `whole`.
fn fitted(first: Au, second: Au, whole: Au) -> (Au, Au) {
    let most = whole.minus(ROOM).max(Au::ZERO);
    if first.plus(second) <= most {
        return (first, second);
    }
    let half = Au(most.0.div_euclid(2));
    (half, half)
}

/// The sheet a document asks for; what it does not say is as on the sheet it is given.
fn sheet(root: &Node, otherwise: Geometry) -> Geometry {
    let side = |name: &str, otherwise: Au| length(root, name, SIDE.0, SIDE.1).unwrap_or(otherwise);
    let margin = |name: &str, otherwise: Au| length(root, name, 0, MARGIN).unwrap_or(otherwise);
    let (width, height) = (side(PAGE_WIDTH, otherwise.width), side(PAGE_HEIGHT, otherwise.height));
    let (top, bottom) =
        fitted(margin(MARGIN_TOP, otherwise.top), margin(MARGIN_BOTTOM, otherwise.bottom), height);
    let (start, end) =
        fitted(margin(MARGIN_START, otherwise.start), margin(MARGIN_END, otherwise.end), width);
    let rtl = match root.attr(attr_key(&Name::new(PAGE_DIRECTION))) {
        Some(AttrValue::Str(dir)) if &**dir == "rtl" => true,
        Some(AttrValue::Str(dir)) if &**dir == "ltr" => false,
        _ => otherwise.rtl,
    };
    Geometry { width, height, top, bottom, start, end, rtl }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Document;

pub fn plugin() -> Arc<dyn Plugin> {
    Arc::new(Document)
}

impl Plugin for Document {
    fn id(&self) -> Name {
        Name::new(ID)
    }

    fn requires(&self) -> Vec<Name> {
        vec![Name::new(paragraph::ID)]
    }

    fn register(&self, r: &mut Registrar<'_>) -> Result<(), RegisterError> {
        let node = Name::new(NODE);
        let children = vec![Name::new(paragraph::BLOCK)];
        r.node(NodeSpec {
            name: node.clone(),
            content: Content::Blocks { children, min: 1 },
            groups: vec![],
        })?;
        r.root(&node)?;
        r.layout(&node, Model::Flow(Flow::default()))?;
        let on = || Scope::Only(vec![node.clone()]);
        for name in LENGTHS {
            r.attr(AttrSpec { name: Name::new(name), value: ValueType::Int, on: on() })?;
        }
        r.attr(AttrSpec { name: Name::new(PAGE_DIRECTION), value: ValueType::Str, on: on() })?;
        r.sheet(|doc, otherwise| sheet(doc.root(), otherwise));
        r.command(&Name::new(SET_PAGE), |tx, args| {
            let mut changes = Vec::new();
            for name in LENGTHS {
                let (least, most) = if name.starts_with("page") { SIDE } else { (0, MARGIN) };
                let value = match args.get(name) {
                    None => continue,
                    Some(AttrValue::Null) => None,
                    Some(AttrValue::Int(value)) if (least..=most).contains(value) => {
                        Some(AttrValue::Int(*value))
                    }
                    Some(_) => return Err(CommandError::BadArg(Arc::from(name))),
                };
                changes.push((name, value));
            }
            match args.get(PAGE_DIRECTION) {
                None => {}
                Some(AttrValue::Null) => changes.push((PAGE_DIRECTION, None)),
                Some(AttrValue::Str(dir)) if matches!(&**dir, "ltr" | "rtl") => {
                    changes.push((PAGE_DIRECTION, Some(AttrValue::Str(Arc::clone(dir)))));
                }
                Some(_) => return Err(CommandError::BadArg(Arc::from(PAGE_DIRECTION))),
            }
            let root = tx.doc().root().id();
            for (name, value) in changes {
                tx.set_attr(root, attr_key(&Name::new(name)), value)?;
            }
            Ok(Applied::Yes)
        })?;
        // A document left with nothing in it gets an empty paragraph.
        let (doc, para) = (kind_id(&node), kind_id(&Name::new(paragraph::NODE)));
        r.normaliser(0, move |tx| {
            let problems = match tx.touched() {
                Touched::All => tx.schema().problems(tx.doc()),
                Touched::Nodes(nodes) => tx.schema().problems_in(tx.doc(), nodes.iter().copied()),
            };
            for problem in problems {
                if let Problem::TooFew { node, .. } = problem
                    && tx.doc().node(node).is_some_and(|found| found.kind() == doc)
                {
                    tx.insert_node(para, NodePos::FirstIn(node))?;
                }
            }
            Ok(())
        });
        Ok(())
    }
}
