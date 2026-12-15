//! Documents of the editor CLM used before, in the JSON its documents were stored as, made into
//! documents of this one. What this editor has no like of is left out and counted, never guessed at.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use ed_api::base::{ActorId, Au, ElemId};
use ed_api::model::{
    Anchor, AttrValue, Axis, Document, NodeId, NodePos, Op, Props, Shape, Side, TextProps, cell_child_id,
    cell_id,
};
use ed_api::{Name, Registry, attr_key, kind_id, prop_key};
use ed_product_clm::{
    FOUNDER, clause, document, field, heading, image, languages, list, marks, paragraph, plugins, quote,
    rule, table,
};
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
    /// How many fields were made.
    pub fields: usize,
    /// How many clauses were made.
    pub clauses: usize,
    /// How many of the fields float: they are set from the first block of the document, as far from its
    /// corner as the old ones stood from the corner of their page.
    pub floating: usize,
    /// The kinds of node and of mark that were left out, each with how often it was met.
    pub left_out: BTreeMap<String, usize>,
    /// How many rows the old editor had split off a tall cell were put back under their row.
    pub joined_rows: usize,
}

/// What the picture of a page of a contract that is a PDF is named in the document, before the page's
/// number. The program that hosts the editor says where that picture is had from.
pub const PDF_PAGE: &str = "/pdf-page/";
/// The sheet such a contract is set on where it says none: A4. Fields stand at shares of it.
const PDF_SHEET: (Au, Au) = (Au::points(595), Au::points(842));

/// Whether a field in the text says, in the old editor's older shape, that it stands over the page:
/// `display: block` and a place.
fn stood_over(node: &Value) -> bool {
    let said = |name: &str| node.get("attrs").and_then(|attrs| attrs.get(name));
    said("display").and_then(Value::as_str) == Some("block")
        && said("x").is_some_and(Value::is_number)
        && said("y").is_some_and(Value::is_number)
}

/// The sheet a contract that is a PDF says its pages are, in points — `pdfSheet: { width, height }`
/// among the document's own attributes, which the application writes from what it keeps about the
/// file's pages, for the old editor's JSON never held it — or A4. One sheet for all its pages.
fn pdf_sheet(old: &Value) -> (Au, Au) {
    let said = old.get("attrs").and_then(|attrs| attrs.get("pdfSheet"));
    let side = |name: &str| {
        let points = said?.get(name)?.as_f64().filter(|points| (72.0..=4000.0).contains(points))?;
        #[allow(
            clippy::cast_possible_truncation,
            reason = "a length checked to be between 72 and 4000 points"
        )]
        let units = (points * 64.0).round() as i32;
        Some(Au(units))
    };
    side("width").zip(side("height")).unwrap_or(PDF_SHEET)
}

/// The sizes of a PDF contract's pages where they are not all one — `pdfSheets: [{ width,
/// height, rotation }, …]` among the document's attributes, a page each in their order, in points,
/// as the application keeps them about the file. A page turned a quarter is as wide as it was
/// tall. A page that says nothing, or what is no size, is as large as the sheet.
fn pdf_sheets(old: &Value) -> Vec<Option<(f64, f64)>> {
    let said = old.get("attrs").and_then(|attrs| attrs.get("pdfSheets")).and_then(Value::as_array);
    let size = |page: &Value| {
        let side = |name: &str| page.get(name)?.as_f64().filter(|points| (72.0..=4000.0).contains(points));
        let (wide, tall) = side("width").zip(side("height"))?;
        let turned = page.get("rotation").and_then(Value::as_f64).unwrap_or(0.0).rem_euclid(180.0);
        Some(if (turned - 90.0).abs() < 1.0 { (tall, wide) } else { (wide, tall) })
    };
    said.map_or_else(Vec::new, |pages| pages.iter().take(5000).map(size).collect())
}

/// Where something lies on the sheet: its corner, across and down, and its sides, in the
/// document's units.
type Lies = (i64, i64, i64, i64);

/// Where a page's picture lies on the sheet: as large as fits the sheet whole, in its own shape,
/// in the middle.
fn fitted(sheet: (Au, Au), page: Option<(f64, f64)>) -> Lies {
    let (wide, tall) = (f64::from(sheet.0.0), f64::from(sheet.1.0));
    let Some((across, down)) = page else {
        return (0, 0, i64::from(sheet.0.0), i64::from(sheet.1.0));
    };
    let by = (wide / across).min(tall / down);
    #[allow(clippy::cast_possible_truncation, reason = "lengths no larger than the sheet's sides")]
    let units = |length: f64| length.round() as i64;
    let (across, down) = (across * by, down * by);
    (units((wide - across) / 2.0), units((tall - down) / 2.0), units(across), units(down))
}

/// The old page, in its pixels: an A4 sheet, on its side where the document said so. Its pages
/// stood one under another with thirty pixels between, and what floated over them kept how far
/// it stood from the first page's corner — across, and down through every page and gap before it.
fn old_page(old: &Value) -> (f64, f64) {
    let layout = old.get("attrs").and_then(|attrs| attrs.get("pageLayout"));
    let lying =
        layout.and_then(|layout| layout.get("orientation")).and_then(Value::as_str) == Some("landscape");
    let usual = if lying { (1123.0, 794.0) } else { (794.0, 1123.0) };
    // A page the document said the size of was drawn as large as it said.
    let side = |name: &str, usual: f64| {
        let said = layout.and_then(|layout| layout.get(name)).and_then(Value::as_f64);
        said.filter(|pixels| (100.0..=5000.0).contains(pixels)).unwrap_or(usual)
    };
    (side("width", usual.0), side("height", usual.1))
}

/// What is counted for a thing that floated on a page where no block starts — one long
/// paragraph fills it —: nothing can float there, and it is set on the page before, as far down.
const OFF_ITS_PAGE: &str = "a thing that floated on a page where no block starts (set on the page before)";

/// Between two pages of the old editor, in its pixels.
const OLD_GAP: f64 = 30.0;

/// Where something that floated over the old pages stood: its page, counted from nought, and how
/// far across and down from that page's corner, in the document's units. What the old editor
/// wrote of it when the document was last sent — its page and its shares of it — comes first,
/// for it was measured on the pages themselves; else its place is counted through the pages.
fn stood_on(item: &Value, page: (f64, f64)) -> Option<(usize, i64, i64)> {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "held to what a page holds")]
    let units = |pixels: f64| (pixels.clamp(-4000.0, 4000.0) * 48.0).round() as i64;
    let settings = item.get("settings");
    let said = |name: &str| settings.and_then(|settings| settings.get(name)).and_then(Value::as_f64);
    let sent = settings.and_then(|settings| settings.get("page")).and_then(Value::as_u64);
    if let (Some(number), Some(across), Some(down)) = (sent, said("relativeXPct"), said("relativeYPct")) {
        let number = usize::try_from(number.saturating_sub(1)).unwrap_or(usize::MAX);
        return Some((
            number.min(5000),
            units(across.clamp(0.0, 1.0) * page.0),
            units(down.clamp(0.0, 1.0) * page.1),
        ));
    }
    let (x, y) = (item.get("x")?.as_f64()?, item.get("y")?.as_f64()?.max(0.0));
    let step = page.1 + OLD_GAP;
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a count of pages, held to 5000"
    )]
    let number = (y / step).floor().min(5000.0) as usize;
    #[allow(clippy::cast_precision_loss, reason = "a count of pages, held to 5000")]
    // What stood in the gap under a page stands at that page's foot.
    let down = (y - step * number as f64).min(page.1 - 1.0);
    Some((number, units(x), units(down)))
}

/// A block as it stands when the document is laid out: its page, counted from nought, and its
/// box on that page.
pub type Stands = (NodeId, usize, ed_api::display::Rect);

/// Where the blocks of text of a document stand when it is laid out, in fonts if any are given:
/// each with its page, counted from nought, and its box there, in the order they are read.
pub fn stands(doc: &Document, fonts: Option<&Arc<ed_api::inline::Fonts>>) -> Vec<Stands> {
    let Some(registry) = registry() else {
        return Vec::new();
    };
    let inch = Au::points(72);
    let sheet = ed_api::layout::Geometry {
        width: Au::points(595),
        height: Au::points(842),
        top: inch,
        bottom: inch,
        start: inch,
        end: inch,
        rtl: false,
    };
    let mut pages = ed_api::layout::Paginator::new(
        Arc::clone(registry.layouts()),
        ed_api::layout::Policy::default(),
        sheet,
    );
    if let Some(fonts) = fonts {
        pages.set_resources(ed_api::layout::Resources::new().with(Arc::clone(fonts)));
    }
    pages.update(doc);
    pages.run(usize::MAX);
    let blocks = ed_api::text_nodes(doc).into_iter();
    blocks.filter_map(|block| pages.frame(block).map(|(page, frame)| (block, page, frame))).collect()
}

/// One step of an indent in the old editor: two rem, at sixteen pixels a rem.
const INDENT: Au = Au::points(24);

struct Writer {
    doc: Document,
    actor: ActorId,
    counter: u64,
    report: Report,
    /// The names of the fields made so far.
    fields: BTreeSet<String>,
    /// The names of the clauses made so far.
    clauses: BTreeSet<String>,
    /// The clauses that may be left, by their names.
    optional: BTreeSet<String>,
    /// The names of blocks given so far.
    names: BTreeSet<String>,
    /// The pages start at the right: what the old document said, or what its tables and its words
    /// show (`page_rtl`).
    rtl: bool,
    /// How far under what stands before it the next block made stands, in the old editor's pixels:
    /// what its style sheet put between the two.
    gap: Option<f64>,
    /// The block made of each page of a contract that is a PDF, by the page's number.
    /// Each page of a PDF contract: its block, and where its picture lies on the sheet.
    pdf_pages: BTreeMap<u64, (NodeId, Lies)>,
    pdf_sheets: Vec<Option<(f64, f64)>>,
    /// Where the next thing that floats from a block is written: after the last that does.
    floated: BTreeMap<NodeId, Anchor>,
    /// The fonts the document is laid out in to find where its blocks stand, if any are at hand.
    fonts: Option<Arc<ed_api::inline::Fonts>>,
    /// The pictures that stood among the blocks in the old editor's older shape and float: what
    /// each said of itself.
    loose: Vec<Value>,
    /// The fields that stood in the text in the older shape and float.
    loose_fields: Vec<Value>,
    /// How large the pages of a contract that is a PDF are.
    pdf_sheet: (Au, Au),
    /// The last PDF page made was a section of its own size: the next starts one again.
    pdf_own_before: bool,
    /// While the blocks for the head or the foot of pages are written: the block made of each of the
    /// old paragraphs, by the number Word gave the paragraph.
    story: Option<BTreeMap<u64, NodeId>>,
    /// The blocks the sections start at, in order, as `edSection` says.
    sections: Vec<NodeId>,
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
    /// The look the block's text starts from, where the old block said one for all its text.
    text: Props,
    /// The size the old style sheet gave the block itself, in pixels, whatever its text said: no
    /// line of it was less tall than its share of this. Nothing where no style sheet is followed.
    strut: Option<f64>,
}

impl Setting {
    /// What the old editor's style sheet gave the text of a page where nothing else was said:
    /// fourteen pixels on lines of twenty-four.
    fn of_page() -> Self {
        Self {
            attrs: vec![(paragraph::LINE_OF_SIZE, AttrValue::Int(1714))],
            text: Props::default(),
            strut: Some(14.0),
        }
    }

    /// And the text of a table's cell: twelve pixels on lines of eighteen.
    fn in_cell() -> Self {
        Self {
            attrs: vec![(paragraph::LINE_OF_SIZE, AttrValue::Int(1500))],
            text: Props::default(),
            strut: Some(12.0),
        }
    }
}

/// A length of the old editor, in its pixels, in this editor's units: a pixel is three quarters
/// of a point.
fn units(pixels: f64) -> i64 {
    #[allow(clippy::cast_possible_truncation, reason = "a length on a page")]
    let units = (pixels * 48.0).round().clamp(0.0, 256_000.0) as i64;
    units
}

/// The room the old editor's style sheet left around a block, in pixels: above it and below it,
/// which fell together with a neighbour's into the larger of the two; `tight`, what follows stood
/// right under its lower room whatever it asked for itself; `lead` and `trail`, room that fell
/// together with nothing — a clause's own frame.
#[derive(Clone, Copy)]
struct Margins {
    top: f64,
    bottom: f64,
    tight: bool,
    lead: f64,
    trail: f64,
}

impl Margins {
    /// How far under a block with these margins the next one stood.
    fn above(self, next: Self) -> f64 {
        let fallen = if self.tight { self.bottom } else { self.bottom.max(next.top) };
        self.trail + fallen + next.lead
    }
}

