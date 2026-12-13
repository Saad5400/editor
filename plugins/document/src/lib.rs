//! The document: the node everything else is inside, holding blocks one under another.

use std::sync::Arc;

use ed_api::base::Au;
use ed_api::display::List;
use ed_api::inline::{Base, Fonts, TextStyle, one_line};
use ed_api::layout::{Flow, Geometry, Model, Sheet};
use ed_api::model::{AttrValue, Body, Node, NodePos};
use ed_api::{
    Applied, Args, AttrSpec, CommandError, Content, Name, NodeSpec, Plugin, Problem, RegisterError,
    Registrar, Scope, Touched, ValueType, attr_key, kind_id,
};
use ed_plugin_paragraph as paragraph;

mod sections;
pub use sections::{
    INSERT_SECTION, NUMBERS, PAGE_NUMBER_DIGITS, PAGE_NUMBER_START, PAGE_NUMBER_TEXT, PAGE_NUMBERS,
    REMOVE_SECTION, SECTION, SECTIONS, SET_SECTION, admits, digits, settings,
};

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
/// On a document that is the pages of a file: how large each of the file's pages is, in points
/// — `842x595;;612x792`, a page each in their order, nothing for a page as large as the sheet.
/// The pages are set on one sheet to be read and written on; a file made of the document has
/// each page as large as it was.
pub const PAGE_SHEETS: &str = "page-sheets";
/// On the document: `loose` where its pages end loosely — a line may stand alone at the foot of
/// a page or at the head of the next: how the pages of a document ended where it was written
/// before, so that it keeps them. A document that says nothing keeps two lines of a paragraph
/// together at either end of a page. `set-page` says it.
pub const PAGE_ENDS: &str = "page-ends";
/// Set any of the above; an argument of nothing takes a setting away.
pub const SET_PAGE: &str = "set-page";
/// On the document: how many columns the text of its pages is set in — two to four; one without
/// it — and the room between two of them in 1/64 point, a quarter of an inch where it says none.
/// `set-page` says both, under these names.
pub const COLUMNS: &str = "page-columns";
pub const COLUMN_GAP: &str = "page-column-gap";
/// The most columns a page has, and the room between two where none is said.
pub const MOST_COLUMNS: i64 = 4;
pub const GAP: Au = Au::points(18);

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

/// Blocks set at the head of every page, and at its foot: a child of the document that holds blocks and
/// is no part of the document's flow. It says that it is not shown, so nothing in it is walked as the
/// document's text. A document's first one of each kind counts.
pub const PAGE_HEAD: &str = "page-head";
pub const PAGE_FOOT: &str = "page-foot";
/// Give the document blocks for the head of every page, or for its foot, if it has none: one paragraph,
/// holding `text` if there is some. With `first` true: blocks for the first page only, which stand
/// there in place of the others.
pub const ADD_PAGE_HEAD: &str = "add-page-head";
pub const ADD_PAGE_FOOT: &str = "add-page-foot";
/// Take the blocks at the head of every page away, or those at its foot; with `first` true, those
/// of the first page only.
pub const REMOVE_PAGE_HEAD: &str = "remove-page-head";
pub const REMOVE_PAGE_FOOT: &str = "remove-page-foot";
/// How far the blocks at the head stand from the top of the sheet, and those at the foot end from its
/// bottom, where they do not say (`edge`, on the blocks' holder, in 1/64 point).
pub const EDGE: Au = Au::points(36);
pub const STORY_EDGE: &str = "edge";
/// On the blocks at the head or the foot: `true` where the first page does not show them — a page
/// of the title. The room they take is left on that page too, so that no page's text moves.
pub const STORY_SKIP_FIRST: &str = "skip-first";
/// On the blocks at the head or the foot: `true` on those that stand on the first page only, in
/// place of the ones every other page has — other words for the first page. A document has at
/// most one of these at each end, beside the one for every page.
pub const STORY_FIRST: &str = "first-only";
/// Say of the blocks at the head of pages, or of those at their foot, whether the first page shows
/// them (`skip-first`: true, false or nothing) and how far they stand from the sheet's edge
/// (`edge`, in 1/64 point, or nothing for the usual). With `first` true, of the blocks of the
/// first page only.
pub const SET_PAGE_HEAD: &str = "set-page-head";
pub const SET_PAGE_FOOT: &str = "set-page-foot";
/// The room between those blocks and the text of the page.
pub const STORY_GAP: Au = Au::points(6);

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

