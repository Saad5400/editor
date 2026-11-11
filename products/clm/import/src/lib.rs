//! Documents of the editor CLM used before, in the JSON its documents were stored as, made into
//! documents of this one. What this editor has no like of is left out and counted, never guessed at.

use std::collections::BTreeMap;
use std::sync::Arc;

use ed_api::base::{ActorId, Au, ElemId};
use ed_api::model::{
    Anchor, AttrValue, Axis, Document, NodeId, NodePos, Op, Props, Shape, Side, TextProps, cell_child_id,
    cell_id,
};
use ed_api::{Name, Registry, attr_key, kind_id, prop_key};
use ed_product_clm::{FOUNDER, document, heading, image, list, marks, paragraph, plugins, table};
use serde_json::Value;

/// Why nothing was made.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum ImportError {
    /// The text is not JSON, or not a document of the old editor.
    NotADocument,
    /// The document is too large for one actor's ids.
    TooLarge,
    /// An operation the importer wrote was refused: a fault of the importer.
    Refused(String),
}

/// What became of the old document.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Report {
    /// How many blocks of text were made.
    pub blocks: usize,
    /// The kinds of node and of mark that were left out, each with how often it was met.
    pub left_out: BTreeMap<String, usize>,
}

/// One step of an indent in the old editor: two rem, at sixteen pixels a rem.
const INDENT: Au = Au::points(24);

struct Writer {
    doc: Document,
    actor: ActorId,
    counter: u64,
    report: Report,
}

/// Where the next block goes.
#[derive(Clone, Copy)]
struct Place {
    holder: NodeId,
    after: Option<NodeId>,
}

/// What a block of text is given besides its text.
#[derive(Clone, Default)]
struct Setting {
    attrs: Vec<(&'static str, AttrValue)>,
}

fn word(text: &str) -> AttrValue {
    AttrValue::Str(Arc::from(text))
}

fn length(au: Au) -> AttrValue {
    AttrValue::Int(i64::from(au.0))
}

/// The direction of the first letter that has one.
fn reads_rtl(text: &str) -> Option<bool> {
    text.chars().find_map(|c| {
        let code = u32::from(c);
        let rtl = matches!(code, 0x0590..=0x08FF | 0xFB1D..=0xFDFF | 0xFE70..=0xFEFF);
        (rtl || c.is_alphabetic()).then_some(rtl)
    })
}

/// A CSS colour as red, green, blue and opacity: `#rgb`, `#rrggbb` or `rgb(r, g, b)`.
fn color(css: &str) -> Option<i64> {
    let css = css.trim();
    let rgb = |red: u32, green: u32, blue: u32| i64::from(red << 24 | green << 16 | blue << 8 | 0xFF);
    if let Some(hex) = css.strip_prefix('#') {
        let digits: Option<Vec<u32>> = hex.chars().map(|c| c.to_digit(16)).collect();
        return match digits?.as_slice() {
            [r, g, b] => Some(rgb(r.saturating_mul(17), g.saturating_mul(17), b.saturating_mul(17))),
            [r1, r2, g1, g2, b1, b2] => Some(rgb(
                r1.saturating_mul(16).saturating_add(*r2),
                g1.saturating_mul(16).saturating_add(*g2),
                b1.saturating_mul(16).saturating_add(*b2),
            )),
            _ => None,
        };
    }
    let inside = css.strip_prefix("rgb(")?.strip_suffix(')')?;
    let parts: Option<Vec<u32>> = inside.split(',').map(|part| part.trim().parse::<u32>().ok()).collect();
    match parts?.as_slice() {
        [r, g, b] if *r < 256 && *g < 256 && *b < 256 => Some(rgb(*r, *g, *b)),
        _ => None,
    }
}

/// A CSS length in points or pixels as a length of this editor.
fn css_length(css: &str) -> Option<Au> {
    let css = css.trim();
    let (number, per_point) = match (css.strip_suffix("pt"), css.strip_suffix("px")) {
        (Some(number), _) => (number, 64.0),
        (_, Some(number)) => (number, 48.0),
        _ => return None,
    };
    let value: f64 = number.trim().parse().ok()?;
    let units = (value * per_point).round();
    #[allow(clippy::cast_possible_truncation, reason = "checked to be within a length just before")]
    let length = Au(units as i32);
    (units.is_finite() && (64.0..=256_000.0).contains(&units)).then_some(length)
}

/// A number of pixels, as the old editor stored the sides of pictures, as a length.
fn pixels(value: Option<&Value>) -> Option<Au> {
    let pixels = value
        .and_then(|value| value.as_f64().or_else(|| value.as_str()?.trim_end_matches("px").parse().ok()))?;
    css_length(&format!("{pixels}px"))
}

impl Writer {
    fn fresh(&mut self, n: u64) -> Result<ElemId, ImportError> {
        let first = ElemId::new(self.actor, self.counter).map_err(|_| ImportError::TooLarge)?;
        self.counter = self.counter.checked_add(n).ok_or(ImportError::TooLarge)?;
        ElemId::new(self.actor, self.counter).map_err(|_| ImportError::TooLarge)?;
        Ok(first)
    }

