//! Documents of this editor written out in the JSON the editor CLM used before stored its documents
//! as: what `ed-clm-import` reads, the other way round. The application's readers of that JSON —
//! of fields, clauses, blocks by their names, words and tables — go on reading it from this.
//!
//! What the old shape has no place for (comments, notes, suggestions as such, ticked lists, what
//! floats at the head and the foot of pages) is not written. Text is written as it stands: what an
//! open suggestion put in is there, and what one proposes to take out is there still.

mod floats;
mod flow;
mod table;
mod text;

use std::collections::BTreeMap;
use std::sync::Arc;

use ed_api::model::{AttrKey, AttrValue, Body, Child, Document, Node, NodeId, PropKey, Props};
use ed_api::{Name, attr_key, kind_id, prop_key};
use ed_product_clm::{clause, document, heading, image, list, paragraph, quote, rule};
use serde_json::{Map, Value, json};

use crate::flow::{Block, Listed};

/// What the picture of a page of a contract that is a PDF is named in the document, before the
/// page's number: as the import names it.
const PDF_PAGE: &str = "/pdf-page/";

/// One step of an indent in the old editor, in this editor's units: as the import counts it.
const INDENT: i64 = 24 * 64;

fn key(name: &str) -> AttrKey {
    attr_key(&Name::new(name))
}

/// The words a node says under a name.
fn said<'a>(node: &'a Node, name: &str) -> Option<&'a str> {
    match node.attr(key(name)) {
        Some(AttrValue::Str(text)) => Some(text),
        _ => None,
    }
}

/// The number a node says under a name.
fn count(node: &Node, name: &str) -> Option<i64> {
    match node.attr(key(name)) {
        Some(AttrValue::Int(number)) => Some(*number),
        _ => None,
    }
}

/// Whether a node says yes or no under a name.
fn flag(node: &Node, name: &str) -> Option<bool> {
    match node.attr(key(name)) {
        Some(AttrValue::Bool(on)) => Some(*on),
        _ => None,
    }
}

fn prop_named(name: &str, inherited: bool) -> PropKey {
    prop_key(&Name::new(name), inherited)
}

/// The words a character says under a name.
fn word<'a>(props: &'a Props, name: &str, inherited: bool) -> Option<&'a str> {
    match props.get(prop_named(name, inherited)) {
        Some(AttrValue::Str(text)) => Some(text),
        _ => None,
    }
}

/// The number a character says under a name.
fn number(props: &Props, name: &str, inherited: bool) -> Option<i64> {
    match props.get(prop_named(name, inherited)) {
        Some(AttrValue::Int(number)) => Some(*number),
        _ => None,
    }
}

/// A length of this editor in the old editor's pixels, of which there are four to three points:
/// a whole number where it is one.
fn pixels(units: i64) -> Value {
    if units.rem_euclid(48) == 0 {
        return json!(units.div_euclid(48));
    }
    json!(exact(units) / 48.0)
}

/// A whole number as one with a fraction, for shares and lengths no longer than a page.
fn exact(units: i64) -> f64 {
    #[allow(clippy::cast_precision_loss, reason = "a length on a page")]
    let exact = units as f64;
    exact
}

/// A colour as the old editor wrote one: red, green and blue.
fn colour(rgba: i64) -> String {
    format!("#{:06x}", (rgba >> 8) & 0xFF_FFFF)
}

/// The direction of the first letter that has one: as the import reads it.
fn reads_rtl(text: &str) -> Option<bool> {
    text.chars().find_map(|c| {
        let code = u32::from(c);
        let rtl = matches!(code, 0x0590..=0x08FF | 0xFB1D..=0xFDFF | 0xFE70..=0xFEFF);
        (rtl || c.is_alphabetic()).then_some(rtl)
    })
}

/// Where blocks stand: in the flow of the pages, in a table's cell, or at the head or foot of pages.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    Page,
    Cell,
    Story,
}

/// Something that floats from a block: the block, and what its character says.
struct Floating {
    block: NodeId,
    props: Props,
}