/// The document's blocks for the head of every page, or for its foot: the first child of that kind.
pub fn story(doc: &ed_api::model::Document, head: bool) -> Option<Arc<Node>> {
    story_of(doc, head, false)
}

/// The document's blocks for the head of its first page only, or for its foot.
pub fn first_story(doc: &ed_api::model::Document, head: bool) -> Option<Arc<Node>> {
    story_of(doc, head, true)
}

/// Whether blocks at an end of pages are those of the first page only.
fn first_only(node: &Node) -> bool {
    node.attr(attr_key(&Name::new(STORY_FIRST))) == Some(&AttrValue::Bool(true))
}

fn story_of(doc: &ed_api::model::Document, head: bool, first: bool) -> Option<Arc<Node>> {
    let kind = kind_id(&Name::new(if head { PAGE_HEAD } else { PAGE_FOOT }));
    let Body::Blocks(children) = doc.root().body() else {
        return None;
    };
    children
        .iter()
        .map(ed_api::model::Child::node)
        .find(|child| child.is_live() && child.kind() == kind && first_only(child) == first)
        .cloned()
}

/// A question: the blocks at the head and the foot of pages — for each there is, `where` it
/// stands (`head`, `foot`), whether it is the first page's own (`first`), whether the first page
/// leaves it out (`skip-first`), and its `text`, a block a line. Each record is about the holder
/// of those blocks.
pub const ENDS: &str = "ends";

fn told(doc: &ed_api::model::Document, _: &Args) -> Vec<ed_api::Told> {
    let mut found = Vec::new();
    for (head, first) in [(true, false), (true, true), (false, false), (false, true)] {
        let Some(story) = story_of(doc, head, first) else { continue };
        let Body::Blocks(children) = story.body() else { continue };
        let lines: Vec<String> = children
            .iter()
            .map(ed_api::model::Child::node)
            .filter(|child| child.is_live())
            .filter_map(|child| doc.text(child.id()))
            .collect();
        let mut said = Args::new()
            .with("where", AttrValue::Str(Arc::from(if head { "head" } else { "foot" })))
            .with("text", AttrValue::Str(Arc::from(lines.join("\n"))));
        if first {
            said = said.with("first", AttrValue::Bool(true));
        }
        if story.attr(attr_key(&Name::new(STORY_SKIP_FIRST))) == Some(&AttrValue::Bool(true)) {
            said = said.with("skip-first", AttrValue::Bool(true));
        }
        found.push(ed_api::Told { object: false, said, at: None, of: Some(story.id()) });
    }
    found
}

/// Whether a command is about the blocks of the first page only.
fn first(args: &Args) -> Result<bool, CommandError> {
    match args.get("first") {
        None | Some(AttrValue::Null) => Ok(false),
        Some(AttrValue::Bool(first)) => Ok(*first),
        Some(_) => Err(CommandError::BadArg(Arc::from("first"))),
    }
}

/// The blocks a page shows at one end: the first page its own where it has them, and otherwise
/// those of every page — unless they say the first page does not show them.
fn shown_story(sheet: &Sheet<'_>, head: bool) -> Option<Arc<Node>> {
    let every = story(sheet.doc, head);
    if sheet.number != 1 {
        return every;
    }
    first_story(sheet.doc, head).or_else(|| every.filter(|node| !skips_first(node)))
}