    fn apply(&mut self, op: &Op) -> Result<(), ImportError> {
        self.doc = self.doc.apply(op).map_err(|fail| ImportError::Refused(format!("{fail:?}: {op:?}")))?.0;
        Ok(())
    }

    fn left_out(&mut self, what: &str) {
        let count = self.report.left_out.entry(what.to_owned()).or_default();
        *count = count.saturating_add(1);
    }

    fn set(&mut self, node: NodeId, name: &str, value: AttrValue) -> Result<(), ImportError> {
        let op = self.fresh(1)?;
        self.apply(&Op::SetAttr { op, node, key: attr_key(&Name::new(name)), value: Some(value) })
    }

    /// A new block of text of a kind, with its settings; the place moves on to after it.
    fn block(&mut self, place: &mut Place, kind: &str, setting: &Setting) -> Result<NodeId, ImportError> {
        let id = self.fresh(1)?;
        let pos = place.after.map_or(NodePos::FirstIn(place.holder), NodePos::After);
        self.apply(&Op::InsertNode { id, kind: kind_id(&Name::new(kind)), shape: Shape::Inline, pos })?;
        place.after = Some(id);
        for (name, value) in &setting.attrs {
            self.set(id, name, value.clone())?;
        }
        self.report.blocks = self.report.blocks.saturating_add(1);
        Ok(id)
    }

    /// The look the marks of a stretch of text stand for.
    fn look(&mut self, marks: Option<&Value>) -> Props {
        let mut changes = Vec::new();
        let mut put =
            |name: &str, value: AttrValue| changes.push((prop_key(&Name::new(name), true), Some(value)));
        for mark in marks.and_then(Value::as_array).map_or(&[][..], Vec::as_slice) {
            let attrs = mark.get("attrs");
            let text = |name: &str| attrs.and_then(|attrs| attrs.get(name)).and_then(Value::as_str);
            match mark.get("type").and_then(Value::as_str).unwrap_or("") {
                "bold" => put(marks::BOLD, AttrValue::Bool(true)),
                "italic" => put(marks::ITALIC, AttrValue::Bool(true)),
                "underline" => put(marks::UNDERLINE, AttrValue::Bool(true)),
                "strike" => put(marks::STRIKE, AttrValue::Bool(true)),
                "link" => match text("href") {
                    Some(href)
                        if href.starts_with("http://")
                            || href.starts_with("https://")
                            || href.starts_with("mailto:") =>
                    {
                        put(marks::LINK, word(href));
                    }
                    _ => self.left_out("mark link (an address that leads nowhere)"),
                },
                "highlight" => match text("color").and_then(color) {
                    Some(found) => put(marks::HIGHLIGHT, AttrValue::Int(found)),
                    None => put(marks::HIGHLIGHT, AttrValue::Int(0xFFF2_00FF)),
                },
                "textStyle" => {
                    if let Some(found) = text("color").and_then(color) {
                        put(marks::COLOR, AttrValue::Int(found));
                    }
                    if let Some(found) = text("backgroundColor").and_then(color) {
                        put(marks::HIGHLIGHT, AttrValue::Int(found));
                    }
                    if let Some(size) = text("fontSize").and_then(css_length) {
                        put(marks::SIZE, length(size));
                    }
                    let family = text("fontFamily").and_then(|families| families.split(',').next());
                    let family = family.map(|family| family.trim().trim_matches(['"', '\'']).to_lowercase());
                    if let Some(family) = family.filter(|family| !family.is_empty()) {
                        put(marks::FONT, word(&family));
                    }
                }
                other => self.left_out(&format!("mark {other}")),
            }
        }
        Props::default().with(&changes)
    }

