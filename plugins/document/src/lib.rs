//! The document: the node everything else is inside, holding blocks one under another.

use std::sync::Arc;

use ed_api::base::Au;
use ed_api::display::List;
use ed_api::inline::{Base, Fonts, TextStyle, one_line};
use ed_api::layout::{Flow, Geometry, Model, Sheet};
use ed_api::model::{AttrValue, Node, NodePos};
use ed_api::{
    Applied, Args, AttrSpec, CommandError, Content, Name, NodeSpec, Plugin, Problem, RegisterError,
    Registrar, Scope, Touched, ValueType, attr_key, kind_id,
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

/// A line at the head of every page and one at its foot. In the text, `{page}` stands for the page's
/// number and `{pages}` for how many there are.
pub const HEADER: &str = "header";
pub const FOOTER: &str = "footer";
/// Where each stands across the page: `start`, `center` or `end`.
pub const HEADER_ALIGN: &str = "header-align";
pub const FOOTER_ALIGN: &str = "footer-align";
/// Set the line at the head of every page: `text` and `align`; with no text there is none.
pub const SET_HEADER: &str = "set-header";
pub const SET_FOOTER: &str = "set-footer";

/// The longest line a command sets.
const LONGEST: usize = 500;
/// The size of the lines at the head and foot of a page.
const FURNITURE: Au = Au::points(10);

/// The line as it is drawn on one page: the numbers put in, nothing that is not text.
fn filled(template: &str, number: usize, pages: usize) -> String {
    let text = template.replace("{page}", &number.to_string()).replace("{pages}", &pages.to_string());
    text.chars().filter(|c| !c.is_control()).take(LONGEST).collect()
}

/// Draw the line at the head or the foot of a page, in the middle of the margin it stands in.
fn furnish(sheet: &Sheet<'_>, head: bool, list: &mut List) {
    let root = sheet.doc.root();
    let (name, align) = if head { (HEADER, HEADER_ALIGN) } else { (FOOTER, FOOTER_ALIGN) };
    let Some(AttrValue::Str(template)) = root.attr(attr_key(&Name::new(name))) else {
        return;
    };
    let text = filled(template, sheet.number, sheet.pages);
    if text.is_empty() {
        return;
    }
    let look = TextStyle { size: FURNITURE, ..TextStyle::default() };
    let line = one_line(&text, &look, Base::Auto, sheet.resources.get::<Fonts>());
    let Some(row) = line.rows.first() else {
        return;
    };
    let geometry = sheet.geometry;
    let (margin, top) = if head {
        (geometry.top, Au::ZERO)
    } else {
        (geometry.bottom, geometry.height.minus(geometry.bottom))
    };
    let y = Au(top.0.saturating_add(margin.0.saturating_sub(row.height.0).div_euclid(2)));
    let slack = geometry.body().inline.0.saturating_sub(row.line.width.0);
    // Counted from the edge where lines start; on a sheet that starts at the right that is the right.
    let from_start = match root.attr(attr_key(&Name::new(align))) {
        Some(AttrValue::Str(word)) if &**word == "start" => 0,
        Some(AttrValue::Str(word)) if &**word == "end" => slack,
        _ => slack.div_euclid(2),
    };
    let x = if geometry.rtl {
        geometry
            .width
            .0
            .saturating_sub(geometry.start.0)
            .saturating_sub(from_start)
            .saturating_sub(row.line.width.0)
    } else {
        geometry.start.0.saturating_add(from_start)
    };
    line.paint_first(Au(x), y.plus(row.baseline), list);
}

/// The text and the place a command gives a line; `Ok(None)` when there is to be no line.
fn line_args(args: &Args) -> Result<(Option<AttrValue>, Option<AttrValue>), CommandError> {
    let text = match args.get("text") {
        None | Some(AttrValue::Null) => None,
        Some(AttrValue::Str(text))
            if !text.is_empty() && text.len() <= LONGEST && !text.chars().any(char::is_control) =>
        {
            Some(AttrValue::Str(Arc::clone(text)))
        }
        Some(_) => return Err(CommandError::BadArg(Arc::from("text"))),
    };
    let align = match args.get("align") {
        None | Some(AttrValue::Null) => None,
        Some(AttrValue::Str(word)) if matches!(&**word, "start" | "center" | "end") => {
            Some(AttrValue::Str(Arc::clone(word)))
        }
        Some(_) => return Err(CommandError::BadArg(Arc::from("align"))),
    };
    Ok((text.clone(), align.filter(|_| text.is_some())))
}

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
        for name in [HEADER, FOOTER, HEADER_ALIGN, FOOTER_ALIGN] {
            r.attr(AttrSpec { name: Name::new(name), value: ValueType::Str, on: on() })?;
        }
        r.furniture(|sheet, list| {
            furnish(sheet, true, list);
            furnish(sheet, false, list);
        });
        for (command, text, align) in [(SET_HEADER, HEADER, HEADER_ALIGN), (SET_FOOTER, FOOTER, FOOTER_ALIGN)]
        {
            r.command(&Name::new(command), move |tx, args| {
                let (line, place) = line_args(args)?;
                let root = tx.doc().root().id();
                tx.set_attr(root, attr_key(&Name::new(text)), line)?;
                tx.set_attr(root, attr_key(&Name::new(align)), place)?;
                Ok(Applied::Yes)
            })?;
        }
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