/// Blocks of an end of pages laid out as wide as the page's text, and how far they stand from the
/// sheet's edge.
fn laid_story(sheet: &Sheet<'_>, node: &Arc<Node>) -> Option<(Arc<ed_api::layout::Fragment>, Au)> {
    // Their text may ask for the page's number.
    let digits = sections::digits(sheet.doc, sheet.section);
    let numbers = ed_api::inline::PageNumbers { number: sheet.shown, pages: sheet.pages, digits };
    let resources = sheet.resources.clone().with(Arc::new(numbers));
    let fragment = sheet.lay_with(node, sheet.geometry.body().inline, &resources)?;
    Some((fragment, length(node, STORY_EDGE, 0, MARGIN).unwrap_or(EDGE)))
}

/// The blocks at the head or the foot of a page where they stand on the sheet.
fn stood_story(sheet: &Sheet<'_>, head: bool) -> Option<ed_api::layout::Stood> {
    let node = shown_story(sheet, head)?;
    let geometry = sheet.geometry;
    let (fragment, edge) = laid_story(sheet, &node)?;
    let left = if geometry.rtl { geometry.end } else { geometry.start };
    let from_bottom = geometry.height.0.saturating_sub(edge.0).saturating_sub(fragment.size.block.0);
    let top = if head { edge } else { Au(from_bottom) };
    Some(ed_api::layout::Stood { fragment, x: left, y: top })
}

/// Whether blocks at an end of pages say the first page does not show them.
fn skips_first(node: &Node) -> bool {
    node.attr(attr_key(&Name::new(STORY_SKIP_FIRST))) == Some(&AttrValue::Bool(true))
}

/// What stands at the head and the foot of every page, for whoever reads the document as prose: the
/// blocks, and the line, each as far from the sheet's edge as it is drawn.
fn ends(doc: &ed_api::model::Document, sheet: &Geometry) -> Vec<ed_api::Ended> {
    use ed_api::inline::{Align, BlockStyle, Passage, Stretch};
    let root = doc.root();
    let mut found = Vec::new();
    for head in [true, false] {
        for (node, first_only) in [(story(doc, head), false), (first_story(doc, head), true)] {
            let Some(node) = node else { continue };
            let edge = length(&node, STORY_EDGE, 0, MARGIN).unwrap_or(EDGE);
            let skip_first = skips_first(&node);
            let what = ed_api::Stands::Blocks(node);
            found.push(ed_api::Ended { head, edge, skip_first, first_only, what });
        }
        let (name, align) = if head { (HEADER, HEADER_ALIGN) } else { (FOOTER, FOOTER_ALIGN) };
        let Some(AttrValue::Str(template)) = root.attr(attr_key(&Name::new(name))) else {
            continue;
        };
        let text: String = template.chars().filter(|c| !c.is_control()).take(LONGEST).collect();
        if text.is_empty() {
            continue;
        }
        let align = match root.attr(attr_key(&Name::new(align))) {
            Some(AttrValue::Str(word)) if &**word == "start" => Align::Start,
            Some(AttrValue::Str(word)) if &**word == "end" => Align::End,
            _ => Align::Center,
        };
        // The line reads as its own words do — Arabic from the right on any sheet — and stands at
        // the side of the sheet it was put at.
        let words = text.replace("{pages}", "").replace("{page}", "");
        let rtl = words.chars().find_map(ed_api::inline::strong).unwrap_or(sheet.rtl);
        let align = match align {
            Align::Start if rtl != sheet.rtl => Align::End,
            Align::End if rtl != sheet.rtl => Align::Start,
            align => align,
        };
        let look = TextStyle { size: FURNITURE, ..TextStyle::default() };
        // The line stands in the middle of its margin.
        let margin = if head { sheet.top } else { sheet.bottom };
        let edge = Au(margin.0.saturating_sub(FURNITURE.0).div_euclid(2).max(0));
        let passage = Passage {
            block: BlockStyle { align, ..BlockStyle::default() },
            rtl,
            room: sheet.body().inline,
            look: look.clone(),
            label: None,
            list: None,
            title: None,
            carried: None,
            set: None,
            marks: Vec::new(),
            text: vec![Stretch { text: Arc::from(text), look, link: None, change: None }],
        };
        found.push(ed_api::Ended {
            head,
            edge,
            skip_first: false,
            first_only: false,
            what: ed_api::Stands::Line(Box::new(passage)),
        });
    }
    found
}