    /// The text and pictures of a block, written into it.
    fn inline(&mut self, node: NodeId, content: Option<&Value>) -> Result<(), ImportError> {
        let mut at = Anchor::Start(node);
        for child in content.and_then(Value::as_array).map_or(&[][..], Vec::as_slice) {
            let kind = child.get("type").and_then(Value::as_str).unwrap_or("");
            let (text, props) = match kind {
                "text" => {
                    let text = child.get("text").and_then(Value::as_str).unwrap_or("");
                    let shown: String = text.chars().filter(|c| !c.is_control() || *c == '\t').collect();
                    (shown, self.look(child.get("marks")))
                }
                "hardBreak" => ("\n".to_owned(), Props::default()),
                "image" => match self.picture(child) {
                    Some(props) => (image::OBJECT.to_string(), props),
                    None => continue,
                },
                other => {
                    self.left_out(&format!("node {other}"));
                    continue;
                }
            };
            let chars = u64::try_from(text.chars().count()).map_err(|_| ImportError::TooLarge)?;
            let Some(last) = chars.checked_sub(1) else {
                continue;
            };
            let id0 = self.fresh(chars)?;
            self.apply(&Op::InsertText { id0, at, text: Arc::from(text), props: TextProps::Set(props) })?;
            at = Anchor::Elem(id0.offset(last).map_err(|_| ImportError::TooLarge)?, Side::After);
        }
        Ok(())
    }

    /// The properties of a picture's character, if the picture can be fetched and has a size.
    fn picture(&mut self, node: &Value) -> Option<Props> {
        let attrs = node.get("attrs")?;
        let src = attrs.get("src").and_then(Value::as_str).unwrap_or("");
        let web = src.starts_with("https://") || src.starts_with("http://");
        let own = src.starts_with('/') && !src.starts_with("//") && src.len() > 1;
        if !(web || own) || src.chars().any(|c| c.is_control() || c.is_whitespace()) {
            self.left_out("node image (an address no picture can be fetched from)");
            return None;
        }
        let side = |name: &str| pixels(attrs.get(name)).unwrap_or(Au::points(150));
        let key = |name: &str| prop_key(&Name::new(name), false);
        Some(Props::default().with(&[
            (key(image::IMAGE), Some(word(src))),
            (key(image::WIDTH), Some(length(side("width")))),
            (key(image::HEIGHT), Some(length(side("height")))),
        ]))
    }

    /// What a paragraph or a title carries besides its text: where its lines stand and start.
    fn settings(node: &Value, setting: &mut Setting) {
        let attrs = node.get("attrs");
        let text = |name: &str| attrs.and_then(|attrs| attrs.get(name)).and_then(Value::as_str);
        let dir = text("dir").filter(|dir| matches!(*dir, "ltr" | "rtl"));
        if let Some(dir) = dir {
            setting.attrs.push((paragraph::DIRECTION, word(dir)));
        }
        // Left and right in the old editor are edges of the page; here a line has a start and an end.
        let mut all = String::new();
        gather(node, &mut all);
        let rtl = dir.map_or_else(|| reads_rtl(&all).unwrap_or(false), |dir| dir == "rtl");
        let align = match text("textAlign") {
            Some("center") => Some("center"),
            Some("justify") => Some("justify"),
            Some("left") => Some(if rtl { "end" } else { "start" }),
            Some("right") => Some(if rtl { "start" } else { "end" }),
            _ => None,
        };
        if let Some(align) = align.filter(|align| *align != "start") {
            setting.attrs.push((paragraph::ALIGN, word(align)));
        }
        let steps = attrs.and_then(|attrs| attrs.get("indent")).and_then(Value::as_u64).unwrap_or(0).min(20);
        if steps > 0 {
            let more = INDENT.times(u32::try_from(steps).unwrap_or(0));
            let now = setting.attrs.iter().position(|(name, _)| *name == paragraph::INDENT_START);
            let before = now.map(|at| setting.attrs.swap_remove(at)).and_then(|(_, value)| match value {
                AttrValue::Int(units) => i32::try_from(units).ok().map(Au),
                _ => None,
            });
            setting.attrs.push((paragraph::INDENT_START, length(before.unwrap_or(Au::ZERO).plus(more))));
        }
    }