/// The margins of an old node, by its kind.
fn margins(node: &Value) -> Margins {
    let plain = |top: f64, bottom: f64, tight: bool| Margins { top, bottom, tight, lead: 0.0, trail: 0.0 };
    match kind_of(node) {
        "heading" => {
            let level = node.get("attrs").and_then(|attrs| attrs.get("level")).and_then(Value::as_i64);
            match level.unwrap_or(1) {
                1 => plain(0.0, 24.0, false),
                2 => plain(32.0, 16.0, true),
                3 => plain(28.0, 8.0, true),
                4 => plain(20.0, 8.0, true),
                _ => plain(0.0, 0.0, false),
            }
        }
        "horizontalRule" => plain(40.0, 40.0, true),
        "table" | "tableRow" | "parallelRow" | "pdfPage" => plain(0.0, 0.0, false),
        "blockquote" => plain(18.67, 18.67, false),
        // A clause stood in a frame of its own: twelve pixels before its title, and under its
        // body sixteen, a line and its lower room.
        "clause" => Margins { top: 0.0, bottom: 12.0, tight: false, lead: 12.0, trail: 33.0 },
        _ => plain(16.0, 16.0, false),
    }
}

/// A title as the old style sheet showed it: of its level's size unless it said one, on lines of
/// its level's share, and not bold unless its text said so.
fn titled(node: &Value, level: i64, setting: &mut Setting) {
    let said =
        |name: &str| node.get("attrs").and_then(|attrs| attrs.get(name)).is_some_and(|said| !said.is_null());
    let (size, share) = match level {
        1 => (30.0, 1200),
        2 => (20.0, 1400),
        3 => (18.0, 1556),
        4 => (14.0, 1429),
        _ => (14.0, 1714),
    };
    let look = [(prop_key(&Name::new(marks::BOLD), true), Some(AttrValue::Bool(false)))];
    setting.text = setting.text.with(&look);
    if !said("lineHeight") {
        setting.attrs.retain(|(name, _)| *name != paragraph::LINE_OF_SIZE);
        setting.attrs.push((paragraph::LINE_OF_SIZE, AttrValue::Int(share)));
    }
    if setting.strut.is_some() {
        setting.strut = Some(size);
    }
}

fn word(text: &str) -> AttrValue {
    AttrValue::Str(Arc::from(text))
}

fn length(au: Au) -> AttrValue {
    AttrValue::Int(i64::from(au.0))
}

/// The side the first letter of an old node's text reads from, if any of it has one.
fn first(node: &Value) -> Option<bool> {
    if let Some(rtl) = node.get("text").and_then(Value::as_str).and_then(reads_rtl) {
        return Some(rtl);
    }
    node.get("content").and_then(Value::as_array)?.iter().find_map(first)
}