/// Where a page's picture lies on the sheet: its corner, across and down, and its sides.
type Lies = (i64, i64, i64, i64);

/// The document being written out, and what is found on the way that is written elsewhere than
/// where it stands.
struct Walk<'a> {
    doc: &'a Document,
    /// The pages start at the right.
    rtl: bool,
    /// How many clauses were written so far.
    clauses: usize,
    /// The fields that float, in reading order.
    fields: Vec<Floating>,
    /// The pictures that float, in reading order.
    pictures: Vec<Floating>,
    /// The blocks that are pages of a contract that is a PDF: each page's number and where its
    /// picture lies.
    pages: BTreeMap<NodeId, (u64, Lies)>,
}

impl Walk<'_> {
    /// The blocks a node holds, each written out, with what the blocks around it are grouped by.
    fn blocks(&mut self, holder: &Node, place: Place) -> Vec<Block> {
        let Body::Blocks(children) = holder.body() else {
            return Vec::new();
        };
        let stories = [kind_id(&Name::new(document::PAGE_HEAD)), kind_id(&Name::new(document::PAGE_FOOT))];
        let title = kind_id(&Name::new(clause::TITLE));
        let mut found = Vec::new();
        let top = holder.id() == self.doc.root().id();
        for child in children.iter().map(Child::node).filter(|child| child.is_live()) {
            if stories.contains(&child.kind()) {
                continue;
            }
            let first = found.len();
            let hidden = ed_api::is_hidden(child);
            match child.body() {
                // A clause's title that is not shown is its clause's title still.
                Body::Inline(_) if !hidden || child.kind() == title => found.push(self.words(child, place)),
                // A table says the clause it stands in: it is written in that clause's body.
                Body::Grid(grid) if !hidden => {
                    let of = clause::clause_of(child).cloned();
                    match self.language_rows(child, grid) {
                        Some(rows) => found.extend(rows.into_iter().map(|row| Block::whole(row, of.clone()))),
                        None => found.push(Block::whole(self.table(child, grid), of)),
                    }
                }
                Body::Blocks(_) if !hidden => found.extend(self.blocks(child, place)),
                _ => {}
            }
            if let Some(block) = found.get_mut(first).filter(|_| top && !self.pages.contains_key(&child.id()))
            {
                starts_page(child, &mut block.json);
            }
        }
        found
    }

    /// A block of text: a paragraph, a title, a clause's title, a line across the page, or a page
    /// of a contract that is a PDF.
    fn words(&mut self, node: &Arc<Node>, place: Place) -> Block {
        let content = self.inline(node, place);
        let member = clause::clause_of(node).cloned();
        if let Some((number, _)) = self.pages.get(&node.id()) {
            return Block::whole(json!({ "type": "pdfPage", "attrs": { "number": number } }), member);
        }
        if rule::is_rule(node) && content.is_empty() {
            return Block::whole(json!({ "type": "horizontalRule" }), member);
        }
        let titles = node.kind() == kind_id(&Name::new(clause::TITLE));
        let level = (node.kind() == kind_id(&Name::new(heading::NODE)))
            .then(|| count(node, heading::LEVEL).unwrap_or(1).clamp(1, heading::LEVELS));
        let mut json = Map::new();
        let kind = match (titles, level) {
            (true, _) => "clauseTitle",
            (false, Some(_)) => "heading",
            (false, None) => "paragraph",
        };
        json.insert("type".to_owned(), json!(kind));
        let mut attrs = if titles { Map::new() } else { Self::settings(node, &content, level, place) };
        for (field, name) in
            [("edSpaceBefore", paragraph::SPACE_BEFORE), ("edSpaceAfter", paragraph::SPACE_AFTER)]
        {
            if let Some(value) = count(node, name) {
                attrs.insert(field.to_owned(), json!(value));
            }
        }
        if !attrs.is_empty() {
            json.insert("attrs".to_owned(), Value::Object(attrs));
        }
        if !content.is_empty() {
            json.insert("content".to_owned(), Value::Array(content));
        }
        let listed = said(node, list::LIST).filter(|_| !titles).map(|kind| Listed {
            ordered: kind != list::BULLET && kind != list::CHECK,
            level: count(node, list::LEVEL).unwrap_or(0).clamp(0, list::DEEPEST),
            start: count(node, list::START),
        });
        Block {
            json: Value::Object(json),
            clause: member,
            title: titles.then(|| self.clause(node)),
            quote: quote::is_quote(node),
            list: listed,
            indent: count(node, paragraph::INDENT_START).unwrap_or(0),
            whole: false,
        }
    }

    /// What a paragraph or a title says of itself besides its text, as the old editor said it: the
    /// name the application knows it by, where its lines start and stand, how tall they are.
    fn settings(node: &Node, content: &[Value], level: Option<i64>, place: Place) -> Map<String, Value> {
        let mut attrs = Map::new();
        // A block nobody named is known by its own id, as it is wherever a block is asked for.
        let name = said(node, paragraph::REF).map_or_else(|| node.id().to_string(), str::to_owned);
        attrs.insert("id".to_owned(), json!(name));
        if let Some(level) = level {
            attrs.insert("level".to_owned(), json!(level));
        }
        let dir = said(node, paragraph::DIRECTION).filter(|dir| matches!(*dir, "ltr" | "rtl"));
        attrs.insert("dir".to_owned(), json!(dir));
        // A line here has a start and an end; in the old editor it had the edges of the page.
        let mut all = String::new();
        text::gather(content, &mut all);
        let rtl = dir.map_or_else(|| reads_rtl(&all).unwrap_or(false), |dir| dir == "rtl");
        let align = match said(node, paragraph::ALIGN) {
            Some("center") => Some("center"),
            Some("justify") => Some("justify"),
            Some("end") => Some(if rtl { "left" } else { "right" }),
            _ => None,
        };
        attrs.insert("textAlign".to_owned(), json!(align));
        // The height of its lines, where it is not what the old style sheet gave such a block.
        let usual = match (level, place) {
            (Some(1), _) => Some(1200),
            (Some(2), _) => Some(1400),
            (Some(3), _) => Some(1556),
            (Some(4), _) => Some(1429),
            (Some(_), _) | (None, Place::Page) => Some(1714),
            (None, Place::Cell) => Some(1500),
            (None, Place::Story) => None,
        };
        let share = count(node, paragraph::LINE_OF_SIZE);
        if let Some(share) = share.filter(|share| Some(*share) != usual) {
            attrs.insert("lineHeight".to_owned(), json!(exact(share) / 1000.0));
        }
        attrs
    }

    /// What a clause says of itself, read from its title: what the import read, and what it kept
    /// for the application as it was.
    fn clause(&mut self, title: &Node) -> Map<String, Value> {
        self.clauses = self.clauses.saturating_add(1);
        let mut attrs = Map::new();
        let mut put = |name: &str, value: Value| attrs.insert(name.to_owned(), value);
        put("id", json!(said(title, clause::CLAUSE)));
        put("order", json!(self.clauses));
        put("groupId", json!(said(title, clause::GROUP)));
        put("activeVariantId", json!(said(title, clause::VARIANT)));
        put("ordered", json!(flag(title, clause::NUMBERED) != Some(false)));
        put("optional", json!(flag(title, clause::OPTIONAL) == Some(true)));
        put("optionalValue", json!(flag(title, clause::ACCEPTED)));
        put("isTitleHidden", json!(ed_api::is_hidden(title)));
        put("variants", json!([]));
        put("explanation", Value::Null);
        let kept = said(title, clause::DATA).and_then(|data| serde_json::from_str::<Value>(data).ok());
        if let Some(Value::Object(kept)) = kept {
            for (name, mut value) in kept {
                // Each wording was also kept as this editor takes one: no part of the old shape.
                for wording in value.as_array_mut().into_iter().flatten().filter(|_| name == "variants") {
                    if let Some(wording) = wording.as_object_mut().filter(|w| w.contains_key("bodyContent")) {
                        wording.remove("html");
                    }
                }
                put(&name, value);
            }
        }
        attrs
    }

    /// The sheet as the old document said it: its sides and margins in pixels.
    fn sheet(&self) -> Option<Value> {
        let root = self.doc.root();
        let (left, right) = if self.rtl {
            (document::MARGIN_END, document::MARGIN_START)
        } else {
            (document::MARGIN_START, document::MARGIN_END)
        };
        let mut layout = Map::new();
        let sides = (count(root, document::PAGE_WIDTH), count(root, document::PAGE_HEIGHT));
        if let (Some(wide), Some(tall)) = sides {
            layout
                .insert("orientation".to_owned(), json!(if wide > tall { "landscape" } else { "portrait" }));
        }
        for (name, side) in [("width", sides.0), ("height", sides.1)] {
            if let Some(side) = side {
                layout.insert(name.to_owned(), pixels(side));
            }
        }
        let mut margins = Map::new();
        for (name, attr) in [
            ("top", document::MARGIN_TOP),
            ("bottom", document::MARGIN_BOTTOM),
            ("left", left),
            ("right", right),
        ] {
            if let Some(margin) = count(root, attr) {
                margins.insert(name.to_owned(), pixels(margin));
            }
        }
        if !margins.is_empty() {
            layout.insert("margins".to_owned(), Value::Object(margins));
        }
        (!layout.is_empty()).then_some(Value::Object(layout))
    }

    /// Blocks set at the head or the foot of pages, as Word's were kept: the blocks, how far from
    /// the sheet's edge they stand, and whether the first page leaves them out.
    fn story(&mut self, holder: &Arc<Node>) -> Value {
        let holder = Arc::clone(holder);
        let mut story = Map::new();
        story.insert("content".to_owned(), Value::Array(flow::grouped(self.blocks(&holder, Place::Story))));
        if let Some(edge) = count(&holder, document::STORY_EDGE) {
            story.insert("distance".to_owned(), pixels(edge));
        }
        if flag(&holder, document::STORY_SKIP_FIRST) == Some(true) {
            story.insert("edSkipFirst".to_owned(), json!(true));
        }
        // What floats from the sheet's corner there, as a letterhead does, with where it stands.
        let mut images = Vec::new();
        let Body::Blocks(children) = holder.body() else { return Value::Object(story) };
        for block in children.iter().map(Child::node).filter(|block| block.is_live()) {
            let Body::Inline(runs) = block.body() else { continue };
            for props in runs.iter().filter(|run| run.is_live()).map(ed_api::model::TextRun::props) {
                let on = |name: &str| props.get(prop_named(name, false)) == Some(&AttrValue::Bool(true));
                let (Some(x), Some(y)) = (number(props, image::X, false), number(props, image::Y, false))
                else {
                    continue;
                };
                if word(props, image::IMAGE, false).is_some() && on(image::PAGE) {
                    let mut one = text::picture(props);
                    one.extend([
                        ("x".to_owned(), pixels(x)),
                        ("y".to_owned(), pixels(y)),
                        ("page".to_owned(), json!(true)),
                    ]);
                    one.insert("behind".to_owned(), json!(on(image::BEHIND)));
                    images.push(Value::Object(one));
                }
            }
        }
        if !images.is_empty() {
            story.insert("images".to_owned(), Value::Array(images));
        }
        Value::Object(story)
    }

    /// Every other set of blocks at an end of pages than the document's own for every page: its
    /// end, its pages, and the section it is of, counted among those `edSection` starts (ADR 0081).
    fn other_stories(&mut self) -> Vec<Value> {
        let Body::Blocks(children) = self.doc.root().body() else { return Vec::new() };
        let starts: Vec<NodeId> = children
            .iter()
            .map(Child::node)
            .filter(|child| {
                child.is_live() && !ed_api::is_hidden(child) && flag(child, document::SECTION) == Some(true)
            })
            .map(|child| child.id())
            .collect();
        let sections = std::iter::once(None)
            .chain(starts.into_iter().map(Some).enumerate().map(|(at, id)| id.map(|id| (at, id))));
        let sections: Vec<_> = sections.collect();
        let mut found = Vec::new();
        for (end, head) in [("head", true), ("foot", false)] {
            for section in &sections {
                for (pages, which) in [
                    ("every", document::Which::Every),
                    ("first", document::Which::First),
                    ("even", document::Which::Even),
                ] {
                    if section.is_none() && which == document::Which::Every {
                        continue;
                    }
                    let Some(holder) = document::own_story(self.doc, head, which, section.map(|(_, id)| id))
                    else {
                        continue;
                    };
                    let Value::Object(mut story) = self.story(&holder) else { continue };
                    story.insert("end".to_owned(), json!(end));
                    story.insert("pages".to_owned(), json!(pages));
                    if let Some((at, _)) = section {
                        story.insert("section".to_owned(), json!(at));
                    }
                    found.push(Value::Object(story));
                }
            }
        }
        found
    }
}