    /// The blocks of a list of old nodes, written one after another from `place`.
    fn blocks(
        &mut self,
        place: &mut Place,
        content: Option<&Value>,
        base: &Setting,
    ) -> Result<(), ImportError> {
        for node in content.and_then(Value::as_array).map_or(&[][..], Vec::as_slice) {
            let kind = node.get("type").and_then(Value::as_str).unwrap_or("");
            match kind {
                "paragraph" | "heading" => {
                    let mut setting = base.clone();
                    Self::settings(node, &mut setting);
                    let level =
                        node.get("attrs").and_then(|attrs| attrs.get("level")).and_then(Value::as_i64);
                    let title = (kind == "heading").then(|| level.unwrap_or(1).clamp(1, heading::LEVELS));
                    if let Some(level) = title {
                        setting.attrs.push((heading::LEVEL, AttrValue::Int(level)));
                    }
                    let kind = if title.is_some() { heading::NODE } else { paragraph::NODE };
                    let id = self.block(place, kind, &setting)?;
                    self.inline(id, node.get("content"))?;
                }
                "bulletList" | "orderedList" => self.list(place, node, 0, base)?,
                "table" => self.table(place, node)?,
                "image" => {
                    let id = self.block(place, paragraph::NODE, base)?;
                    self.inline(id, Some(&Value::Array(vec![node.clone()])))?;
                }
                "blockquote" => {
                    let mut inner = base.clone();
                    inner.attrs.push((paragraph::INDENT_START, length(INDENT)));
                    self.blocks(place, node.get("content"), &inner)?;
                }
                "codeBlock" => {
                    let id = self.block(place, paragraph::NODE, base)?;
                    self.inline(id, node.get("content"))?;
                }
                other => {
                    // What is inside a node this editor has no like of is kept as far as it is blocks.
                    self.left_out(&format!("node {other}"));
                    self.blocks(place, node.get("content"), base)?;
                }
            }
        }
        Ok(())
    }

    /// The items of a list, each a block of its own carrying the kind of list and how deep it is.
    fn list(
        &mut self,
        place: &mut Place,
        node: &Value,
        depth: i64,
        base: &Setting,
    ) -> Result<(), ImportError> {
        let ordered = node.get("type").and_then(Value::as_str) == Some("orderedList");
        let start = node.get("attrs").and_then(|attrs| attrs.get("start")).and_then(Value::as_i64);
        let mut first_item = true;
        for item in node.get("content").and_then(Value::as_array).map_or(&[][..], Vec::as_slice) {
            let mut first_block = true;
            for child in item.get("content").and_then(Value::as_array).map_or(&[][..], Vec::as_slice) {
                let kind = child.get("type").and_then(Value::as_str).unwrap_or("");
                if matches!(kind, "bulletList" | "orderedList") {
                    self.list(place, child, depth.saturating_add(1).min(list::DEEPEST), base)?;
                    continue;
                }
                let mut setting = base.clone();
                if first_block {
                    setting
                        .attrs
                        .push((list::LIST, word(if ordered { list::DECIMAL } else { list::BULLET })));
                    if depth > 0 {
                        setting.attrs.push((list::LEVEL, AttrValue::Int(depth)));
                    }
                    // A list starts counting where it says, or at one; its later items count on.
                    if first_item && ordered {
                        setting.attrs.push((list::START, AttrValue::Int(start.unwrap_or(1).max(1))));
                    }
                } else {
                    // A second paragraph of an item stands under the first, without a label.
                    let steps = u32::try_from(depth.saturating_add(1)).unwrap_or(1);
                    setting.attrs.push((paragraph::INDENT_START, length(list::STEP.times(steps))));
                }
                self.blocks(place, Some(&Value::Array(vec![child.clone()])), &setting)?;
                first_block = false;
            }
            first_item = false;
        }
        Ok(())
    }

