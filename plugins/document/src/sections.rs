//! Sections: stretches of the document whose pages are of another size, side, margins or numbers
//! than the document's own (ADR 0068).

use std::sync::Arc;

use ed_api::base::Au;
use ed_api::display::List;
use ed_api::inline::{Base, Digits, Fonts, TextStyle, one_line};
use ed_api::layout::{Geometry, Section, Sheet};
use ed_api::model::{AttrValue, Body, Document, Node, NodeId};
use ed_api::{Applied, Args, CommandError, Name, Tx, attr_key};

use crate::{LENGTHS, MARGIN, SIDE, sheet};

/// On a block of the document itself: a section starts there, on a new page.
pub const SECTION: &str = "section";
/// Where a section's pages show their number: `head-start`, `head-center`, `head-end`,
/// `foot-start`, `foot-center`, `foot-end`, or `none`.
pub const PAGE_NUMBERS: &str = "page-numbers";
/// The number a section's first page shows; without it the numbers go on from the page before.
pub const PAGE_NUMBER_START: &str = "page-number-start";
/// How the numbers are written: `latin`, `arabic`, `roman` or `roman-upper`.
pub const PAGE_NUMBER_DIGITS: &str = "page-number-digits";
/// The words a number is shown in, `{page}` standing for it and `{pages}` for how many pages there are.
pub const PAGE_NUMBER_TEXT: &str = "page-number-text";
/// Set settings of the whole document, or (`from`, `until`) of the pages from one block to another.
pub const SET_SECTION: &str = "set-section";
/// A section break before the block the caret is in, or where it stands in a paragraph.
pub const INSERT_SECTION: &str = "insert-section";
/// Take the section break at a block (`id`) away.
pub const REMOVE_SECTION: &str = "remove-section";
/// A question: each section, the document's own first.
pub const SECTIONS: &str = "sections";

/// The settings of numbers a section says.
pub const NUMBERS: [&str; 4] = [PAGE_NUMBERS, PAGE_NUMBER_START, PAGE_NUMBER_DIGITS, PAGE_NUMBER_TEXT];
const PLACES: [&str; 7] =
    ["none", "head-start", "head-center", "head-end", "foot-start", "foot-center", "foot-end"];
const DIGITS: [&str; 4] = ["latin", "arabic", "roman", "roman-upper"];
const LONGEST_TEXT: usize = 100;
const MOST_START: i64 = 100_000;
/// The size of a page's number.
const NUMBER_SIZE: Au = Au::points(10);

/// Every setting a section may say.
pub fn settings() -> impl Iterator<Item = &'static str> {
    LENGTHS.into_iter().chain(NUMBERS)
}

pub(crate) fn starts(node: &Node) -> bool {
    node.attr(attr_key(&Name::new(SECTION))) == Some(&AttrValue::Bool(true))
}

/// The blocks of the document itself, in order.
fn blocks(doc: &Document) -> Vec<Arc<Node>> {
    let Body::Blocks(children) = doc.root().body() else {
        return Vec::new();
    };
    children
        .iter()
        .map(ed_api::model::Child::node)
        .filter(|child| child.is_live() && !ed_api::is_hidden(child))
        .cloned()
        .collect()
}

/// The sections' starts, for the layout: each block that starts one, its sheet and first number.
pub(crate) fn said(doc: &Document, own: Geometry) -> Vec<Section> {
    let root = doc.root();
    let first = |node: &Node| match node.attr(attr_key(&Name::new(PAGE_NUMBER_START))) {
        Some(AttrValue::Int(start)) => usize::try_from((*start).clamp(0, MOST_START)).ok(),
        _ => None,
    };
    let mut found = vec![Section { node: root.id(), geometry: own, first_number: first(root) }];
    for block in blocks(doc).iter().filter(|block| starts(block)) {
        found.push(Section { node: block.id(), geometry: sheet(block, own), first_number: first(block) });
    }
    found
}