/// Where a block of the document itself starts a page, as only this editor says it: `edPageBreak`,
/// and `edSection` with the settings of the section it starts (ADR 0068), in this editor's names.
fn starts_page(node: &Node, json: &mut Value) {
    let mut attrs = Map::new();
    if flag(node, paragraph::PAGE_BREAK) == Some(true) {
        attrs.insert("edPageBreak".to_owned(), json!(true));
    }
    if flag(node, document::SECTION) == Some(true) {
        let mut section = Map::new();
        for name in document::settings() {
            match node.attr(key(name)) {
                Some(AttrValue::Int(value)) => section.insert(name.to_owned(), json!(value)),
                Some(AttrValue::Str(words)) => section.insert(name.to_owned(), json!(&**words)),
                _ => None,
            };
        }
        attrs.insert("edSection".to_owned(), Value::Object(section));
    }
    if let (false, Some(json)) = (attrs.is_empty(), json.as_object_mut()) {
        let Value::Object(own) = json.entry("attrs").or_insert_with(|| Value::Object(Map::new())) else {
            return;
        };
        own.extend(attrs);
    }
}

/// A document written out as the old editor stored one: the `{"type":"doc",…}` object. Where
/// something floats, the document is laid out to find the page it stands on, by letters of a
/// usual width; [`export_in`] takes the fonts it is set in.
pub fn export(doc: &Document) -> Value {
    export_in(doc, None)
}