    fn table(&mut self, place: &mut Place, node: &Value) -> Result<(), ImportError> {
        let rows: Vec<&Value> =
            node.get("content").and_then(Value::as_array).map_or(Vec::new(), |rows| rows.iter().collect());
        let cells = |row: &Value| row.get("content").and_then(Value::as_array).map_or(0, Vec::len);
        let cols = rows.iter().map(|row| cells(row)).max().unwrap_or(0);
        if rows.is_empty() || cols == 0 {
            self.left_out("node table (without cells)");
            return Ok(());
        }
        let grid = self.fresh(1)?;
        let pos = place.after.map_or(NodePos::FirstIn(place.holder), NodePos::After);
        let shape = Shape::Grid {
            cell: kind_id(&Name::new(table::CELL)),
            child: kind_id(&Name::new(paragraph::NODE)),
        };
        self.apply(&Op::InsertNode { id: grid, kind: kind_id(&Name::new(table::NODE)), shape, pos })?;
        place.after = Some(grid);
        let mut lines: [Vec<ElemId>; 2] = [Vec::new(), Vec::new()];
        for (axis, count, into) in [(Axis::Row, rows.len(), 0), (Axis::Col, cols, 1)] {
            let mut after = None;
            for _ in 0..count {
                let id = self.fresh(1)?;
                self.apply(&Op::InsertLine { axis, id, grid, after })?;
                after = Some(id);
                if let Some(lines) = lines.get_mut(into) {
                    lines.push(id);
                }
            }
        }
        let [row_ids, col_ids] = lines;
        for (row, row_id) in rows.iter().zip(&row_ids) {
            let old = row.get("content").and_then(Value::as_array).map_or(&[][..], Vec::as_slice);
            for (at, col_id) in col_ids.iter().enumerate() {
                self.apply(&Op::Materialise { grid, row: *row_id, col: *col_id })?;
                let Some(cell) = old.get(at) else {
                    continue;
                };
                let spans =
                    |name: &str| cell.get("attrs").and_then(|attrs| attrs.get(name)).and_then(Value::as_u64);
                if spans("colspan").unwrap_or(1) > 1 || spans("rowspan").unwrap_or(1) > 1 {
                    self.left_out("merged cells (each is written as one cell)");
                }
                // The cell's first block is there already; what the old cell held is written after it
                // and the empty block taken away.
                let holder = cell_id(grid, *row_id, *col_id);
                let first = cell_child_id(grid, *row_id, *col_id);
                let mut inside = Place { holder, after: Some(first) };
                let before = self.report.blocks;
                self.blocks(&mut inside, cell.get("content"), &Setting::default())?;
                if self.report.blocks > before {
                    let mut elems = ed_api::base::IdRangeSet::new();
                    elems.insert_id(first);
                    let op = self.fresh(1)?;
                    self.apply(&Op::Delete { op, elems })?;
                }
            }
        }
        Ok(())
    }
}

/// All the text under a node, for telling which way it reads.
fn gather(node: &Value, into: &mut String) {
    if let Some(text) = node.get("text").and_then(Value::as_str) {
        into.push_str(text);
    }
    for child in node.get("content").and_then(Value::as_array).map_or(&[][..], Vec::as_slice) {
        gather(child, into);
    }
}

/// The registry of the product's plugins, to check what was made against.
pub fn registry() -> Option<Registry> {
    Registry::build(&plugins()).ok()
}

/// Make a document of this editor from the JSON of a document of the old one.
pub fn import(json: &str) -> Result<(Document, Report), ImportError> {
    let old: Value = serde_json::from_str(json).map_err(|_| ImportError::NotADocument)?;
    if old.get("type").and_then(Value::as_str) != Some("doc") {
        return Err(ImportError::NotADocument);
    }
    let actor = ActorId::new(FOUNDER);
    let root = ElemId::new(actor, 1).map_err(|_| ImportError::TooLarge)?;
    let doc = Document::new(root, kind_id(&Name::new(document::NODE)));
    let mut writer = Writer { doc, actor, counter: 2, report: Report::default() };
    let mut place = Place { holder: root, after: None };
    writer.blocks(&mut place, old.get("content"), &Setting::default())?;
    // A document always has a block to write in.
    if place.after.is_none() {
        writer.block(&mut place, paragraph::NODE, &Setting::default())?;
    }
    if old.get("attrs").is_some_and(|attrs| attrs.get("pageLayout").is_some_and(|layout| !layout.is_null())) {
        writer.left_out("the page layout of the document");
    }
    Ok((writer.doc, writer.report))
}