/// Whether the pages of an old document start at the right. The old editor kept that for some
/// documents only; the others were shown as the application's language reads, and their tables
/// said their own side. So: what the document says; else the side its tables say, where they
/// agree; else the side its first letter reads from.
fn page_rtl(old: &Value) -> bool {
    let said = |node: &Value| {
        let dir = node.get("attrs").and_then(|attrs| attrs.get("dir")).and_then(Value::as_str);
        dir.and_then(|dir| match dir {
            "rtl" => Some(true),
            "ltr" => Some(false),
            _ => None,
        })
    };
    if let Some(rtl) = said(old) {
        return rtl;
    }
    let blocks = old.get("content").and_then(Value::as_array).map_or(&[][..], Vec::as_slice);
    let tables: BTreeSet<bool> =
        blocks.iter().filter(|node| kind_of(node) == "table").filter_map(said).collect();
    if tables.len() == 1 {
        return tables.contains(&true);
    }
    first(old).unwrap_or(false)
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

/// The first font of a CSS list of families, as this editor names fonts: without quotes, in small
/// letters. `None` if the list names none.
fn first_family(families: &str) -> Option<String> {
    let family = families.split(',').next()?.trim().trim_matches(['"', '\'']).to_lowercase();
    (!family.is_empty()).then_some(family)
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

    /// A table made among blocks that say a clause is the clause's and says so, also where it
    /// stands last in it; in a clause that was left, the text in its cells is marked as left.
    fn of_clause(&mut self, grid: Option<NodeId>, base: &Setting) -> Result<(), ImportError> {
        let said =
            |name: &str| base.attrs.iter().find(|(key, _)| *key == name).map(|(_, value)| value.clone());
        let (Some(grid), Some(name)) = (grid, said(clause::CLAUSE)) else {
            return Ok(());
        };
        self.set(grid, clause::CLAUSE, name)?;
        if let Some(left) = said(clause::LEFT_OUT) {
            let cells = self.doc.node(grid).map(|table| ed_api::text_within(&table)).unwrap_or_default();
            for text in cells {
                self.set(text, clause::LEFT_OUT, left.clone())?;
            }
        }
        Ok(())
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
        // No line of the block is less tall than the block's own size asks for.
        let share = setting.attrs.iter().rev().find(|(name, _)| *name == paragraph::LINE_OF_SIZE);
        if let (Some(strut), Some((_, AttrValue::Int(share)))) = (setting.strut, share) {
            #[allow(clippy::cast_precision_loss, reason = "a small whole number")]
            let least = strut * (*share as f64) / 1000.0;
            self.set(id, paragraph::LINE_LEAST, AttrValue::Int(units(least)))?;
            // Its text is of the block's size where it says none of its own.
            self.set(id, paragraph::TEXT_SIZE, AttrValue::Int(units(strut)))?;
        }
        // The room the old style sheet left above the block; a kind that has room of its own here
        // says so even where the old one had none.
        let above = self.gap.take().unwrap_or(0.0);
        if above > 0.0 || kind != paragraph::NODE {
            self.set(id, paragraph::SPACE_BEFORE, AttrValue::Int(units(above)))?;
        }
        if kind != paragraph::NODE && kind != clause::TITLE {
            self.set(id, paragraph::SPACE_AFTER, AttrValue::Int(0))?;
        }
        self.report.blocks = self.report.blocks.saturating_add(1);
        Ok(id)
    }

    /// Explicit paragraph spacing from our JSON export, in 1/64 point, wins over legacy margins.
    fn spacing(&mut self, id: NodeId, node: &Value) -> Result<(), ImportError> {
        for (field, name) in
            [("edSpaceBefore", paragraph::SPACE_BEFORE), ("edSpaceAfter", paragraph::SPACE_AFTER)]
        {
            let value = node.get("attrs").and_then(|attrs| attrs.get(field)).and_then(Value::as_i64);
            if let Some(value) = value.filter(|value| (0..=256_000).contains(value)) {
                self.set(id, name, AttrValue::Int(value))?;
            }
        }
        Ok(())
    }

    /// Where a block of the document itself starts a page, as `ed-clm-export` writes it: a page
    /// break, and the section it starts with the settings a command would take (ADR 0068).
    fn page_start(&mut self, id: Option<NodeId>, node: &Value) -> Result<(), ImportError> {
        let attrs = node.get("attrs");
        let Some(id) = id.filter(|id| self.doc.parent_of(*id) == Some(self.doc.root().id())) else {
            return Ok(());
        };
        if attrs.and_then(|attrs| attrs.get("edPageBreak")).and_then(Value::as_bool) == Some(true) {
            self.set(id, paragraph::PAGE_BREAK, AttrValue::Bool(true))?;
        }
        let empty = serde_json::Map::new();
        // PHP writes a section that says nothing of its own, `{}`, as `[]`.
        let Some(section) = attrs.and_then(|attrs| attrs.get("edSection")).and_then(|said| match said {
            Value::Object(section) => Some(section),
            Value::Array(said) if said.is_empty() => Some(&empty),
            _ => None,
        }) else {
            return Ok(());
        };
        self.set(id, document::SECTION, AttrValue::Bool(true))?;
        self.sections.push(id);
        for name in document::settings() {
            let given = match section.get(name) {
                Some(Value::Number(number)) => number.as_i64().map(AttrValue::Int),
                Some(Value::String(words)) => Some(word(words)),
                _ => None,
            };
            if let Some(given) = given.filter(|given| document::admits(name, given)) {
                self.set(id, name, given)?;
            }
        }
        Ok(())
    }

    /// The look the marks of a stretch of text stand for.
    fn look(&mut self, marks: Option<&Value>, base: &Props) -> Props {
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
                "code" => put(marks::CODE, AttrValue::Bool(true)),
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
                    if let Some(family) = text("fontFamily").and_then(first_family) {
                        put(marks::FONT, word(&family));
                    }
                }
                other => self.left_out(&format!("mark {other}")),
            }
        }
        base.with(&changes)
    }

    /// The text and pictures of a block, written into it.
    fn inline(&mut self, node: NodeId, content: Option<&Value>, base: &Props) -> Result<(), ImportError> {
        let mut at = Anchor::Start(node);
        for child in content.and_then(Value::as_array).map_or(&[][..], Vec::as_slice) {
            let kind = child.get("type").and_then(Value::as_str).unwrap_or("");
            let (text, props) = match kind {
                "text" => {
                    let text = child.get("text").and_then(Value::as_str).unwrap_or("");
                    let shown: String = text.chars().filter(|c| !c.is_control() || *c == '\t').collect();
                    // At the head and the foot of pages, the number of the page is asked for another way.
                    let shown = match self.story {
                        Some(_) => shown.replace("{{PAGE}}", "{page}").replace("{{NUMPAGES}}", "{pages}"),
                        None => shown,
                    };
                    (shown, self.look(child.get("marks"), base))
                }
                "hardBreak" => ("\n".to_owned(), Props::default()),
                "image" => match self.picture(child) {
                    Some(props) => (image::OBJECT.to_string(), props),
                    None => continue,
                },
                // The old editor's older shape: a field in the text that said it stood over the
                // page (`display: block`, with where) floats there, as its later shape does. At the
                // head or the foot of pages it stays in its line: what floats, floats from the body.
                "variable" if stood_over(child) && self.story.is_none() => {
                    self.loose_fields.push(child.get("attrs").cloned().unwrap_or(Value::Null));
                    continue;
                }
                "variable" => (field::OBJECT.to_string(), self.field(child)),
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

    /// The properties of a field's character. A field without a name of its own, or with one another
    /// field has, is given one.
    fn field(&mut self, node: &Value) -> Props {
        let nothing = Value::Null;
        let attrs = node.get("attrs").unwrap_or(&nothing);
        // Words as the old editor stored them: text, or a number where it took one.
        let said = |name: &str| match attrs.get(name) {
            Some(Value::String(text)) => text.chars().filter(|c| !c.is_control()).collect::<String>(),
            Some(Value::Number(number)) => number.to_string(),
            _ => String::new(),
        };
        let mut id: String = said("id").chars().take(100).collect();
        if id.is_empty() || self.fields.contains(&id) {
            self.left_out("the name of a field (missing, or another field has it)");
            let mut n = self.fields.len();
            id = loop {
                n = n.saturating_add(1);
                let made = format!("field-{n}");
                if !self.fields.contains(&made) {
                    break made;
                }
            };
        }
        self.fields.insert(id.clone());
        self.report.fields = self.report.fields.saturating_add(1);
        let kind = said("type");
        let kind = if field::KINDS.contains(&kind.as_str()) { kind } else { "text".to_owned() };
        // What only the application reads goes over as it is.
        let mut kept = serde_json::Map::new();
        for name in ["description", "settings", "reference_id"] {
            let empty = |value: &Value| match value {
                Value::Null => true,
                Value::String(text) => text.is_empty(),
                Value::Object(map) => map.is_empty(),
                _ => false,
            };
            if let Some(value) = attrs.get(name).filter(|value| !empty(value)) {
                kept.insert(name.to_owned(), value.clone());
            }
        }
        let data = if kept.is_empty() { String::new() } else { Value::Object(kept).to_string() };
        // How a field of dates writes its date: the order of its parts, and from which side.
        let setting = |name: &str| {
            let said = attrs.get("settings").and_then(|settings| settings.get(name)).and_then(Value::as_str);
            said.unwrap_or("").to_owned()
        };
        let dated = kind == "date";
        let format =
            Some(setting("dateFormat")).filter(|format| dated && field::FORMATS.contains(&format.as_str()));
        let direction = Some(setting("direction")).filter(|dir| dated && dir == "ltr");
        let (format, direction) = (format.unwrap_or_default(), direction.unwrap_or_default());
        // Whose months its date is counted in, and whether a field that is chosen from also takes
        // words of the filler's own.
        let hijri = dated && setting("calendarType") == field::HIJRI;
        let calendar = if hijri { field::HIJRI.to_owned() } else { String::new() };
        let own = attrs.get("settings").and_then(|settings| settings.get("allowOther"));
        let other = matches!(kind.as_str(), "choice" | "single" | "multi") && own == Some(&Value::Bool(true));
        // A field of files shows the name of its file; any field may say it must be filled.
        let shown = if kind == "attachment" { setting("attachmentFileName") } else { String::new() };
        let shown: String = shown.chars().filter(|c| !c.is_control()).collect();
        let settings = attrs.get("settings");
        let required = settings.and_then(|settings| settings.get("required")) == Some(&Value::Bool(true));
        // The look the old editor kept for the words in the field.
        let look = |name: &str| prop_key(&Name::new(name), true);
        let is = |name: &str, value: &str| setting(name) == value;
        let written = [
            (look(marks::COLOR), color(&setting("color")).map(AttrValue::Int)),
            (look(marks::SIZE), css_length(&setting("fontSize")).map(length)),
            (look(marks::FONT), first_family(&setting("fontFamily")).map(|family| word(&family))),
            (look(marks::BOLD), is("fontWeight", "bold").then_some(AttrValue::Bool(true))),
            (look(marks::ITALIC), is("fontStyle", "italic").then_some(AttrValue::Bool(true))),
            (look(marks::UNDERLINE), is("textDecoration", "underline").then_some(AttrValue::Bool(true))),
        ];
        let written: Vec<_> = written.into_iter().filter(|(_, value)| value.is_some()).collect();
        // What a field that is chosen from may be filled with, and what it was filled with, as this
        // editor writes both.
        let (choices, value) = chosen(&kind, attrs.get("settings"), said("value"));
        let key = |name: &str| prop_key(&Name::new(name), false);
        let text = |name: &str, value: String, longest: usize| {
            let value: String = value.chars().take(longest).collect();
            (key(name), (!value.is_empty()).then(|| word(&value)))
        };
        let (wide, tall) = field::usual(Some(&kind));
        let side =
            |name: &str, fallback: i64| pixels(attrs.get(name)).map_or(AttrValue::Int(fallback), length);
        let manual = attrs.get("manuallyResized") == Some(&Value::Bool(true));
        Props::default()
            .with(&[
                (key(field::FIELD), Some(word(&id))),
                (key(field::KIND), Some(word(&kind))),
                text(field::NAME, said("name"), 200),
                text(field::VALUE, value, 4000),
                text(field::CHOICES, choices, 16000),
                text(field::PARTY, said("participant_id"), 100),
                text(field::DATA, data, 16000),
                text(field::FORMAT, format, 20),
                text(field::DIRECTION, direction, 3),
                text(field::SHOWN, shown, 200),
                text(field::CALENDAR, calendar, 10),
                (key(field::OTHER), other.then_some(AttrValue::Bool(true))),
                (key(field::REQUIRED), required.then_some(AttrValue::Bool(true))),
                (key(field::WIDTH), Some(side("width", wide))),
                (key(field::HEIGHT), Some(side("height", tall))),
                (key(field::MANUAL), manual.then_some(AttrValue::Bool(true))),
            ])
            .with(&written)
    }

    /// How wide the text of a page is on the sheet the document says, or on an A4 sheet with margins of
    /// an inch where it says nothing: for places the old editor kept from the left of the text.
    fn text_area(&self) -> i64 {
        let root = self.doc.root();
        let said = |name: &str, otherwise: i64| match root.attr(attr_key(&Name::new(name))) {
            Some(AttrValue::Int(units)) => *units,
            _ => otherwise,
        };
        let (a4, inch) = (i64::from(Au::points(595).0), i64::from(Au::points(72).0));
        said(document::PAGE_WIDTH, a4)
            .saturating_sub(said(document::MARGIN_START, inch))
            .saturating_sub(said(document::MARGIN_END, inch))
    }

    /// The fields that floated over the old page float from the first block of the document: the old
    /// editor kept where each stood from the corner of its pages, not which block it belonged to. In a
    /// contract that is PDF pages they stood on those pages, which have no like here: they are left out.
    fn floating(&mut self, old: &Value) -> Result<(), ImportError> {
        let attrs = old.get("attrs");
        let fields = attrs.and_then(|attrs| attrs.get("blockVariables")).and_then(Value::as_array);
        // And those that stood in the text in the older shape, after them.
        let mut fields = fields.cloned().unwrap_or_default();
        let loose_fields = self.loose_fields.len();
        fields.append(&mut self.loose_fields);
        let fields = fields.as_slice();
        let pages = old.get("content").and_then(Value::as_array).map_or(&[][..], Vec::as_slice);
        if pages.iter().any(|node| kind_of(node) == "pdfPage") {
            return self.fields_on_pages(fields);
        }
        let Some(first) = ed_api::text_nodes(&self.doc).first().copied() else {
            return Ok(());
        };
        let page = old_page(old);
        let bottom = pixels(attrs.and_then(|a| a.get("pageLayout")?.get("margins")?.get("bottom")));
        // The document is laid out only where something floats: most have nothing that does.
        let pictures = attrs.and_then(|attrs| attrs.get("floatingImages")).and_then(Value::as_array);
        let floats = !fields.is_empty() || pictures.is_some_and(|pictures| !pictures.is_empty());
        let stands = if floats { stands(&self.doc, self.fonts.as_ref()) } else { Vec::new() };
        // Those the old editor kept in the text in its older shape said where they stood from
        // the text's own corner: they float from the first block, as they did.
        let older = fields.len().saturating_sub(loose_fields);
        for (at, old_field) in fields.iter().enumerate() {
            // A field of the cover is the application's, with its cover: no page of the document
            // has a place for it.
            if old_field.get("surface").and_then(Value::as_str) == Some("cover") {
                self.left_out("a field on the cover (the cover is the application's)");
                continue;
            }
            let node = serde_json::json!({ "attrs": old_field });
            let wide = pixels(old_field.get("width"))
                .map_or(i64::from(Au::points(150).0), |width| i64::from(width.0));
            let place = stood_on(old_field, page).filter(|_| at < older);
            let (block, across, down, off) = self.float_from(&stands, first, place, old_field, wide);
            if off {
                self.left_out(OFF_ITS_PAGE);
            }
            let key = |name: &str| prop_key(&Name::new(name), false);
            // A field explicitly placed in the bottom margin belongs to that area of the
            // sheet. The block still determines the page, but line reflow cannot drag the
            // signature into body text. Ordinary fields continue to track their paragraph.
            let margin = place.filter(|(_, x, y)| {
                !off && *x >= 0
                    && *y >= 0
                    && *y < units(page.1)
                    && bottom.is_some_and(|height| *y >= units(page.1).saturating_sub(i64::from(height.0)))
            });
            let (across, down) = margin.map_or((across, down), |(_, x, y)| (x, y));
            let props = self.field(&node).with(&[
                (key(field::PAGE_RELATIVE), margin.map(|_| AttrValue::Bool(true))),
                (
                    key(field::SHEET_INDEX),
                    margin.and_then(|(index, _, _)| i64::try_from(index).ok()).map(AttrValue::Int),
                ),
                (key(field::X), Some(AttrValue::Int(across))),
                (key(field::Y), Some(AttrValue::Int(down))),
            ]);
            let id0 = self.fresh(1)?;
            let text = Arc::from(field::OBJECT.to_string());
            let at = self.floated.get(&block).copied().unwrap_or(Anchor::Start(block));
            self.apply(&Op::InsertText { id0, at, text, props: TextProps::Set(props) })?;
            self.floated.insert(block, Anchor::Elem(id0, Side::After));
            self.report.floating = self.report.floating.saturating_add(1);
        }
        self.floating_pictures(old, &stands, first, page)
    }

    /// The block something floats from and how far from that block's corner, for a place on a
    /// page of the old editor: the last block that starts above the place on that page — or the
    /// first of the page, or the last before it where the page holds no block's start — so that
    /// it stands on its page and goes with the text it stood beside. With no place said, or no
    /// block that stands anywhere, it floats from the first block by what the old editor kept.
    fn float_from(
        &self,
        stands: &[Stands],
        first: NodeId,
        place: Option<(usize, i64, i64)>,
        item: &Value,
        wide: i64,
    ) -> (NodeId, i64, i64, bool) {
        let held = |units: i64| units.clamp(-256_000, 256_000);
        let rtl_of = |block: NodeId| {
            let node = self.doc.node(block);
            let stated =
                node.as_ref().and_then(|node| match node.attr(attr_key(&Name::new(paragraph::DIRECTION))) {
                    Some(AttrValue::Str(dir)) => Some(&**dir == "rtl"),
                    _ => None,
                });
            stated.or_else(|| reads_rtl(&self.doc.text(block).unwrap_or_default())).unwrap_or(self.rtl)
        };
        // A block of a clause that may be left is no block to float from where another will do:
        // what floats from it goes with it out of the file that is signed.
        let may_go = |block: &NodeId| {
            let node = self.doc.node(*block);
            node.as_deref().and_then(clause::clause_of).is_some_and(|id| self.optional.contains(&**id))
        };
        let found = place.and_then(|(page, x, y)| {
            let last = stands.iter().map(|(_, on, _)| *on).max()?;
            let page = page.min(last);
            let on_page = || stands.iter().filter(move |(_, on, _)| *on == page);
            let above = on_page().rfind(|(block, _, frame)| i64::from(frame.y.0) <= y && !may_go(block));
            let above = above.or_else(|| on_page().rfind(|(.., frame)| i64::from(frame.y.0) <= y));
            let before = || stands.iter().rfind(move |(_, on, _)| *on < page);
            let (block, on, frame) = above.or_else(|| on_page().next()).or_else(before)?;
            let (left, top) = (i64::from(frame.x.0), i64::from(frame.y.0));
            let across = if rtl_of(*block) {
                left.saturating_add(i64::from(frame.width.0)).saturating_sub(x).saturating_sub(wide)
            } else {
                x.saturating_sub(left)
            };
            Some((*block, held(across), held(y.saturating_sub(top)), *on != page))
        });
        found.unwrap_or_else(|| {
            let far = |name: &str| {
                let pixels = item.get(name).and_then(Value::as_f64).unwrap_or(0.0);
                // A picture was never kept above or before its page's corner.
                let pixels = if item.get("src").is_some() { pixels.max(0.0) } else { pixels };
                #[allow(clippy::cast_possible_truncation, reason = "kept within how far a thing may float")]
                let units = (pixels * 48.0).round().clamp(-256_000.0, 256_000.0) as i64;
                units
            };
            let across = if rtl_of(first) {
                self.text_area().saturating_sub(far("x")).saturating_sub(wide)
            } else {
                far("x")
            };
            (first, held(across), far("y"), false)
        })
    }

    /// The pictures that floated over the old page (`floatingImages`) float as its fields do, from
    /// the block each stood beside; those that stood among the blocks in the older shape float
    /// from the first block.
    fn floating_pictures(
        &mut self,
        old: &Value,
        stands: &[Stands],
        first: NodeId,
        page: (f64, f64),
    ) -> Result<(), ImportError> {
        let pictures =
            old.get("attrs").and_then(|attrs| attrs.get("floatingImages")).and_then(Value::as_array);
        let pictures = pictures.map_or(&[][..], Vec::as_slice);
        // And those that stood among the blocks in the older shape, after them.
        let loose = std::mem::take(&mut self.loose);
        for (at, picture) in pictures.iter().chain(&loose).enumerate() {
            // Said without a size, the old editor showed one three hundred pixels each way.
            let mut attrs = picture.clone();
            for side in ["width", "height"] {
                if let Some(attrs) = attrs.as_object_mut().filter(|_| pixels(picture.get(side)).is_none()) {
                    attrs.insert(side.to_owned(), serde_json::json!(300));
                }
            }
            let Some(props) = self.picture(&serde_json::json!({ "attrs": attrs })) else {
                continue;
            };
            let wide = pixels(attrs.get("width")).map_or(0, |width| i64::from(width.0));
            let place = stood_on(picture, page).filter(|_| at < pictures.len());
            let (block, across, down, off) = self.float_from(stands, first, place, picture, wide);
            if off {
                self.left_out(OFF_ITS_PAGE);
            }
            let key = |name: &str| prop_key(&Name::new(name), false);
            let props = props.with(&[
                (key(image::X), Some(AttrValue::Int(across))),
                (key(image::Y), Some(AttrValue::Int(down))),
            ]);
            let id0 = self.fresh(1)?;
            let text = Arc::from(image::OBJECT.to_string());
            let at = self.floated.get(&block).copied().unwrap_or(Anchor::Start(block));
            self.apply(&Op::InsertText { id0, at, text, props: TextProps::Set(props) })?;
            self.floated.insert(block, Anchor::Elem(id0, Side::After));
            self.report.floating = self.report.floating.saturating_add(1);
        }
        Ok(())
    }

    /// The blocks Word set at the head or the foot of every page: a holder outside the document's flow,
    /// with the old blocks in it and the old pictures floating from the paragraph each belonged to.
    fn story(&mut self, root: NodeId, kind: &str, old: &Value) -> Result<NodeId, ImportError> {
        let holder = self.fresh(1)?;
        let pos = NodePos::FirstIn(root);
        self.apply(&Op::InsertNode {
            id: holder,
            kind: kind_id(&Name::new(kind)),
            shape: Shape::Blocks,
            pos,
        })?;
        self.set(holder, ed_api::HIDDEN, AttrValue::Bool(true))?;
        if let Some(edge) = pixels(old.get("distance")) {
            self.set(holder, document::STORY_EDGE, length(edge))?;
        }
        if old.get("edSkipFirst") == Some(&Value::Bool(true)) {
            self.set(holder, document::STORY_SKIP_FIRST, AttrValue::Bool(true))?;
        }
        let mut place = Place { holder, after: None };
        let before = self.report.blocks;
        self.story = Some(BTreeMap::new());
        let written = self.blocks(&mut place, old.get("content"), &Setting::default());
        let blocks = self.story.take().unwrap_or_default();
        written?;
        // A holder always holds a block.
        if place.after.is_none() {
            self.block(&mut place, paragraph::NODE, &Setting::default())?;
        }
        // What stands at the head and the foot is no block of the document's text.
        self.report.blocks = before;
        let Some(first) = self.doc.node(holder).and_then(|holder| match holder.body() {
            ed_api::model::Body::Blocks(children) => children
                .iter()
                .map(ed_api::model::Child::node)
                .find(|child| child.is_live())
                .map(|child| child.id()),
            _ => None,
        }) else {
            return Ok(holder);
        };
        // Where the text area ends, for pictures said to stand so far from its left.
        let text_area = self.text_area();
        for picture in old.get("images").and_then(Value::as_array).map_or(&[][..], Vec::as_slice) {
            let block = picture.get("paragraphIndex").and_then(Value::as_u64).and_then(|at| blocks.get(&at));
            let block = block.copied().unwrap_or(first);
            let Some(src) = picture.get("src").and_then(Value::as_str).and_then(inside_picture) else {
                self.left_out("a picture at the head or foot of pages (of a kind that cannot be kept)");
                continue;
            };
            let units = |name: &str| {
                picture.get(name).and_then(Value::as_f64).map_or(0, |pixels| {
                    #[allow(
                        clippy::cast_possible_truncation,
                        reason = "kept within how far a picture may float"
                    )]
                    let units = (pixels * 48.0).round().clamp(-256_000.0, 256_000.0) as i64;
                    units
                })
            };
            let (wide, tall) = (units("width").clamp(64, 256_000), units("height").clamp(64, 256_000));
            let rtl = self.doc.node(block).is_some_and(|block| {
                let stated = block.attr(attr_key(&Name::new(paragraph::DIRECTION)));
                matches!(stated, Some(AttrValue::Str(dir)) if &**dir == "rtl")
            });
            // One said to stand from the sheet's corner is counted from its left whichever side the text starts.
            let on = |name: &str| picture.get(name) == Some(&Value::Bool(true));
            let across = if rtl && !on("page") {
                text_area.saturating_sub(units("x")).saturating_sub(wide)
            } else {
                units("x")
            };
            let key = |name: &str| prop_key(&Name::new(name), false);
            let flag = |name: &str, said: &str| (key(name), on(said).then_some(AttrValue::Bool(true)));
            let props = Props::default().with(&[
                (key(image::IMAGE), Some(word(&src))),
                (key(image::WIDTH), Some(AttrValue::Int(wide))),
                (key(image::HEIGHT), Some(AttrValue::Int(tall))),
                (key(image::X), Some(AttrValue::Int(across.clamp(-256_000, 256_000)))),
                (key(image::Y), Some(AttrValue::Int(units("y")))),
                flag(image::PAGE, "page"),
                flag(image::BEHIND, "behind"),
            ]);
            let id0 = self.fresh(1)?;
            let text = Arc::from(image::OBJECT.to_string());
            self.apply(&Op::InsertText {
                id0,
                at: Anchor::Start(block),
                text,
                props: TextProps::Set(props),
            })?;
        }
        Ok(holder)
    }

    /// The blocks at an end of pages other than the document's own for every page, and whether even
    /// pages have their own, as `ed-clm-export` writes them (ADR 0081).
    fn page_ends(&mut self, root: NodeId, attrs: Option<&Value>) -> Result<(), ImportError> {
        if attrs.and_then(|attrs| attrs.get("edEvenPages")) == Some(&Value::Bool(true)) {
            self.set(root, document::EVEN_PAGES, AttrValue::Bool(true))?;
        }
        let ends = attrs.and_then(|attrs| attrs.get("edPageEnds")).and_then(Value::as_array);
        for story in ends.map_or(&[][..], Vec::as_slice) {
            let kind = match story.get("end").and_then(Value::as_str) {
                Some("head") => document::PAGE_HEAD,
                Some("foot") => document::PAGE_FOOT,
                _ => continue,
            };
            let pages = match story.get("pages").and_then(Value::as_str) {
                Some("first") => Some(document::STORY_FIRST),
                Some("even") => Some(document::STORY_EVEN),
                Some("every") => None,
                _ => continue,
            };
            let section = match story.get("section") {
                None => None,
                Some(at) => match at.as_u64().and_then(|at| self.sections.get(usize::try_from(at).ok()?)) {
                    Some(start) => Some(*start),
                    None => continue,
                },
            };
            if section.is_none() && pages.is_none() {
                continue;
            }
            let holder = self.story(root, kind, story)?;
            if let Some(pages) = pages {
                self.set(holder, pages, AttrValue::Bool(true))?;
            }
            if let Some(section) = section {
                self.set(holder, document::STORY_SECTION, word(&section.to_string()))?;
            }
        }
        Ok(())
    }

    /// A picture that stands among the blocks: what the Word importer writes — with the attributes
    /// of the paragraph it lifted the picture out of — and the old editor's older shape. One that
    /// says it floats, or where on the page it stands (`x`, `y`) without saying that it does not,
    /// floats there, as the application's own move of such documents made it; any other is a
    /// paragraph holding it, set as it says (`textAlign` or the older `align`, `dir`, `lineHeight`).
    fn loose_picture(&mut self, place: &mut Place, node: &Value, base: &Setting) -> Result<(), ImportError> {
        let said = |name: &str| node.get("attrs").and_then(|attrs| attrs.get(name));
        let placed = said("x").is_some_and(Value::is_number) || said("y").is_some_and(Value::is_number);
        let floats = match said("floating") {
            Some(Value::Bool(floats)) => *floats,
            _ => placed,
        };
        if floats && self.story.is_none() {
            self.loose.push(node.get("attrs").cloned().unwrap_or(Value::Null));
            return Ok(());
        }
        let holder = serde_json::json!({
            "type": "paragraph",
            "attrs": {
                "textAlign": said("textAlign").or_else(|| said("align")),
                "dir": said("dir"),
                "lineHeight": said("lineHeight"),
            },
            "content": [node],
        });
        self.blocks(place, Some(&Value::Array(vec![holder])), base)
    }

    /// A page of a contract that is a PDF: a block of its own that starts a page, with the page's
    /// picture floating over the whole sheet. The picture is named by the page's number; the program
    /// that hosts the editor knows where the picture of that page is had from.
    fn pdf_page(&mut self, place: &mut Place, node: &Value) -> Result<(), ImportError> {
        let number = node.get("attrs").and_then(|attrs| attrs.get("number")).and_then(Value::as_u64);
        let number =
            number.unwrap_or_else(|| u64::try_from(self.pdf_pages.len()).unwrap_or(0).saturating_add(1));
        let mut setting = Setting::default();
        if !self.pdf_pages.is_empty() {
            setting.attrs.push((paragraph::PAGE_BREAK, AttrValue::Bool(true)));
        }
        // A page of another size than the sheet is a section of its own, as large as the page
        // was, its picture over the whole of it; the page after it starts a section again
        // (ADR 0068).
        let own = usize::try_from(number).ok().and_then(|number| number.checked_sub(1));
        let own = own.and_then(|at| self.pdf_sheets.get(at).copied().flatten());
        #[allow(clippy::cast_possible_truncation, reason = "a page's side checked to be at most 4000 points")]
        let units = |points: f64| i64::from((points * 64.0).round() as i32);
        let sheet = (i64::from(self.pdf_sheet.0.0), i64::from(self.pdf_sheet.1.0));
        let sized = own.map(|(wide, tall)| (units(wide), units(tall)));
        let apart = |a: i64, b: i64| a.abs_diff(b) > 64;
        let other = sized.filter(|(wide, tall)| apart(*wide, sheet.0) || apart(*tall, sheet.1));
        if let Some((wide, tall)) = other {
            setting.attrs.push((document::SECTION, AttrValue::Bool(true)));
            setting.attrs.push((document::PAGE_WIDTH, AttrValue::Int(wide)));
            setting.attrs.push((document::PAGE_HEIGHT, AttrValue::Int(tall)));
        } else if self.pdf_own_before {
            setting.attrs.push((document::SECTION, AttrValue::Bool(true)));
        }
        self.pdf_own_before = other.is_some();
        let block = self.block(place, paragraph::NODE, &setting)?;
        let lies = other.map_or_else(|| fitted(self.pdf_sheet, own), |(wide, tall)| (0, 0, wide, tall));
        self.pdf_pages.insert(number, (block, lies));
        let key = |name: &str| prop_key(&Name::new(name), false);
        let (x, y, wide, tall) = lies;
        let props = Props::default().with(&[
            (key(image::IMAGE), Some(word(&format!("{PDF_PAGE}{number}")))),
            (key(image::WIDTH), Some(AttrValue::Int(wide))),
            (key(image::HEIGHT), Some(AttrValue::Int(tall))),
            (key(image::X), Some(AttrValue::Int(x))),
            (key(image::Y), Some(AttrValue::Int(y))),
            // The page is what was agreed to: nothing moves it or makes it another size.
            (key(image::LOCKED), Some(AttrValue::Bool(true))),
        ]);
        let id0 = self.fresh(1)?;
        let text = Arc::from(image::OBJECT.to_string());
        self.apply(&Op::InsertText { id0, at: Anchor::Start(block), text, props: TextProps::Set(props) })
    }

    /// The fields of a contract that is a PDF: each floats on the page it stood on, as far across and
    /// down the sheet, and as large, as the share of the page the old editor kept. A field whose page
    /// is not there, or that kept no shares, is left out and counted.
    fn fields_on_pages(&mut self, fields: &[Value]) -> Result<(), ImportError> {
        // A sheet without margins: the corner of a page's block is the corner of the sheet.
        let root = self.doc.root().id();
        for name in
            [document::MARGIN_TOP, document::MARGIN_BOTTOM, document::MARGIN_START, document::MARGIN_END]
        {
            self.set(root, name, AttrValue::Int(0))?;
        }
        let (wide, tall) = (i64::from(self.pdf_sheet.0.0), i64::from(self.pdf_sheet.1.0));
        // A sheet that is not the usual one is said: the document's pages are as large as the file's.
        if self.pdf_sheet != PDF_SHEET {
            self.set(root, document::PAGE_WIDTH, AttrValue::Int(wide))?;
            self.set(root, document::PAGE_HEIGHT, AttrValue::Int(tall))?;
        }
        // How large each page of the file was, where they are not all as the sheet: a file made
        // of the document has them so again.
        if self.pdf_sheets.iter().any(Option::is_some) {
            let said: Vec<String> = self
                .pdf_sheets
                .iter()
                .map(|page| page.map_or_else(String::new, |(wide, tall)| format!("{wide}x{tall}")))
                .collect();
            self.set(root, document::PAGE_SHEETS, word(&said.join(";")))?;
        }
        for old_field in fields {
            let settings = old_field.get("settings");
            let share = |name: &str, of: i64| {
                let share = settings.and_then(|settings| settings.get(name)).and_then(Value::as_f64)?;
                #[allow(
                    clippy::cast_possible_truncation,
                    clippy::cast_precision_loss,
                    reason = "a share of a sheet"
                )]
                let units = (share.clamp(0.0, 1.0) * of as f64).round() as i64;
                Some(units)
            };
            let page = settings.and_then(|settings| settings.get("page")).and_then(Value::as_u64);
            let page = page.and_then(|page| self.pdf_pages.get(&page).copied());
            // Shares of the page's own picture, wherever it lies on the sheet.
            let (left, top, wide, tall) = page.map_or((0, 0, wide, tall), |(_, lies)| lies);
            let places = (share("relativeXPct", wide), share("relativeYPct", tall));
            let sizes = (share("widthPct", wide), share("heightPct", tall));
            let (Some((block, _)), (Some(x), Some(y)), (Some(across), Some(down))) = (page, places, sizes)
            else {
                self.left_out("a field on a PDF page (its page or its place is not known)");
                continue;
            };
            let (x, y) = (x.saturating_add(left), y.saturating_add(top));
            let node = serde_json::json!({ "attrs": old_field });
            let key = |name: &str| prop_key(&Name::new(name), false);
            let props = self.field(&node).with(&[
                (key(field::X), Some(AttrValue::Int(x))),
                (key(field::Y), Some(AttrValue::Int(y))),
                (key(field::WIDTH), Some(AttrValue::Int(across.max(64)))),
                (key(field::HEIGHT), Some(AttrValue::Int(down.max(64)))),
            ]);
            // After the page's picture, so that it is drawn over it.
            let after = self.doc.text_len(block).unwrap_or(0);
            let at = self.doc.anchor_at(block, after, Side::Before).ok_or(ImportError::TooLarge)?;
            let id0 = self.fresh(1)?;
            let text = Arc::from(field::OBJECT.to_string());
            self.apply(&Op::InsertText { id0, at, text, props: TextProps::Set(props) })?;
            self.report.floating = self.report.floating.saturating_add(1);
        }
        Ok(())
    }

    /// The properties of a picture's character, if the picture can be fetched and has a size.
    fn picture(&mut self, node: &Value) -> Option<Props> {
        let attrs = node.get("attrs")?;
        let Some(src) = attrs.get("src").and_then(Value::as_str).and_then(address) else {
            self.left_out("node image (an address no picture can be fetched from)");
            return None;
        };
        let src = src.as_str();
        let side = |name: &str| pixels(attrs.get(name)).unwrap_or(Au::points(150));
        let key = |name: &str| prop_key(&Name::new(name), false);
        // What the old editor said the picture shows, in words: a line of them comes over.
        let said = attrs.get("alt").and_then(Value::as_str).map_or("", str::trim);
        let said = Some(said)
            .filter(|said| !said.is_empty() && said.len() <= 1000 && !said.chars().any(char::is_control));
        Some(Props::default().with(&[
            (key(image::IMAGE), Some(word(src))),
            (key(image::WIDTH), Some(length(side("width")))),
            (key(image::HEIGHT), Some(length(side("height")))),
            (key(image::ALT), said.map(word)),
            // One the old editor kept from being moved or made larger is kept so.
            (
                key(image::LOCKED),
                (attrs.get("locked") == Some(&Value::Bool(true))).then_some(AttrValue::Bool(true)),
            ),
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
        // The height of its lines, as the old editor counted it: a share of the size of their text.
        // A block that says none takes the tallest its text says: so the old page's lines stood.
        let lines = attrs
            .and_then(|attrs| attrs.get("lineHeight"))
            .and_then(Value::as_f64)
            .or_else(|| said_on_text(node));
        if let Some(share) =
            lines.map(|lines| (lines * 1000.0).round()).filter(|share| (250.0..=10_000.0).contains(share))
        {
            #[allow(
                clippy::cast_possible_truncation,
                reason = "checked to be a small whole number just before"
            )]
            let share = share as i64;
            setting.attrs.retain(|(name, _)| *name != paragraph::LINE_OF_SIZE);
            setting.attrs.push((paragraph::LINE_OF_SIZE, AttrValue::Int(share)));
        }
        // The size and the font the old block said for all its text; a stretch that says its own keeps it.
        let mut look = Vec::new();
        if let Some(size) = text("fontSize").and_then(css_length) {
            look.push((prop_key(&Name::new(marks::SIZE), true), Some(length(size))));
        }
        if let Some(family) = text("fontFamily").and_then(first_family) {
            look.push((prop_key(&Name::new(marks::FONT), true), Some(word(&family))));
        }
        setting.text = setting.text.with(&look);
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

    /// The name the application knows an old block by goes over with it, if no block before it has it.
    fn name(&mut self, node: &Value, setting: &mut Setting) {
        let said = node.get("attrs").and_then(|attrs| attrs.get("id")).and_then(Value::as_str).unwrap_or("");
        let fits = !said.is_empty() && said.len() <= 128 && !said.chars().any(char::is_control);
        setting.attrs.retain(|(name, _)| *name != paragraph::REF);
        if fits && self.names.insert(said.to_owned()) {
            setting.attrs.push((paragraph::REF, word(said)));
        }
    }

    /// A paragraph or a title of the old editor, with what it says of itself and its text.
    fn words(
        &mut self,
        place: &mut Place,
        node: &Value,
        kind: &str,
        base: &Setting,
    ) -> Result<(), ImportError> {
        let mut setting = base.clone();
        Self::settings(node, &mut setting);
        self.name(node, &mut setting);
        let level = node.get("attrs").and_then(|attrs| attrs.get("level")).and_then(Value::as_i64);
        let title = (kind == "heading").then(|| level.unwrap_or(1).clamp(1, heading::LEVELS));
        if let Some(level) = title {
            setting.attrs.push((heading::LEVEL, AttrValue::Int(level)));
            titled(node, level, &mut setting);
        }
        let kind = if title.is_some() { heading::NODE } else { paragraph::NODE };
        let id = self.block(place, kind, &setting)?;
        self.spacing(id, node)?;
        self.page_start(Some(id), node)?;
        let number = node.get("attrs").and_then(|attrs| attrs.get("wordParagraphIndex"));
        if let (Some(blocks), Some(number)) = (&mut self.story, number.and_then(Value::as_u64)) {
            blocks.insert(number, id);
        }
        self.inline(id, node.get("content"), &setting.text)?;
        Ok(())
    }

    /// Rows of text set side by side, as a contract in two languages is: a table of languages
    /// without lines, or with one line between its columns.
    fn language_rows(
        &mut self,
        place: &mut Place,
        run: &[&Value],
        base: &Setting,
    ) -> Result<(), ImportError> {
        let Some(node) = run.first().copied() else { return Ok(()) };
        let divided = run.iter().any(|row| {
            row.get("attrs").and_then(|attrs| attrs.get("divider")).and_then(Value::as_bool) == Some(true)
        });
        let rows: Vec<Value> = run
            .iter()
            .map(|row| {
                let cells: Vec<Value> = row
                    .get("content")
                    .and_then(Value::as_array)
                    .map_or(&[][..], Vec::as_slice)
                    .iter()
                    .enumerate()
                    .map(|(at, cell)| language_cell(cell, (at == 0).then(|| said(row, "show")).flatten()))
                    .collect();
                serde_json::json!({ "type": "tableRow", "content": cells })
            })
            .collect();
        let table = serde_json::json!({
            "type": "table",
            "attrs": { "columnSize": column_weights(node) },
            "content": rows
        });
        let made = self.table(place, &table)?;
        self.page_start(made, node)?;
        if let Some(grid) = made {
            let lines = if divided { table::LINES_BETWEEN } else { table::NO_LINES };
            self.set(grid, table::LINES, word(lines))?;
            let langs: Vec<&str> = node
                .get("content")
                .and_then(Value::as_array)
                .map_or(&[][..], Vec::as_slice)
                .iter()
                .map(|cell| said(cell, "lang").unwrap_or("ar"))
                .collect();
            self.set(grid, languages::LANGUAGES, word(&langs.join(" ")))?;
            if let Some(node) = self.doc.node(grid) {
                let (rows, cols) = table::lines(&node);
                for cell in table::omitted(&node, &rows, &cols) {
                    self.set(cell, ed_api::HIDDEN, AttrValue::Bool(true))?;
                }
            }
            for (name, old) in [(languages::PART, "section"), (languages::GAP, "gap")] {
                if let Some(value) = said(node, old) {
                    self.set(grid, name, word(value))?;
                }
            }
        }
        self.of_clause(made, base)?;
        Ok(())
    }

    /// The blocks of a list of old nodes, written one after another from `place`.
    fn blocks(
        &mut self,
        place: &mut Place,
        content: Option<&Value>,
        base: &Setting,
    ) -> Result<(), ImportError> {
        let nodes = content.and_then(Value::as_array).map_or(&[][..], Vec::as_slice);
        let mut at = 0usize;
        // What the block before left under it. The first block of a holder stands where whoever
        // holds it says: under what was left for the holder, or at its top.
        let mut before: Option<Margins> = None;
        while let Some(node) = nodes.get(at) {
            let kind = kind_of(node);
            let own = margins(node);
            if let Some(before) = before {
                self.gap = Some(before.above(own));
            } else if let Some(gap) = self.gap.as_mut() {
                *gap += own.lead;
            }
            before = Some(own);
            // Text that stands where blocks do is a paragraph: the stored contracts have such.
            if is_inline(kind) {
                let run: Vec<Value> =
                    nodes.iter().skip(at).take_while(|node| is_inline(kind_of(node))).cloned().collect();
                at = at.saturating_add(run.len());
                let id = self.block(place, paragraph::NODE, base)?;
                self.inline(id, Some(&Value::Array(run)), &base.text)?;
                continue;
            }
            at = at.saturating_add(1);
            match kind {
                "paragraph" | "heading" => self.words(place, node, kind, base)?,
                "clause" => self.clause(place, node, base)?,
                // A body that stands outside any clause is plain blocks.
                "clauseBody" => self.blocks(place, node.get("content"), base)?,
                "bulletList" | "orderedList" => self.list(place, node, 0, base)?,
                "table" => {
                    let grid = self.table(place, node)?;
                    self.page_start(grid, node)?;
                    self.of_clause(grid, base)?;
                }
                // A row that stands outside any table is a table of one row.
                "tableRow" => {
                    let table = serde_json::json!({ "type": "table", "content": [node] });
                    let grid = self.table(place, &table)?;
                    self.of_clause(grid, base)?;
                }
                // Text set side by side, as a contract in two languages is: a table without lines, or
                // with one line between its columns. Rows that follow one another are one table.
                "parallelRow" => {
                    let run: Vec<&Value> = nodes
                        .iter()
                        .skip(at.saturating_sub(1))
                        .take_while(|row| kind_of(row) == "parallelRow" && same_columns(row, node))
                        .collect();
                    at = at.saturating_add(run.len()).saturating_sub(1);
                    self.language_rows(place, &run, base)?;
                }
                "image" => self.loose_picture(place, node, base)?,
                "pdfPage" => self.pdf_page(place, node)?,
                "horizontalRule" => {
                    let mut ruled = base.clone();
                    ruled.attrs.push((rule::RULE, AttrValue::Bool(true)));
                    let id = self.block(place, paragraph::NODE, &ruled)?;
                    self.page_start(Some(id), node)?;
                }
                "blockquote" => {
                    let mut inner = base.clone();
                    inner.attrs.push((quote::QUOTE, AttrValue::Bool(true)));
                    self.blocks(place, node.get("content"), &inner)?;
                }
                // A block of code is a paragraph whose text is code.
                "codeBlock" => {
                    let id = self.block(place, paragraph::NODE, base)?;
                    let code = (prop_key(&Name::new(marks::CODE), true), Some(AttrValue::Bool(true)));
                    self.inline(id, node.get("content"), &base.text.clone().with(&[code]))?;
                }
                // A clause's title that stands outside any clause is plain text.
                "clauseTitle" => {
                    let id = self.block(place, paragraph::NODE, base)?;
                    self.inline(id, node.get("content"), &base.text)?;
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

    /// The sheet the old document said: its sides and margins in pixels, and the side it starts at. Left
    /// and right become the edge where lines start and the one where they end.
    fn sheet(&mut self, root: NodeId, attrs: &Value) -> Result<(), ImportError> {
        let rtl = self.rtl;
        if rtl {
            self.set(root, document::PAGE_DIRECTION, word("rtl"))?;
        }
        // The old pages ended wherever the next line did not fit — a line alone at a page's foot
        // or head: the document keeps the pages it had.
        self.set(root, document::PAGE_ENDS, word("loose"))?;
        let Some(layout) = attrs.get("pageLayout").and_then(Value::as_object) else {
            return Ok(());
        };
        // CLM stores orientation alone for standard sheets. Explicit dimensions take precedence.
        let orientation = layout.get("orientation").and_then(Value::as_str);
        if orientation == Some("landscape") {
            for (side, key, fallback) in
                [("width", document::PAGE_WIDTH, 53_904), ("height", document::PAGE_HEIGHT, 38_112)]
            {
                if pixels(layout.get(side)).is_none() {
                    self.set(root, key, length(Au(fallback)))?;
                }
            }
        }
        let (left, right) = if rtl {
            (document::MARGIN_END, document::MARGIN_START)
        } else {
            (document::MARGIN_START, document::MARGIN_END)
        };
        for (name, value) in layout {
            let sides: &[(&str, &str)] = match name.as_str() {
                "orientation" if matches!(orientation, Some("landscape" | "portrait")) => continue,
                "width" => &[("", document::PAGE_WIDTH)],
                "height" => &[("", document::PAGE_HEIGHT)],
                "margins" => &[
                    ("top", document::MARGIN_TOP),
                    ("bottom", document::MARGIN_BOTTOM),
                    ("left", left),
                    ("right", right),
                ],
                other => {
                    self.left_out(&format!("the page layout's {other}"));
                    continue;
                }
            };
            for (part, attr) in sides {
                let said = if part.is_empty() { Some(value) } else { value.get(part) };
                // A margin may be nothing at all; a side of the sheet may not.
                let none = !part.is_empty() && said.and_then(Value::as_f64).is_some_and(|n| n.abs() < 0.01);
                if let Some(au) = pixels(said).or_else(|| none.then_some(Au::ZERO)) {
                    self.set(root, attr, length(au))?;
                }
            }
        }
        Ok(())
    }

    /// A clause: its title, then its blocks, each saying the clause it belongs to. A clause without a
    /// name of its own, or with one another clause has, is given one.
    fn clause(&mut self, place: &mut Place, node: &Value, base: &Setting) -> Result<(), ImportError> {
        let nothing = Value::Null;
        let attrs = node.get("attrs").unwrap_or(&nothing);
        let said = |name: &str| -> String {
            let text = attrs.get(name).and_then(Value::as_str).unwrap_or("");
            text.chars().filter(|c| !c.is_control()).take(100).collect()
        };
        let mut id = said("id");
        if id.is_empty() || self.clauses.contains(&id) {
            self.left_out("the name of a clause (missing, or another clause has it)");
            let mut n = self.clauses.len();
            id = loop {
                n = n.saturating_add(1);
                let made = format!("clause-{n}");
                if !self.clauses.contains(&made) {
                    break made;
                }
            };
        }
        self.clauses.insert(id.clone());
        self.report.clauses = self.report.clauses.saturating_add(1);
        // Every block of the clause says so; a clause inside another is a clause of its own.
        let mut inner = base.clone();
        inner.attrs.retain(|(name, _)| *name != clause::CLAUSE);
        inner.attrs.push((clause::CLAUSE, word(&id)));
        let mut title = inner.clone();
        if attrs.get("ordered").and_then(Value::as_bool) == Some(false) {
            title.attrs.push((clause::NUMBERED, AttrValue::Bool(false)));
        }
        if attrs.get("optional").and_then(Value::as_bool) == Some(true) {
            title.attrs.push((clause::OPTIONAL, AttrValue::Bool(true)));
            self.optional.insert(id.clone());
        }
        if let Some(taken) = attrs.get("optionalValue").and_then(Value::as_bool) {
            title.attrs.push((clause::ACCEPTED, AttrValue::Bool(taken)));
            // The blocks of a clause that was left say so, and are struck out with its title.
            if !taken && attrs.get("optional").and_then(Value::as_bool) == Some(true) {
                inner.attrs.push((clause::LEFT_OUT, AttrValue::Bool(true)));
            }
        }
        let variant = said("activeVariantId");
        for (name, value) in [(clause::GROUP, said("groupId")), (clause::VARIANT, variant)] {
            if !value.is_empty() {
                title.attrs.push((name, word(&value)));
            }
        }
        // A clause the old editor showed without its title is shown without it.
        if attrs.get("isTitleHidden").and_then(Value::as_bool) == Some(true) {
            title.attrs.push((ed_api::HIDDEN, AttrValue::Bool(true)));
        }
        // What only the application reads goes over as it is.
        let mut kept = serde_json::Map::new();
        for name in ["variants", "explanation", "contentHash", "variantCount", "isDefaultVariant"] {
            if let Some(value) = attrs.get(name).filter(|value| !value.is_null()) {
                kept.insert(name.to_owned(), value.clone());
            }
        }
        // Each other wording of the clause is also kept as this editor takes a wording
        // (`html`, for `put-clause-wording`): the old shape of it is nothing it can put in.
        let wordings = kept.get_mut("variants").and_then(Value::as_array_mut);
        for wording in wordings.into_iter().flatten().take(50) {
            let html = wording.get("bodyContent").and_then(wording_html);
            if let (Some(html), Some(wording)) = (html, wording.as_object_mut()) {
                wording.insert("html".to_owned(), Value::String(html));
            }
        }
        if !kept.is_empty() {
            title.attrs.push((clause::DATA, word(&Value::Object(kept).to_string())));
        }
        // What the clause is for, in words: the old explanation's paragraphs one after another.
        // With its looks it stays in what the application reads, above.
        let explained = attrs.get("explanation").map(lines).unwrap_or_default();
        if !explained.is_empty() {
            title.attrs.push((clause::EXPLANATION, word(&explained)));
        }
        let parts = node.get("content").and_then(Value::as_array).map_or(&[][..], Vec::as_slice);
        let is = |part: &&Value, kind: &str| part.get("type").and_then(Value::as_str) == Some(kind);
        // The title comes first whatever the order was, and there is one even if the old clause had none.
        // A clause's title was shown at twenty pixels on lines of twenty-eight, not bold.
        let look = [(prop_key(&Name::new(marks::BOLD), true), Some(AttrValue::Bool(false)))];
        title.text = title.text.with(&look);
        title.attrs.retain(|(name, _)| *name != paragraph::LINE_OF_SIZE);
        title.attrs.push((paragraph::LINE_OF_SIZE, AttrValue::Int(1400)));
        if title.strut.is_some() {
            title.strut = Some(20.0);
        }
        let block = self.block(place, clause::TITLE, &title)?;
        if let Some(first) = parts.iter().find(|part| is(part, "clauseTitle")) {
            self.spacing(block, first)?;
            self.page_start(Some(block), first)?;
            self.inline(block, first.get("content"), &title.text)?;
        }
        // Leave the title-to-body gap to the clause style unless a block explicitly sets it.
        self.gap = Some(0.0);
        let mut titles = 0usize;
        for part in parts {
            if is(&part, "clauseTitle") {
                titles = titles.saturating_add(1);
                if titles > 1 {
                    self.left_out("a second title in a clause");
                }
            } else if is(&part, "clauseBody") {
                self.blocks(place, part.get("content"), &inner)?;
            } else {
                // Whatever else stands in a clause is taken as a block of it.
                self.blocks(place, Some(&Value::Array(vec![part.clone()])), &inner)?;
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
                // Items and their paragraphs stood as paragraphs do, sixteen pixels apart.
                if !(first_item && first_block) {
                    self.gap = Some(16.0);
                }
                self.blocks(place, Some(&Value::Array(vec![child.clone()])), &setting)?;
                first_block = false;
            }
            first_item = false;
        }
        Ok(())
    }

    /// A cell that lay over several places is one merged cell; the cells it lies over are there, and say
    /// that they are not shown.
    fn merged(
        &mut self,
        grid: NodeId,
        rows: &[Vec<Cell<'_>>],
        row_ids: &[ElemId],
        col_ids: &[ElemId],
    ) -> Result<(), ImportError> {
        for (row, cell) in
            rows.iter().enumerate().flat_map(|(row, cells)| cells.iter().map(move |cell| (row, cell)))
        {
            if cell.over == 1 && cell.down == 1 {
                continue;
            }
            let (last_row, last_col) = (
                row.saturating_add(cell.down).saturating_sub(1),
                cell.col.saturating_add(cell.over).saturating_sub(1),
            );
            let corners =
                (row_ids.get(row), col_ids.get(cell.col), row_ids.get(last_row), col_ids.get(last_col));
            let (Some(r1), Some(c1), Some(r2), Some(c2)) = corners else { continue };
            let id = self.fresh(1)?;
            self.apply(&Op::SetRegion { id, grid, r1: *r1, c1: *c1, r2: *r2, c2: *c2 })?;
            for (under_row, under_row_id) in row_ids.iter().enumerate().skip(row).take(cell.down) {
                for (under_col, under_col_id) in col_ids.iter().enumerate().skip(cell.col).take(cell.over) {
                    if (under_row, under_col) != (row, cell.col) {
                        let under = cell_id(grid, *under_row_id, *under_col_id);
                        self.set(under, ed_api::HIDDEN, AttrValue::Bool(true))?;
                    }
                }
            }
        }
        Ok(())
    }

    /// What an old cell said about itself besides what it held.
    fn cell_look(&mut self, holder: NodeId, old: &Value) -> Result<(), ImportError> {
        // The colour behind the cell, unless it is the white of the page, and where its content
        // stands in its room.
        let about = |name: &str| old.get("attrs").and_then(|attrs| attrs.get(name)).and_then(Value::as_str);
        // A cell of titles that said no colour was shown on the old editor's grey.
        let said = about("backgroundColor").and_then(color);
        let fill = said.or(titles(old).then_some(TITLES_BEHIND));
        if let Some(fill) = fill.filter(|fill| *fill != 0xFFFF_FFFF) {
            self.set(holder, table::FILL, AttrValue::Int(fill))?;
        }
        match about("verticalAlign") {
            Some("middle") => self.set(holder, table::ALIGN, word(table::MIDDLE))?,
            Some("bottom") => self.set(holder, table::ALIGN, word(table::BOTTOM))?,
            _ => {}
        }
        for name in languages::ON_CELL {
            if let Some(value) =
                old.get(LANGUAGE_SAYS).and_then(|says| says.get(name)).and_then(Value::as_str)
            {
                self.set(holder, name, word(value))?;
            }
        }
        Ok(())
    }

    /// What an old table said of itself as a whole, and what the old editor did with every table.
    fn table_says(&mut self, grid: NodeId, node: &Value, other: bool) -> Result<(), ImportError> {
        if other {
            self.set(grid, table::SIDE, word(table::OTHER))?;
        }
        // The colour its lines were drawn in, and whether its columns kept their widths.
        let about = |name: &str| node.get("attrs").and_then(|attrs| attrs.get(name));
        if let Some(line) = about("borderColor").and_then(Value::as_str).and_then(color) {
            self.set(grid, table::LINE_COLOR, AttrValue::Int(line))?;
        }
        if about("locked") == Some(&Value::Bool(true)) {
            self.set(grid, table::LOCKED, AttrValue::Bool(true))?;
        }
        // And it never ended a page inside a row.
        self.set(grid, table::ROWS_WHOLE, AttrValue::Bool(true))
    }

    fn table(&mut self, place: &mut Place, node: &Value) -> Result<Option<NodeId>, ImportError> {
        // What stands in a cell starts at the cell's top; the table stands under what is before it.
        let above = self.gap.take().unwrap_or(0.0);
        let old_rows = rows_of(node);
        let before = node.get("content").and_then(Value::as_array).map_or(0, Vec::len);
        self.report.joined_rows =
            self.report.joined_rows.saturating_add(before.saturating_sub(old_rows.len()));
        let rows = placed(&old_rows);
        // A cell another lay over held nothing in the old editor; one that does hold words is told.
        for _ in 0..covered_words(&old_rows) {
            self.left_out("the words of a cell another cell lay over");
        }
        let cols = rows.iter().flatten().map(|cell| cell.col.saturating_add(cell.over)).max().unwrap_or(0);
        if rows.is_empty() || cols == 0 {
            self.left_out("node table (without cells)");
            return Ok(None);
        }
        // A table's first column is at the side its page starts at; the old one may have said the other.
        let said = node.get("attrs").and_then(|attrs| attrs.get("dir")).and_then(Value::as_str);
        let other = matches!((said, self.rtl), (Some("ltr"), true) | (Some("rtl"), false));
        let grid = self.fresh(1)?;
        let pos = place.after.map_or(NodePos::FirstIn(place.holder), NodePos::After);
        let shape = Shape::Grid {
            cell: kind_id(&Name::new(table::CELL)),
            child: kind_id(&Name::new(paragraph::NODE)),
        };
        self.apply(&Op::InsertNode { id: grid, kind: kind_id(&Name::new(table::NODE)), shape, pos })?;
        place.after = Some(grid);
        // The old style sheet left a table no room of its own, and eleven pixels above and below
        // what a cell held.
        self.set(grid, table::SPACE_BEFORE, AttrValue::Int(units(above)))?;
        self.set(grid, table::SPACE_AFTER, AttrValue::Int(0))?;
        self.set(grid, table::PAD_DOWN, AttrValue::Int(units(11.0)))?;
        self.table_says(grid, node, other)?;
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
        for row_id in &row_ids {
            for col_id in &col_ids {
                self.apply(&Op::Materialise { grid, row: *row_id, col: *col_id })?;
            }
        }
        self.merged(grid, &rows, &row_ids, &col_ids)?;
        // A table whose every cell says it has no line on any side is drawn without lines.
        let bare = |cell: &Cell<'_>| {
            let said =
                |side: &str| cell.old.get("attrs").and_then(|attrs| attrs.get(side)).and_then(Value::as_str);
            ["borderTop", "borderBottom", "borderLeft", "borderRight"]
                .iter()
                .all(|side| said(side) == Some("none"))
        };
        if rows.iter().flatten().all(bare) {
            self.set(grid, table::LINES, word(table::NO_LINES))?;
        }
        // A row is no shorter than the old one said.
        for (height, row_id) in row_heights(node).into_iter().zip(&row_ids) {
            if let (Some(height), Some(col_id)) = (height, col_ids.first()) {
                self.set(cell_id(grid, *row_id, *col_id), table::HEIGHT, length(height))?;
            }
        }
        // Which columns have said how wide they are: the first cell that says so speaks for its column.
        let mut said = vec![false; cols];
        let shares = column_shares(node, cols, self.text_area());
        for (old, row_id) in rows.iter().zip(&row_ids) {
            for cell in old {
                let Some(col_id) = col_ids.get(cell.col) else { continue };
                let holder = cell_id(grid, *row_id, *col_id);
                for (under, under_id) in col_ids.iter().enumerate().skip(cell.col).take(cell.over) {
                    // The column's share of the table's room where the table says shares, as the old
                    // page laid it out; a cell's `colwidth` the old page never read, and neither is it here.
                    let width = shares.get(under).map(|part| Au(i32::try_from(*part).unwrap_or(i32::MAX)));
                    if let (Some(width), Some(false)) = (width, said.get(under)) {
                        self.set(cell_id(grid, *row_id, *under_id), table::WIDTH, length(width))?;
                        if let Some(said) = said.get_mut(under) {
                            *said = true;
                        }
                    }
                }
                self.cell_look(holder, cell.old)?;
                // The cell's first block is there already; what the old cell held is written after it
                // and the empty block taken away.
                let first = cell_child_id(grid, *row_id, *col_id);
                let mut inside = Place { holder, after: Some(first) };
                let before = self.report.blocks;
                // The old editor showed the words of a cell of titles bold.
                let mut setting = Setting::in_cell();
                if titles(cell.old) {
                    let bold = (prop_key(&Name::new(marks::BOLD), true), Some(AttrValue::Bool(true)));
                    setting.text = setting.text.with(&[bold]);
                }
                self.blocks(&mut inside, cell.old.get("content"), &setting)?;
                if self.report.blocks > before {
                    let mut elems = ed_api::base::IdRangeSet::new();
                    elems.insert_id(first);
                    let op = self.fresh(1)?;
                    self.apply(&Op::Delete { op, elems })?;
                }
            }
        }
        Ok(Some(grid))
    }
}

/// How many cells of an old table lie under a cell merged over them the old editor's own way and
/// still hold words: such cells are no cells here, and their words are not seen in either editor.
fn covered_words(rows: &[Vec<Value>]) -> usize {
    let said = |old: &Value, name: &str| {
        let found = old.get("attrs").and_then(|attrs| attrs.get(name)).and_then(Value::as_str);
        found.filter(|found| !found.is_empty()).map(str::to_owned)
    };
    let reaches = |old: &Value| {
        old.get("attrs").and_then(|attrs| attrs.get("rmMergeOrigin")) == Some(&Value::Bool(true))
    };
    let over: BTreeSet<String> =
        rows.iter().flatten().filter(|old| reaches(old)).filter_map(|old| said(old, "rmCellId")).collect();
    let worded = |old: &&Value| {
        let mut words = String::new();
        gather(old, &mut words);
        !words.trim().is_empty() && said(old, "rmMergedTo").is_some_and(|origin| over.contains(&origin))
    };
    rows.iter().flatten().filter(worded).count()
}

/// How wide each column of an old table is where the table says its columns' shares of its room
/// (`columnSize`, in hundredths): shares of `room`. Nothing where it says none, or not one for each
/// column — the old editor then gave every column the same.
fn column_shares(table: &Value, cols: usize, room: i64) -> Vec<i64> {
    let said = table.get("attrs").and_then(|attrs| attrs.get("columnSize")).and_then(Value::as_array);
    let shares: Vec<f64> = said.map_or(&[][..], Vec::as_slice).iter().filter_map(Value::as_f64).collect();
    let all: f64 = shares.iter().sum();
    if shares.len() != cols || shares.iter().any(|share| *share <= 0.0) || all <= 0.0 {
        return Vec::new();
    }
    #[expect(clippy::cast_possible_truncation, clippy::cast_precision_loss, reason = "lengths on a sheet")]
    shares.iter().map(|share| (room as f64 * share / all).round() as i64).collect()
}

/// The grey the old editor showed behind a cell of titles that said no colour of its own.
const TITLES_BEHIND: i64 = table::TITLES_FILL;

/// Whether an old cell is a cell of titles: the old editor showed those on grey, their words bold.
fn titles(cell: &Value) -> bool {
    kind_of(cell) == "tableHeader"
}

/// The least height each row of an old table said, in the order `rows_of` gives the rows.
fn row_heights(table: &Value) -> Vec<Option<Au>> {
    let rows = table.get("content").and_then(Value::as_array).map_or(&[][..], Vec::as_slice);
    rows.iter().map(|row| pixels(row.get("attrs").and_then(|attrs| attrs.get("height")))).collect()
}

/// An old cell and where it stands in the new table.
struct Cell<'a> {
    old: &'a Value,
    /// The column it starts in, and how many columns and rows it lies over.
    col: usize,
    over: usize,
    down: usize,
}

/// Where each old cell stands. The old editor wrote a cell that lay over several columns or rows once,
/// and nothing for the places it lay over: the cells after it stand further along, and the cells of the
/// rows below skip the columns it reached down into. No cell lies over a place another lies over, and
/// none reaches below the last row.
///
/// Cells merged in the old editor itself were written another way: every place kept its cell, the
/// first saying how far it reached (`rmMergeOrigin`, `rmColspan`, `rmRowspan`) and the others, left
/// empty, which cell lay over them (`rmMergedTo`). Those others are not cells here.
fn placed(rows: &[Vec<Value>]) -> Vec<Vec<Cell<'_>>> {
    let about = |old: &Value, name: &str| old.get("attrs").and_then(|attrs| attrs.get(name)).cloned();
    let reaches = |old: &Value| about(old, "rmMergeOrigin").and_then(|said| said.as_bool()) == Some(true);
    let named = |old: &Value, name: &str| {
        about(old, name).and_then(|said| said.as_str().filter(|said| !said.is_empty()).map(str::to_owned))
    };
    let over: BTreeSet<String> =
        rows.iter().flatten().filter(|old| reaches(old)).filter_map(|old| named(old, "rmCellId")).collect();
    let under = |old: &Value| named(old, "rmMergedTo").is_some_and(|origin| over.contains(&origin));
    // For each column, how many rows from the current one on a cell from above still lies over.
    let mut taken: Vec<usize> = Vec::new();
    let mut all = Vec::new();
    for (at, row) in rows.iter().enumerate() {
        let mut cells = Vec::new();
        let mut col = 0usize;
        for old in row.iter().filter(|old| !under(old)) {
            while taken.get(col).is_some_and(|rows| *rows > 0) {
                col = col.saturating_add(1);
            }
            let attrs = old.get("attrs");
            let count = |name: &str, most: u64| {
                let read = |name: &str| attrs.and_then(|attrs| attrs.get(name)).and_then(Value::as_u64);
                // A cell that reaches the old editor's own way says so under another name.
                let other = if name == "colspan" { "rmColspan" } else { "rmRowspan" };
                let own = if reaches(old) { read(other) } else { None };
                let said = read(name).unwrap_or(1).max(own.unwrap_or(1));
                usize::try_from(said.clamp(1, most)).unwrap_or(1)
            };
            // Over as many columns as it says, as far as no cell from above is in the way.
            let free = (col..).take_while(|col| taken.get(*col).is_none_or(|rows| *rows == 0));
            let over = free.take(count("colspan", 64)).count().max(1);
            let down = count("rowspan", 1000).min(rows.len().saturating_sub(at));
            cells.push(Cell { old, col, over, down });
            if taken.len() < col.saturating_add(over) {
                taken.resize(col.saturating_add(over), 0);
            }
            for rows in taken.iter_mut().skip(col).take(over) {
                *rows = down;
            }
            col = col.saturating_add(over);
        }
        for rows in &mut taken {
            *rows = rows.saturating_sub(1);
        }
        all.push(cells);
    }
    all
}

/// The bytes a text stands for that is written with the 64 letters a picture inside a document is
/// written with; `None` if a letter is none of them.
fn unwritten(text: &str) -> Option<Vec<u8>> {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut bytes = Vec::new();
    let (mut held, mut bits) = (0u32, 0u32);
    for letter in text.bytes().filter(|letter| *letter != b'=') {
        let value = u32::try_from(LETTERS.iter().position(|known| *known == letter)?).ok()?;
        held = (held << 6) | value;
        bits = bits.saturating_add(6);
        if bits >= 8 {
            bits = bits.saturating_sub(8);
            bytes.push(u8::try_from((held >> bits) & 0xFF).ok()?);
        }
    }
    Some(bytes)
}

/// The bytes of a picture that is written into a document itself (`data:image/…;base64,`): what a
/// program that draws the document's pages hands to whatever reads pictures.
pub fn picture_bytes(src: &str) -> Option<Vec<u8>> {
    let written = src.get(src.find(";base64,")?.saturating_add(8)..)?;
    ed_api::inline::picture_address(src).then(|| unwritten(written)).flatten()
}

/// A picture written into the old document, as this editor keeps it: one that is only a picture as it
/// is, and one that is a drawing of a single box of one colour — as Word's lines and bars arrive — as
/// that colour. Any other drawing is not kept: a drawing can hold more than a picture.
fn inside_picture(src: &str) -> Option<String> {
    // A drawing is written with or without the words that say it is one; either way it starts so.
    let written = src.strip_prefix("data:image/svg+xml;base64,").unwrap_or(src);
    if written.starts_with("PHN2Zy") {
        let drawing = String::from_utf8(unwritten(written)?).ok()?;
        let one_box =
            drawing.matches('<').count() == 3 && drawing.contains("<rect ") && drawing.ends_with("</svg>");
        let colour = drawing.split("fill=\"#").nth(1)?.split('"').next()?;
        let whole = colour.len() == 6 && colour.bytes().all(|digit| digit.is_ascii_hexdigit());
        return (one_box && whole).then(|| format!("{}{}FF", image::FILL, colour.to_uppercase()));
    }
    ed_api::inline::picture_address(src).then(|| src.to_owned())
}

/// A saved answer uses commas between choices, but older labels may themselves
/// contain commas. Consume the longest complete label before trying a separator.
fn multi_parts(mut value: &str, choices: &[String]) -> Vec<String> {
    let mut parts = Vec::new();
    while !value.is_empty() {
        value = value.trim_start_matches(|letter: char| letter == ',' || letter.is_whitespace());
        let matched = choices
            .iter()
            .filter_map(|label| {
                let rest = value.strip_prefix(label.as_str())?.trim_start();
                (rest.is_empty() || rest.starts_with(',')).then_some((label, rest))
            })
            .max_by_key(|(label, _)| label.len());
        if let Some((label, rest)) = matched {
            parts.push(label.clone());
            value = rest;
        } else {
            let (part, rest) = value.split_once(',').unwrap_or((value, ""));
            let part = part.replace(field::BETWEEN, "");
            if !part.trim().is_empty() {
                parts.push(part.trim().to_owned());
            }
            value = rest;
        }
    }
    parts
}

/// The choices of an old field that was chosen from, with `|` between them, and its value written
/// the same way. The old editor kept the choices as a list in the field's settings — words, or
/// things with a `label` or a `value` — and what was chosen of several with `,` between. A value
/// that is none of the choices is one more choice, so that it stays one the field may hold —
/// unless the field lets its filler write words of their own, which it then still does.
fn chosen(kind: &str, settings: Option<&Value>, value: String) -> (String, String) {
    if !matches!(kind, "choice" | "single" | "multi") {
        return (String::new(), value);
    }
    let said = settings.and_then(|settings| settings.get("options")).and_then(Value::as_array);
    let mut choices: Vec<String> = Vec::new();
    let add = |choices: &mut Vec<String>, choice: &str| {
        let choice: String = choice.chars().filter(|c| !c.is_control() && *c != field::BETWEEN).collect();
        let choice = choice.trim().to_owned();
        if !choice.is_empty() && !choices.contains(&choice) && choices.len() < 100 {
            choices.push(choice);
        }
    };
    for option in said.map_or(&[][..], Vec::as_slice) {
        let word = ["label", "value", "name", "text"]
            .iter()
            .find_map(|name| option.get(name).and_then(Value::as_str))
            .or_else(|| option.as_str());
        if let Some(word) = word {
            add(&mut choices, word);
        }
    }
    let between = field::BETWEEN.to_string();
    let clean = |one: &str| one.replace(field::BETWEEN, "").trim().to_owned();
    if choices.is_empty() {
        return (String::new(), value);
    }
    let parts = if kind == "multi" {
        multi_parts(&value, &choices)
    } else {
        Some(clean(&value)).filter(|one| !one.is_empty()).into_iter().collect()
    };
    // Where the field let its filler write words of their own it still does (`field-other`), and
    // those words are no choice.
    let other = settings.and_then(|settings| settings.get("allowOther")) == Some(&Value::Bool(true));
    let mut picked: Vec<String> = Vec::new();
    for part in parts {
        if !other {
            add(&mut choices, &part);
        }
        if !picked.contains(&part) {
            picked.push(part);
        }
    }
    (choices.join(&between), picked.join(&between))
}

/// The address a picture of the old document is kept under here: one on the web or on the
/// application's own server as it is, one written into the document as `inside_picture` keeps it,
/// and one the old editor knew only by the name of a kept file as `/media/<name>` — an address of
/// the application's own, which it answers or turns into another where it hands pictures over.
fn address(src: &str) -> Option<String> {
    let named = src.len() == 36
        && src.bytes().enumerate().all(|(at, byte)| {
            if [8, 13, 18, 23].contains(&at) { byte == b'-' } else { byte.is_ascii_hexdigit() }
        });
    if named {
        return Some(format!("/media/{}", src.to_ascii_lowercase()));
    }
    if src.starts_with("data:") {
        return inside_picture(src);
    }
    ed_api::inline::picture_address(src).then(|| src.to_owned())
}

fn kind_of(node: &Value) -> &str {
    node.get("type").and_then(Value::as_str).unwrap_or("")
}

/// Whether two rows of text set side by side are one table: of one part, as many columns, as wide.
fn same_columns(row: &Value, first: &Value) -> bool {
    let said = |node: &Value, name: &str| node.get("attrs").and_then(|attrs| attrs.get(name)).cloned();
    let count = |node: &Value| node.get("content").and_then(Value::as_array).map_or(0, Vec::len);
    count(row) == count(first)
        && ["section", "widths"].iter().all(|name| said(row, name) == said(first, name))
}

/// How the room of a row of text set side by side is shared: the narrow column takes a third.
fn column_weights(row: &Value) -> Vec<u32> {
    let count = row.get("content").and_then(Value::as_array).map_or(0, Vec::len);
    match (count, row.get("attrs").and_then(|attrs| attrs.get("widths")).and_then(Value::as_str)) {
        (2, Some("narrow-start")) => vec![1, 2],
        (2, Some("narrow-end")) => vec![2, 1],
        _ => vec![1; count],
    }
}

/// Where a cell of one language, made a table's cell, keeps what it said of its language.
const LANGUAGE_SAYS: &str = "ed-languages";

/// What an old node said of itself, as words.
fn said<'a>(node: &'a Value, name: &str) -> Option<&'a str> {
    node.get("attrs").and_then(|attrs| attrs.get(name)).and_then(Value::as_str)
}

/// A cell of one language as a table's cell, `show` being what its row shows where it is the
/// row's first: a block of it with no letter to read its way from reads as its language does, as
/// it did in the old editor.
fn language_cell(cell: &Value, show: Option<&str>) -> Value {
    let lang = said(cell, "lang").unwrap_or("ar");
    let mut says = serde_json::Map::new();
    let olds = [
        (languages::FROM, "translatedFrom"),
        (languages::SOURCE_DIGEST, "sourceDigest"),
        (languages::OWN_DIGEST, "ownDigest"),
    ];
    for (name, old) in olds {
        if let Some(value) = said(cell, old) {
            says.insert(name.to_owned(), Value::from(value));
        }
    }
    says.insert(languages::LANG.to_owned(), Value::from(lang));
    if let Some(show) = show {
        says.insert(languages::SHOW.to_owned(), Value::from(show));
    }
    let mut made = cell.clone();
    if let Some(object) = made.as_object_mut() {
        object.insert("type".to_owned(), Value::from("tableCell"));
        object.insert(LANGUAGE_SAYS.to_owned(), Value::Object(says));
        if let (Some(rtl), Some(blocks)) = (languages::rtl(lang), object.get_mut("content")) {
            read_as(blocks, if rtl { "rtl" } else { "ltr" });
        }
    }
    made
}

/// Give every block of text under `node` that says no way of its own, and has no letter to read
/// one from, the way `dir`.
fn read_as(node: &mut Value, dir: &str) {
    if let Some(blocks) = node.as_array_mut() {
        for block in blocks {
            read_as(block, dir);
        }
        return;
    }
    if matches!(kind_of(node), "paragraph" | "heading" | "clauseTitle") {
        let mut all = String::new();
        gather(node, &mut all);
        let stated = node.get("attrs").and_then(|attrs| attrs.get("dir")).and_then(Value::as_str);
        if !matches!(stated, Some("ltr" | "rtl"))
            && reads_rtl(&all).is_none()
            && let Some(object) = node.as_object_mut()
            && let Some(attrs) =
                object.entry("attrs").or_insert_with(|| Value::Object(serde_json::Map::new())).as_object_mut()
        {
            attrs.insert("dir".to_owned(), Value::from(dir));
        }
        return;
    }
    if let Some(content) = node.get_mut("content") {
        read_as(content, dir);
    }
}

/// A kind of old node that stands in a line of text.
fn is_inline(kind: &str) -> bool {
    matches!(kind, "text" | "hardBreak" | "variable")
}

fn is_cell(kind: &str) -> bool {
    matches!(kind, "tableCell" | "tableHeader" | "parallelCell")
}

/// The tallest height of lines the text of a block says for itself, where any of it says one.
fn said_on_text(block: &Value) -> Option<f64> {
    let parts = block.get("content").and_then(Value::as_array)?;
    let marks = parts.iter().filter_map(|part| part.get("marks").and_then(Value::as_array)).flatten();
    marks
        .filter(|mark| kind_of(mark) == "textStyle")
        .filter_map(|mark| mark.get("attrs").and_then(|attrs| attrs.get("lineHeight")))
        .filter_map(|said| said.as_f64().or_else(|| said.as_str().and_then(|said| said.trim().parse().ok())))
        .filter(|lines| lines.is_finite())
        .reduce(f64::max)
}

/// The rows of an old table, each a list of cells, whatever the table really held: what stands where a
/// row should is a row of one cell, and what stands where a cell should is a cell. Text that stands
/// loose in a row goes into one cell together.
fn rows_of(table: &Value) -> Vec<Vec<Value>> {
    let children = |node: &Value| node.get("content").and_then(Value::as_array).cloned().unwrap_or_default();
    let cell = |content: Vec<Value>| serde_json::json!({ "type": "tableCell", "content": content });
    let mut rows: Vec<Vec<Value>> = Vec::new();
    // The name each row is known by to the rows split off it, where it has one.
    let mut names: Vec<Option<String>> = Vec::new();
    for child in children(table) {
        if !matches!(kind_of(&child), "tableRow" | "parallelRow") {
            rows.push(vec![cell(vec![child])]);
            continue;
        }
        let mut cells: Vec<Value> = Vec::new();
        let mut loose: Vec<Value> = Vec::new();
        for part in children(&child) {
            if is_inline(kind_of(&part)) {
                loose.push(part);
                continue;
            }
            if !loose.is_empty() {
                cells.push(cell(std::mem::take(&mut loose)));
            }
            cells.push(if is_cell(kind_of(&part)) { part } else { cell(vec![part]) });
        }
        if !loose.is_empty() {
            cells.push(cell(loose));
        }
        // A row the old editor split off a cell taller than its page goes back under the row it was
        // split from, cell by cell; one that no longer fits that row stays a row of its own.
        let about = |row: &Value, name: &str| {
            row.get("attrs").and_then(|attrs| attrs.get(name)).and_then(Value::as_str).map(str::to_owned)
        };
        let origin = about(&child, "rmLinkedTo")
            .and_then(|wanted| names.iter().position(|name| name.as_deref() == Some(wanted.as_str())))
            .and_then(|at| rows.get_mut(at))
            .filter(|origin| origin.len() == cells.len());
        if let Some(origin) = origin {
            for (into, from) in origin.iter_mut().zip(cells) {
                let more = children(&from);
                if let Some(held) = into.get_mut("content").and_then(Value::as_array_mut) {
                    held.extend(more);
                } else if let Some(cell) = into.as_object_mut() {
                    cell.insert("content".to_owned(), Value::Array(more));
                }
            }
            continue;
        }
        names.resize(rows.len(), None);
        names.push(about(&child, "rmRowId"));
        rows.push(cells);
    }
    rows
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

/// The words of an old document's blocks as one line, a space between two blocks, no longer than a
/// clause's explanation may be.
fn lines(old: &Value) -> String {
    let mut all = String::new();
    for block in old.get("content").and_then(Value::as_array).map_or(&[][..], Vec::as_slice) {
        let mut words = String::new();
        gather(block, &mut words);
        let words: String = words.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
        if !words.trim().is_empty() {
            if !all.is_empty() {
                all.push(' ');
            }
            all.push_str(words.trim());
        }
    }
    let mut end = all.len().min(20_000);
    while !all.is_char_boundary(end) {
        end = end.saturating_sub(1);
    }
    all.truncate(end);
    all
}

/// The fields the old editor kept on the cover of a document, as it kept them: the cover is the
/// application's own page (it draws it and sends it as a picture where a file is made), so its
/// fields are the application's to draw and fill there — the import leaves them out of the
/// document and says so; this hands them over, each with its place on the cover in the old
/// page's pixels.
pub fn cover_fields(json: &str) -> Vec<Value> {
    let old: Value = serde_json::from_str(json).unwrap_or(Value::Null);
    let fields = old.get("attrs").and_then(|attrs| attrs.get("blockVariables")).and_then(Value::as_array);
    let on_cover = |field: &&Value| field.get("surface").and_then(Value::as_str) == Some("cover");
    fields.map_or_else(Vec::new, |fields| fields.iter().filter(on_cover).cloned().collect())
}

/// A clause's wording as the old editor kept it — its blocks, or a document of them — as HTML
/// with its looks, lists, tables and fields: what `put-clause-wording` takes. None for what
/// holds no blocks or cannot be read.
pub fn wording_html(body: &Value) -> Option<String> {
    let blocks = body.as_array().or_else(|| body.get("content").and_then(Value::as_array))?;
    if blocks.is_empty() || blocks.len() > 2000 {
        return None;
    }
    let whole = serde_json::json!({ "type": "doc", "content": blocks });
    let (doc, _) = import(&whole.to_string()).ok()?;
    let registry = registry()?;
    let inch = Au::points(72);
    let sheet = ed_api::layout::Geometry {
        width: Au::points(595),
        height: Au::points(842),
        top: inch,
        bottom: inch,
        start: inch,
        end: inch,
        rtl: false,
    };
    Some(ed_html::write(&registry.prose(&doc, sheet).body))
}

/// The registry of the product's plugins, to check what was made against.
pub fn registry() -> Option<Registry> {
    Registry::build(&plugins()).ok()
}

/// Where the ids of what a document is made of start: at a place of its own for each old
/// document, by what it says — so that two documents read in by themselves, as two versions the
/// old editor stored are, share no id and are never taken for one document's two states. The
/// same old document read twice is made of the same ids.
fn first_counter(json: &str) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in json.bytes() {
        hash = (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
    }
    // Forty bits of it, with room after each place for a document's own ids.
    (hash >> 24).saturating_mul(128).saturating_add(2)
}

/// Make a document of this editor from the JSON of a document of the old one.
pub fn import(json: &str) -> Result<(Document, Report), ImportError> {
    import_in(json, None)
}

/// As [`import`], with the fonts the document will be set in: what floated over the old pages
/// is put on the page it stood on by where the blocks stand in those fonts. Without fonts the
/// blocks are placed by letters of a usual width, and a page may be the one before or after.
pub fn import_in(
    json: &str,
    fonts: Option<Arc<ed_api::inline::Fonts>>,
) -> Result<(Document, Report), ImportError> {
    let old: Value = serde_json::from_str(json).map_err(|_| ImportError::NotADocument)?;
    if old.get("type").and_then(Value::as_str) != Some("doc") {
        return Err(ImportError::NotADocument);
    }
    let actor = ActorId::new(FOUNDER);
    let root = ElemId::new(actor, 1).map_err(|_| ImportError::TooLarge)?;
    let doc = Document::new(root, kind_id(&Name::new(document::NODE)));
    let mut writer = Writer {
        doc,
        actor,
        counter: first_counter(json),
        report: Report::default(),
        fields: BTreeSet::new(),
        clauses: BTreeSet::new(),
        optional: BTreeSet::new(),
        names: BTreeSet::new(),
        story: None,
        sections: Vec::new(),
        pdf_pages: BTreeMap::new(),
        loose: Vec::new(),
        loose_fields: Vec::new(),
        pdf_sheet: pdf_sheet(&old),
        pdf_own_before: false,
        pdf_sheets: pdf_sheets(&old),
        fonts,
        floated: BTreeMap::new(),
        rtl: page_rtl(&old),
        gap: None,
    };
    let mut place = Place { holder: root, after: None };
    // The first block stood as far under the top of its page as its kind asks to stand under a
    // block: the old page had something before it that was not seen.
    let first = old.get("content").and_then(Value::as_array).and_then(|blocks| blocks.first());
    writer.gap = first.map(|first| margins(first).top);
    // The sheet first: what is as wide as a share of the text's room is measured on it.
    writer.sheet(root, old.get("attrs").unwrap_or(&Value::Null))?;
    writer.blocks(&mut place, old.get("content"), &Setting::of_page())?;
    writer.gap = None;
    // A document always has a block to write in.
    if place.after.is_none() {
        writer.block(&mut place, paragraph::NODE, &Setting::default())?;
    }
    for (name, kind) in [("wordPageHeader", document::PAGE_HEAD), ("wordPageFooter", document::PAGE_FOOT)] {
        if let Some(story) =
            old.get("attrs").and_then(|attrs| attrs.get(name)).filter(|story| story.is_object())
        {
            writer.story(root, kind, story)?;
        }
    }
    writer.page_ends(root, old.get("attrs"))?;
    // Last, when every block is written: what floats is put where the blocks stand.
    writer.floating(&old)?;
    Ok((writer.doc, writer.report))
}