/// As [`export`], with the fonts the document is set in: what floats is said to stand on the page
/// its block stands on in those fonts.
pub fn export_in(doc: &Document, fonts: Option<&Arc<ed_api::inline::Fonts>>) -> Value {
    let root = Arc::clone(doc.root());
    let rtl = said(&root, document::PAGE_DIRECTION) == Some("rtl");
    let mut walk =
        Walk { doc, rtl, clauses: 0, fields: Vec::new(), pictures: Vec::new(), pages: BTreeMap::new() };
    let content = flow::grouped(walk.blocks(&root, Place::Page));
    let mut attrs = Map::new();
    attrs.insert("dir".to_owned(), json!(if rtl { "rtl" } else { "ltr" }));
    // The pages of a contract that is a PDF are the file's: their sheet is said another way.
    if let Some(layout) = walk.sheet().filter(|_| walk.pages.is_empty()) {
        attrs.insert("pageLayout".to_owned(), layout);
    }
    for (name, head) in [("wordPageHeader", true), ("wordPageFooter", false)] {
        if let Some(holder) = document::story(doc, head) {
            attrs.insert(name.to_owned(), walk.story(&holder));
        }
    }
    let others = walk.other_stories();
    if !others.is_empty() {
        attrs.insert("edPageEnds".to_owned(), Value::Array(others));
    }
    if document::even_pages(doc) {
        attrs.insert("edEvenPages".to_owned(), json!(true));
    }
    floats::write(&walk, fonts, &mut attrs);
    json!({ "type": "doc", "attrs": attrs, "content": content })
}