/// The room the blocks at the head and at the foot need: from the sheet's edge to their far side, and
/// a little more before the text.
fn story_room(sheet: &Sheet<'_>) -> (Au, Au) {
    // Every page has the same room for its text: as much as the larger of the two takes, the
    // blocks of every page and those of the first, and also where the first page shows none.
    let needs = |head: bool| {
        let all = [story(sheet.doc, head), first_story(sheet.doc, head)];
        let takes = |node: &Arc<Node>| {
            laid_story(sheet, node).map(|(fragment, edge)| edge.plus(fragment.size.block).plus(STORY_GAP))
        };
        all.iter().flatten().filter_map(takes).max().unwrap_or(Au::ZERO)
    };
    (needs(true), needs(false))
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

/// The sheet a document that says nothing of its own is on in a question's answer: A4, an inch round.
pub const A4: Geometry = Geometry {
    width: Au::points(595),
    height: Au::points(842),
    top: Au::points(72),
    bottom: Au::points(72),
    start: Au::points(72),
    end: Au::points(72),
    rtl: false,
};

pub(crate) const LENGTHS: [&str; 6] =
    [PAGE_WIDTH, PAGE_HEIGHT, MARGIN_TOP, MARGIN_BOTTOM, MARGIN_START, MARGIN_END];
/// The smallest and largest side of a sheet, and the largest margin, a command sets.
pub(crate) const SIDE: (i64, i64) = (72 * 64, 5000 * 64);
pub(crate) const MARGIN: i64 = 2000 * 64;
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

/// How many columns a document says its text is set in and the room between two, whatever is
/// stored; `None` where it says one column or nothing.
pub fn columns(root: &Node) -> Option<(usize, Au)> {
    let count = match root.attr(attr_key(&Name::new(COLUMNS))) {
        Some(AttrValue::Int(count)) => usize::try_from((*count).clamp(1, MOST_COLUMNS)).ok()?,
        _ => return None,
    };
    let gap = length(root, COLUMN_GAP, 0, MARGIN).unwrap_or(GAP);
    (count > 1).then_some((count, gap))
}

/// The sheet a document asks for; what it does not say is as on the sheet it is given.
pub(crate) fn sheet(root: &Node, otherwise: Geometry) -> Geometry {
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

/// The blocks at the head and the foot of pages: two kinds, and the commands that make them and take
/// them away.
fn stories(r: &mut Registrar<'_>) -> Result<(), RegisterError> {
    // The blocks at the head and the foot of pages: children of the document outside its flow.
    let stories = [Name::new(PAGE_HEAD), Name::new(PAGE_FOOT)];
    for name in &stories {
        let children = vec![Name::new(paragraph::BLOCK)];
        r.node(NodeSpec {
            name: name.clone(),
            content: Content::Blocks { children, min: 1 },
            groups: vec![Name::new(paragraph::BLOCK)],
        })?;
        r.layout(name, Model::Flow(Flow::default()))?;
    }
    r.attr(AttrSpec {
        name: Name::new(STORY_EDGE),
        value: ValueType::Int,
        on: Scope::Only(stories.to_vec()),
    })?;
    for name in [STORY_SKIP_FIRST, STORY_FIRST] {
        r.attr(AttrSpec {
            name: Name::new(name),
            value: ValueType::Bool,
            on: Scope::Only(stories.to_vec()),
        })?;
    }
    for (command, head) in [(SET_PAGE_HEAD, true), (SET_PAGE_FOOT, false)] {
        r.command(&Name::new(command), move |tx, args| {
            let skip = match args.get(STORY_SKIP_FIRST) {
                None => None,
                Some(AttrValue::Null | AttrValue::Bool(false)) => Some(None),
                Some(AttrValue::Bool(true)) => Some(Some(AttrValue::Bool(true))),
                Some(_) => return Err(CommandError::BadArg(Arc::from(STORY_SKIP_FIRST))),
            };
            let edge = match args.get(STORY_EDGE) {
                None => None,
                Some(AttrValue::Null) => Some(None),
                Some(AttrValue::Int(edge)) if (0..=MARGIN).contains(edge) => {
                    Some(Some(AttrValue::Int(*edge)))
                }
                Some(_) => return Err(CommandError::BadArg(Arc::from(STORY_EDGE))),
            };
            let Some(node) = story_of(tx.doc(), head, first(args)?) else {
                return Ok(Applied::NotApplicable);
            };
            let mut changed = false;
            for (name, value) in [(STORY_SKIP_FIRST, skip), (STORY_EDGE, edge)] {
                let key = attr_key(&Name::new(name));
                if let Some(value) = value.filter(|value| node.attr(key) != value.as_ref()) {
                    tx.set_attr(node.id(), key, value)?;
                    changed = true;
                }
            }
            Ok(if changed { Applied::Yes } else { Applied::NotApplicable })
        })?;
    }
    for (command, head) in [(REMOVE_PAGE_HEAD, true), (REMOVE_PAGE_FOOT, false)] {
        r.command(&Name::new(command), move |tx, args| {
            let Some(node) = story_of(tx.doc(), head, first(args)?) else {
                return Ok(Applied::NotApplicable);
            };
            tx.delete_node(node.id())?;
            Ok(Applied::Yes)
        })?;
    }
    // A new one holds one paragraph, with `text` in it if there is some, and says from the start that it
    // is not shown: it is never part of the flow.
    let plain = kind_id(&Name::new(paragraph::NODE));
    for (command, name) in [(ADD_PAGE_HEAD, PAGE_HEAD), (ADD_PAGE_FOOT, PAGE_FOOT)] {
        let (kind, head) = (kind_id(&Name::new(name)), name == PAGE_HEAD);
        r.command(&Name::new(command), move |tx, args| {
            let text = match args.get("text") {
                None | Some(AttrValue::Null) => None,
                Some(AttrValue::Str(text))
                    if text.len() <= LONGEST && !text.chars().any(char::is_control) =>
                {
                    Some(Arc::clone(text)).filter(|text| !text.is_empty())
                }
                Some(_) => return Err(CommandError::BadArg(Arc::from("text"))),
            };
            let first = first(args)?;
            if story_of(tx.doc(), head, first).is_some() {
                return Ok(Applied::NotApplicable);
            }
            let root = tx.doc().root().id();
            let made = tx.insert_node(kind, NodePos::FirstIn(root))?;
            tx.set_attr(made, attr_key(&Name::new(ed_api::HIDDEN)), Some(AttrValue::Bool(true)))?;
            if first {
                tx.set_attr(made, attr_key(&Name::new(STORY_FIRST)), Some(AttrValue::Bool(true)))?;
            }
            let block = tx.insert_node(plain, NodePos::FirstIn(made))?;
            if let Some(text) = text {
                tx.insert_text(block, 0, &text, ed_api::model::TextProps::Inherit)?;
            }
            Ok(Applied::Yes)
        })?;
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Document;

pub fn plugin() -> Arc<dyn Plugin> {
    Arc::new(Document)
}

/// Set what a document says of its pages: any of their sides and margins, their columns, the
/// side they start at, and whether they end loosely; an argument of nothing takes a setting away.
fn set_page(tx: &mut ed_api::Tx<'_>, args: &Args) -> Result<Applied, CommandError> {
    let mut changes = Vec::new();
    for name in LENGTHS {
        let (least, most) = if name.starts_with("page") { SIDE } else { (0, MARGIN) };
        let value = match args.get(name) {
            None => continue,
            Some(AttrValue::Null) => None,
            Some(AttrValue::Int(value)) if (least..=most).contains(value) => Some(AttrValue::Int(*value)),
            Some(_) => return Err(CommandError::BadArg(Arc::from(name))),
        };
        changes.push((name, value));
    }
    for (name, least, most) in [(COLUMNS, 1, MOST_COLUMNS), (COLUMN_GAP, 0, MARGIN)] {
        let value = match args.get(name) {
            None => continue,
            // One column is what a document that says nothing has.
            Some(AttrValue::Null) => None,
            Some(AttrValue::Int(1)) if name == COLUMNS => None,
            Some(AttrValue::Int(value)) if (least..=most).contains(value) => Some(AttrValue::Int(*value)),
            Some(_) => return Err(CommandError::BadArg(Arc::from(name))),
        };
        changes.push((name, value));
    }
    match args.get(PAGE_ENDS) {
        None => {}
        Some(AttrValue::Null) => changes.push((PAGE_ENDS, None)),
        Some(AttrValue::Str(ends)) if &**ends == "loose" => {
            changes.push((PAGE_ENDS, Some(AttrValue::Str(Arc::clone(ends)))));
        }
        Some(_) => return Err(CommandError::BadArg(Arc::from(PAGE_ENDS))),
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
        // The sheet's sides and margins, and its numbers, are said by the document and by a block
        // of it that starts a section (ADR 0068).
        for name in LENGTHS.into_iter().chain([PAGE_NUMBER_START]) {
            r.attr(AttrSpec { name: Name::new(name), value: ValueType::Int, on: Scope::Everywhere })?;
        }
        for name in [PAGE_NUMBERS, PAGE_NUMBER_DIGITS, PAGE_NUMBER_TEXT] {
            r.attr(AttrSpec { name: Name::new(name), value: ValueType::Str, on: Scope::Everywhere })?;
        }
        r.attr(AttrSpec { name: Name::new(SECTION), value: ValueType::Bool, on: Scope::Everywhere })?;
        // The half split off a block that starts a section starts none.
        for name in settings().chain([SECTION]) {
            r.stays_at_split(&Name::new(name));
        }
        r.sections(sections::said);
        r.section_numbers(sections::prose);
        r.sets(sections::carried);
        r.command(&Name::new(SET_SECTION), sections::set)?;
        r.command(&Name::new(INSERT_SECTION), sections::insert)?;
        r.command(&Name::new(REMOVE_SECTION), sections::remove)?;
        r.answer(&Name::new(SECTIONS), sections::told)?;
        r.attr(AttrSpec { name: Name::new(PAGE_DIRECTION), value: ValueType::Str, on: on() })?;
        r.attr(AttrSpec { name: Name::new(PAGE_SHEETS), value: ValueType::Str, on: on() })?;
        r.attr(AttrSpec { name: Name::new(PAGE_ENDS), value: ValueType::Str, on: on() })?;
        r.loose_ends(|doc| {
            matches!(doc.root().attr(attr_key(&Name::new(PAGE_ENDS))), Some(AttrValue::Str(ends)) if &**ends == "loose")
        });
        r.sheet(|doc, otherwise| sheet(doc.root(), otherwise));
        for name in [COLUMNS, COLUMN_GAP] {
            r.attr(AttrSpec { name: Name::new(name), value: ValueType::Int, on: on() })?;
        }
        r.columns(|doc| columns(doc.root()));
        r.answer(&Name::new(ENDS), told)?;
        for name in [HEADER, FOOTER, HEADER_ALIGN, FOOTER_ALIGN] {
            r.attr(AttrSpec { name: Name::new(name), value: ValueType::Str, on: on() })?;
        }
        r.room(story_room);
        r.page_ends(ends);
        // The blocks at the head and the foot stand on every page as parts of the document: their text
        // is clicked and written in where it stands.
        r.stands(|sheet| [true, false].into_iter().filter_map(|head| stood_story(sheet, head)).collect());
        r.furniture(|sheet, list| {
            furnish(sheet, true, list);
            furnish(sheet, false, list);
            sections::furnish(sheet, list);
        });
        stories(r)?;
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
        r.command(&Name::new(SET_PAGE), set_page)?;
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