/// What a section says of a setting, or the document where it says nothing.
fn setting(doc: &Document, section: Option<NodeId>, name: &str) -> Option<AttrValue> {
    let key = attr_key(&Name::new(name));
    let own = section.and_then(|id| doc.node(id)).and_then(|node| node.attr(key).cloned());
    own.or_else(|| doc.root().attr(key).cloned())
}

fn word(doc: &Document, section: Option<NodeId>, name: &str) -> Option<Arc<str>> {
    match setting(doc, section, name) {
        Some(AttrValue::Str(word)) => Some(word),
        _ => None,
    }
}

/// How a section's numbers are written.
pub fn digits(doc: &Document, section: Option<NodeId>) -> Digits {
    match word(doc, section, PAGE_NUMBER_DIGITS).as_deref() {
        Some("arabic") => Digits::Arabic,
        Some("roman") => Digits::Roman,
        Some("roman-upper") => Digits::RomanUpper,
        _ => Digits::Latin,
    }
}

/// Draw a page's number where its section shows them.
pub(crate) fn furnish(sheet: &Sheet<'_>, list: &mut List) {
    let Some(place) = word(sheet.doc, sheet.section, PAGE_NUMBERS).filter(|place| &**place != "none") else {
        return;
    };
    let Some((end, align)) = place.split_once('-') else { return };
    let template = word(sheet.doc, sheet.section, PAGE_NUMBER_TEXT).unwrap_or_else(|| Arc::from("{page}"));
    let digits = digits(sheet.doc, sheet.section);
    let numbers = ed_api::inline::PageNumbers { number: sheet.shown, pages: sheet.pages, digits };
    let text: String =
        numbers.written(&template).chars().filter(|c| !c.is_control()).take(LONGEST_TEXT).collect();
    let look = TextStyle { size: NUMBER_SIZE, ..TextStyle::default() };
    let line = one_line(&text, &look, Base::Auto, sheet.resources.get::<Fonts>());
    let Some(row) = line.rows.first() else { return };
    let geometry = sheet.geometry;
    let (margin, top) = if end == "head" {
        (geometry.top, Au::ZERO)
    } else {
        (geometry.bottom, geometry.height.minus(geometry.bottom))
    };
    let y = Au(top.0.saturating_add(margin.0.saturating_sub(row.height.0).div_euclid(2)));
    let slack = geometry.body().inline.0.saturating_sub(row.line.width.0);
    let from_start = match align {
        "start" => 0,
        "end" => slack,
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

/// A setting a command gives, checked: `None` takes it away.
fn value(given: &AttrValue, name: &str) -> Result<Option<AttrValue>, CommandError> {
    let bad = || CommandError::BadArg(Arc::from(name));
    let fine = match (name, given) {
        (_, AttrValue::Null) => None,
        (PAGE_NUMBER_START, AttrValue::Int(start)) if (0..=MOST_START).contains(start) => Some(given.clone()),
        (PAGE_NUMBERS, AttrValue::Str(place)) if PLACES.contains(&&**place) => Some(given.clone()),
        (PAGE_NUMBER_DIGITS, AttrValue::Str(digits)) if DIGITS.contains(&&**digits) => Some(given.clone()),
        (PAGE_NUMBER_TEXT, AttrValue::Str(text))
            if text.chars().count() <= LONGEST_TEXT && !text.chars().any(char::is_control) =>
        {
            Some(given.clone())
        }
        (PAGE_NUMBERS | PAGE_NUMBER_DIGITS | PAGE_NUMBER_TEXT | PAGE_NUMBER_START, _) => return Err(bad()),
        (_, AttrValue::Int(length)) => {
            let (least, most) = if name.starts_with("page") { SIDE } else { (0, MARGIN) };
            if !(least..=most).contains(length) {
                return Err(bad());
            }
            Some(given.clone())
        }
        _ => return Err(bad()),
    };
    Ok(fine)
}

/// The block of the document itself a node stands in.
fn top(doc: &Document, node: NodeId) -> Option<NodeId> {
    let root = doc.root().id();
    let mut at = node;
    while let Some(parent) = doc.parent_of(at) {
        if parent == root {
            return Some(at);
        }
        at = parent;
    }
    None
}

fn node_arg(doc: &Document, args: &Args, name: &str) -> Result<Option<NodeId>, CommandError> {
    match args.get(name) {
        None | Some(AttrValue::Null) => Ok(None),
        Some(AttrValue::Str(id)) => {
            let found = id.parse::<NodeId>().ok().and_then(|id| top(doc, id));
            let shown = found.filter(|id| doc.node(*id).is_some_and(|node| !ed_api::is_hidden(&node)));
            shown.map(Some).ok_or_else(|| CommandError::BadArg(Arc::from(name)))
        }
        Some(_) => Err(CommandError::BadArg(Arc::from(name))),
    }
}

/// Make a block start a section that says what the section it was in said, but its first number.
fn open_at(tx: &mut Tx<'_>, block: NodeId) -> Result<(), CommandError> {
    let Some(node) = tx.doc().node(block) else { return Ok(()) };
    if starts(&node) {
        return Ok(());
    }
    let order = blocks(tx.doc());
    let at = order.iter().position(|found| found.id() == block).unwrap_or(0);
    let was = order.iter().take(at).rev().find(|found| starts(found)).cloned();
    tx.set_attr(block, attr_key(&Name::new(SECTION)), Some(AttrValue::Bool(true)))?;
    if let Some(was) = was {
        for name in settings().filter(|name| *name != PAGE_NUMBER_START) {
            let key = attr_key(&Name::new(name));
            if let Some(value) = was.attr(key) {
                tx.set_attr(block, key, Some(value.clone()))?;
            }
        }
    }
    Ok(())
}

/// The blocks at the ends of pages a section has of its own.
fn own_ends(doc: &Document, block: NodeId) -> Vec<NodeId> {
    let kinds = [crate::PAGE_HEAD, crate::PAGE_FOOT].map(|name| ed_api::kind_id(&Name::new(name)));
    let of = AttrValue::Str(Arc::from(block.to_string()));
    let Body::Blocks(children) = doc.root().body() else { return Vec::new() };
    children
        .iter()
        .map(ed_api::model::Child::node)
        .filter(|child| child.is_live() && kinds.contains(&child.kind()))
        .filter(|child| child.attr(attr_key(&Name::new(crate::STORY_SECTION))) == Some(&of))
        .map(|child| child.id())
        .collect()
}

/// Take settings away from a section; one left saying nothing, and with no ends of its own, is no
/// section.
fn forget(tx: &mut Tx<'_>, block: &Node, names: &[&str]) -> Result<(), CommandError> {
    for name in names {
        let key = attr_key(&Name::new(name));
        if block.attr(key).is_some() {
            tx.set_attr(block.id(), key, None)?;
        }
    }
    let now = tx.doc().node(block.id());
    let says = now.is_some_and(|now| settings().any(|name| now.attr(attr_key(&Name::new(name))).is_some()));
    if !says && own_ends(tx.doc(), block.id()).is_empty() {
        tx.set_attr(block.id(), attr_key(&Name::new(SECTION)), None)?;
    }
    Ok(())
}

/// `set-section`.
pub(crate) fn set(tx: &mut Tx<'_>, args: &Args) -> Result<Applied, CommandError> {
    let mut changes: Vec<(&str, Option<AttrValue>)> = Vec::new();
    for name in settings() {
        if let Some(given) = args.get(name) {
            changes.push((name, value(given, name)?));
        }
    }
    let from = node_arg(tx.doc(), args, "from")?;
    let until = node_arg(tx.doc(), args, "until")?;
    if changes.is_empty() {
        return Ok(Applied::NotApplicable);
    }
    let names: Vec<&str> = changes.iter().map(|(name, _)| *name).collect();
    let Some(from) = from else {
        let root = tx.doc().root().id();
        for (name, given) in &changes {
            tx.set_attr(root, attr_key(&Name::new(name)), given.clone())?;
        }
        for block in blocks(tx.doc()).iter().filter(|block| starts(block)) {
            forget(tx, block, &names)?;
        }
        return Ok(Applied::Yes);
    };
    let order: Vec<NodeId> = blocks(tx.doc()).iter().map(|block| block.id()).collect();
    let index = |id: NodeId| order.iter().position(|found| *found == id);
    let (Some(first), last) = (index(from), until.map(index)) else {
        return Err(CommandError::BadArg(Arc::from("from")));
    };
    let last = match last {
        None => order.len(),
        Some(Some(last)) if last > first => last,
        Some(_) => return Err(CommandError::BadArg(Arc::from("until"))),
    };
    // What is in force where the stretch ends stays so from there on.
    if let Some(end) = order.get(last) {
        open_at(tx, *end)?;
    }
    open_at(tx, from)?;
    for block in order.iter().take(last).skip(first) {
        let Some(node) = tx.doc().node(*block).filter(|node| starts(node)) else { continue };
        for (name, given) in &changes {
            let first_only = *name == PAGE_NUMBER_START && *block != from;
            if !first_only {
                tx.set_attr(node.id(), attr_key(&Name::new(name)), given.clone())?;
            }
        }
    }
    Ok(Applied::Yes)
}

/// `insert-section`.
pub(crate) fn insert(tx: &mut Tx<'_>, _: &Args) -> Result<Applied, CommandError> {
    let Some((node, offset)) = tx.head() else { return Ok(Applied::NotApplicable) };
    let Some(block) = top(tx.doc(), node) else { return Ok(Applied::NotApplicable) };
    let length = tx.doc().text_len(node);
    let starting = if node == block && offset > 0 && length.is_some() {
        let made = tx.split(node, offset)?;
        tx.place_caret(made, 0)?;
        made
    } else {
        block
    };
    if tx.doc().node(starting).is_some_and(|found| starts(&found)) {
        return Ok(Applied::NotApplicable);
    }
    open_at(tx, starting)?;
    Ok(Applied::Yes)
}

/// `remove-section`.
pub(crate) fn remove(tx: &mut Tx<'_>, args: &Args) -> Result<Applied, CommandError> {
    let Some(block) = node_arg(tx.doc(), args, "id")? else {
        return Err(CommandError::BadArg(Arc::from("id")));
    };
    let Some(node) = tx.doc().node(block).filter(|node| starts(node)) else {
        return Ok(Applied::NotApplicable);
    };
    // Its own ends go with it: the pages show the section's before it.
    for own in own_ends(tx.doc(), block) {
        tx.delete_node(own)?;
    }
    let all: Vec<&str> = settings().collect();
    forget(tx, &node, &all)?;
    tx.set_attr(block, attr_key(&Name::new(SECTION)), None)?;
    Ok(Applied::Yes)
}

/// The answer to `SECTIONS`: for each section, the document's own first, the block it starts at
/// (`id`, none for the document's own), its settings as they stand, and what it says itself
/// (`own`, the names joined by `,`).
pub(crate) fn told(doc: &Document, _: &Args) -> Vec<ed_api::Told> {
    let own = sheet(doc.root(), crate::A4);
    let mut found = Vec::new();
    let breaks = blocks(doc).into_iter().filter(|block| starts(block)).map(|block| Some(block.id()));
    let starts_of = std::iter::once(None).chain(breaks);
    for section in starts_of {
        let node = section.and_then(|id| doc.node(id));
        let geometry = node.as_ref().map_or(own, |node| sheet(node, own));
        let mut said = Args::new();
        if let Some(id) = section {
            said = said.with("id", AttrValue::Str(Arc::from(id.to_string())));
        }
        for (name, length) in LENGTHS.into_iter().zip([
            geometry.width,
            geometry.height,
            geometry.top,
            geometry.bottom,
            geometry.start,
            geometry.end,
        ]) {
            said = said.with(name, AttrValue::Int(i64::from(length.0)));
        }
        for name in [PAGE_NUMBERS, PAGE_NUMBER_DIGITS, PAGE_NUMBER_TEXT] {
            if let Some(value) = setting(doc, section, name) {
                said = said.with(name, value);
            }
        }
        let holder = node.clone().unwrap_or_else(|| Arc::clone(doc.root()));
        if let Some(start) = holder.attr(attr_key(&Name::new(PAGE_NUMBER_START))) {
            said = said.with(PAGE_NUMBER_START, start.clone());
        }
        if section.is_none() && crate::even_pages(doc) {
            said = said.with(crate::EVEN_PAGES, AttrValue::Bool(true));
        }
        let says: Vec<&str> =
            settings().filter(|name| holder.attr(attr_key(&Name::new(name))).is_some()).collect();
        said = said.with("own", AttrValue::Str(Arc::from(says.join(","))));
        found.push(ed_api::Told { object: false, said, at: None, of: section });
    }
    found
}

/// Where a section's pages show their numbers, for whoever reads the document as prose.
pub(crate) fn prose(
    doc: &Document,
    section: Option<NodeId>,
    sheet: &Geometry,
) -> Option<ed_api::inline::SectionNumbers> {
    use ed_api::inline::{Align, BlockStyle, Passage, Stretch};
    let place = word(doc, section, PAGE_NUMBERS).filter(|place| &**place != "none")?;
    let (end, align) = place.split_once('-')?;
    let template = word(doc, section, PAGE_NUMBER_TEXT).unwrap_or_else(|| Arc::from("{page}"));
    let text: String = template.chars().filter(|c| !c.is_control()).take(LONGEST_TEXT).collect();
    let words = text.replace("{pages}", "").replace("{page}", "");
    let rtl = words.chars().find_map(ed_api::inline::strong).unwrap_or(sheet.rtl);
    // Start and end are the sheet's sides; the line's own run may go the other way.
    let align = match (align, rtl == sheet.rtl) {
        ("start", true) | ("end", false) => Align::Start,
        ("end", true) | ("start", false) => Align::End,
        _ => Align::Center,
    };
    let look = TextStyle { size: NUMBER_SIZE, ..TextStyle::default() };
    let line = Passage {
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
        text: vec![Stretch { text: Arc::from(text), look, link: None, change: None, foot: None }],
    };
    Some(ed_api::inline::SectionNumbers {
        head: end == "head",
        line: Box::new(line),
        digits: digits(doc, section),
    })
}

/// Whether a setting of a section may have this value, as a command checks it.
pub fn admits(name: &str, given: &AttrValue) -> bool {
    let named = name == SECTION && *given == AttrValue::Bool(true);
    named || (settings().any(|known| known == name) && matches!(value(given, name), Ok(Some(_))))
}

/// What a block that starts a section says, written for a clipboard: `name=value` joined by `;`,
/// `%`, `;` and `=` in words written as `%25`, `%3B` and `%3D`.
pub(crate) fn carried(node: &Node) -> Option<String> {
    if !starts(node) {
        return None;
    }
    let mut said = vec![format!("{SECTION}=1")];
    for name in settings() {
        match node.attr(attr_key(&Name::new(name))) {
            Some(AttrValue::Int(value)) => said.push(format!("{name}={value}")),
            Some(AttrValue::Str(words)) => {
                let safe = words.replace('%', "%25").replace(';', "%3B").replace('=', "%3D");
                said.push(format!("{name}={safe}"));
            }
            _ => {}
        }
    }
    Some(said.join(";"))
}
