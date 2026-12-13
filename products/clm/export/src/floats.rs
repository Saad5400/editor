//! What floats from a block here, written where the old editor kept it: among the document's own
//! attributes, each thing with the page it stands on and how far from that page's corner.

use std::collections::BTreeMap;
use std::sync::Arc;

use ed_api::base::Au;
use ed_api::display::Rect;
use ed_api::model::{AttrValue, Document, NodeId, Props};
use ed_api::{Registry, inline::Fonts};
use ed_product_clm::{document, field, image, paragraph, plugins};
use serde_json::{Map, Value, json};

use crate::{Floating, Walk, count, exact, number, pixels, reads_rtl, said, text, word};

/// Between two pages of the old editor, in this editor's units: thirty pixels.
const OLD_GAP: i64 = 30 * 48;

/// Where each block of text stands when the document is laid out: its page, counted from nought,
/// and its box there. As the import lays a document out to place what floats.
fn stands(doc: &Document, fonts: Option<&Arc<Fonts>>) -> (usize, BTreeMap<NodeId, (usize, Rect)>) {
    let Ok(registry) = Registry::build(&plugins()) else {
        return (0, BTreeMap::new());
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
    (pages.pages().len(), blocks.filter_map(|block| pages.frame(block).map(|found| (block, found))).collect())
}

/// A share of a length, as the old editor kept places and sizes on a page.
fn share(part: i64, of: i64) -> f64 {
    if of <= 0 {
        return 0.0;
    }
    (exact(part) / exact(of)).clamp(0.0, 1.0)
}

/// The length a share kept in old settings stands for, as the import reads it.
fn length(settings: &Map<String, Value>, name: &str, of: i64) -> Option<i64> {
    let share = settings.get(name).and_then(Value::as_f64)?;
    #[allow(clippy::cast_possible_truncation, reason = "a share of a sheet")]
    let units = (share.clamp(0.0, 1.0) * exact(of)).round() as i64;
    Some(units)
}

/// Where something stands on the pages: its page, counted from nought, how far across and down
/// from that page's corner, and its sides; all on a page as large as `of`.
#[derive(Clone, Copy)]
struct Stood {
    page: i64,
    at: (i64, i64),
    sides: (i64, i64),
    of: (i64, i64),
}

impl Stood {
    /// The old settings with the place written into them, unless what they say already is this
    /// place: then they stay as the application kept them. `sized`: the sides are said too.
    fn settled(self, settings: &mut Map<String, Value>, sized: bool) {
        let kept = settings.get("page").and_then(Value::as_i64).map(|page| page.saturating_sub(1));
        let place =
            (length(settings, "relativeXPct", self.of.0), length(settings, "relativeYPct", self.of.1));
        let sides = (length(settings, "widthPct", self.of.0), length(settings, "heightPct", self.of.1));
        let same = kept == Some(self.page)
            && place == (Some(self.at.0), Some(self.at.1))
            && (!sized || sides == (Some(self.sides.0), Some(self.sides.1)));
        if same {
            return;
        }
        settings.insert("page".to_owned(), json!(self.page.saturating_add(1)));
        settings.insert("relativeXPct".to_owned(), json!(share(self.at.0, self.of.0)));
        settings.insert("relativeYPct".to_owned(), json!(share(self.at.1, self.of.1)));
        settings.insert("widthPct".to_owned(), json!(share(self.sides.0, self.of.0)));
        settings.insert("heightPct".to_owned(), json!(share(self.sides.1, self.of.1)));
    }

    /// How far from the first page's corner the old editor kept it, in whole pixels: across, and
    /// down through every page and gap before its own — or, `alone`, from its own page's corner,
    /// as it kept what stands on a page of a PDF. Read again, its place is what its settings say.
    fn far(self, alone: bool) -> (Value, Value) {
        let before = if alone { 0 } else { self.page.saturating_mul(self.of.1.saturating_add(OLD_GAP)) };
        let whole = |units: i64| json!(units.saturating_add(24).div_euclid(48));
        (whole(self.at.0), whole(before.saturating_add(self.at.1)))
    }

    /// What things that float are put in order by: down the pages, then across.
    fn order(self) -> (i64, i64, i64) {
        (self.page, self.at.1, self.at.0)
    }
}

/// What floats, in the order it is written in: each with its place and its name, to tell two
/// at one place apart always the same way.
type Placed = Vec<((i64, i64, i64), String, Value)>;

fn sorted(mut placed: Placed) -> Value {
    placed.sort_by(|a, b| (a.0, &a.1).cmp(&(b.0, &b.1)));
    Value::Array(placed.into_iter().map(|(.., written)| written).collect())
}

impl Walk<'_> {
    /// The old page in this editor's units: the sheet the document says, or an A4 sheet as the
    /// old editor drew one.
    fn old_page(&self) -> (i64, i64) {
        let root = self.doc.root();
        let side = |name: &str, usual: i64| count(root, name).filter(|side| *side > 0).unwrap_or(usual);
        (side(document::PAGE_WIDTH, 794 * 48), side(document::PAGE_HEIGHT, 1123 * 48))
    }

    /// Whether the lines of a block start at the right: what it says, or what its words show.
    fn rtl_of(&self, block: NodeId) -> bool {
        let stated = self.doc.node(block).and_then(|node| {
            said(&node, paragraph::DIRECTION)
                .filter(|dir| matches!(*dir, "ltr" | "rtl"))
                .map(|dir| dir == "rtl")
        });
        stated.or_else(|| reads_rtl(&self.doc.text(block).unwrap_or_default())).unwrap_or(self.rtl)
    }

    /// Where on the pages something stands that floats from a block: `far` from the block's
    /// corner, `sides` large. None where the block stands nowhere.
    fn stood(
        &self,
        stands: &BTreeMap<NodeId, (usize, Rect)>,
        block: NodeId,
        far: (i64, i64),
        sides: (i64, i64),
    ) -> Option<Stood> {
        let (page, frame) = stands.get(&block)?;
        let of = self.old_page();
        let (left, top) = (i64::from(frame.x.0), i64::from(frame.y.0));
        let across = if self.rtl_of(block) {
            left.saturating_add(i64::from(frame.width.0)).saturating_sub(far.0).saturating_sub(sides.0)
        } else {
            left.saturating_add(far.0)
        };
        let at = (across.clamp(0, of.0), top.saturating_add(far.1).clamp(0, of.1));
        Some(Stood { page: i64::try_from(*page).unwrap_or(0), at, sides, of })
    }

    /// A field that floats, as the old editor kept one among the document's attributes.
    fn field(
        &self,
        pages: usize,
        stands: &BTreeMap<NodeId, (usize, Rect)>,
        floating: &Floating,
    ) -> ((i64, i64, i64), Value) {
        let props = &floating.props;
        let mut attrs = text::variable(props);
        attrs.insert("display".to_owned(), json!("block"));
        let side = |name: &str| number(props, name, false).unwrap_or(0);
        let far = (side(field::X), side(field::Y));
        // A field that says no size is as large as its kind usually is.
        let usual = field::usual(word(props, field::KIND, false));
        let or_usual = |name: &str, usual: i64| number(props, name, false).unwrap_or(usual);
        let sides = (or_usual(field::WIDTH, usual.0), or_usual(field::HEIGHT, usual.1));
        // On a page of a PDF it stands at shares of the page's own picture.
        let stood = match self.pages.get(&floating.block) {
            Some((page, (left, top, wide, tall))) => Some(Stood {
                page: i64::try_from(*page).unwrap_or(1).saturating_sub(1),
                at: (far.0.saturating_sub(*left), far.1.saturating_sub(*top)),
                sides,
                of: (*wide, *tall),
            }),
            None if props.get(crate::prop_named(field::PAGE_RELATIVE, false))
                == Some(&AttrValue::Bool(true)) =>
            {
                stands.get(&floating.block).map(|(page, _)| Stood {
                    page: number(props, field::SHEET_INDEX, false)
                        .filter(|n| usize::try_from(*n).is_ok_and(|i| i < pages))
                        .unwrap_or_else(|| i64::try_from(*page).unwrap_or(0)),
                    at: far,
                    sides,
                    of: self.old_page(),
                })
            }
            None => self.stood(stands, floating.block, far, sides),
        };
        let Some(stood) = stood else {
            attrs.insert("x".to_owned(), pixels(far.0));
            attrs.insert("y".to_owned(), pixels(far.1));
            return ((0, far.1, far.0), Value::Object(attrs));
        };
        let on_pdf = self.pages.contains_key(&floating.block);
        if let Some(Value::Object(settings)) = attrs.get_mut("settings") {
            stood.settled(settings, on_pdf);
        }
        let (x, y) = stood.far(on_pdf);
        attrs.insert("x".to_owned(), x);
        attrs.insert("y".to_owned(), y);
        (stood.order(), Value::Object(attrs))
    }

    /// A picture that floats, as the old editor kept one among the document's attributes.
    fn picture(
        &self,
        stands: &BTreeMap<NodeId, (usize, Rect)>,
        floating: &Floating,
    ) -> ((i64, i64, i64), Map<String, Value>) {
        let props: &Props = &floating.props;
        let mut attrs = text::picture(props);
        let side = |name: &str| number(props, name, false).unwrap_or(0);
        let far = (side(image::X), side(image::Y));
        let sides = (side(image::WIDTH), side(image::HEIGHT));
        let Some(stood) = self.stood(stands, floating.block, far, sides) else {
            attrs.insert("x".to_owned(), pixels(far.0.max(0)));
            attrs.insert("y".to_owned(), pixels(far.1.max(0)));
            return ((0, far.1, far.0), attrs);
        };
        let mut settings = Map::new();
        stood.settled(&mut settings, false);
        let (x, y) = stood.far(false);
        attrs.insert("x".to_owned(), x);
        attrs.insert("y".to_owned(), y);
        attrs.insert("settings".to_owned(), Value::Object(settings));
        (stood.order(), attrs)
    }

    /// How large the pages of a contract that is a PDF are, in points, where the document says:
    /// one sheet for all, and each page's own where they are not all one.
    fn pdf_sheets(&self, attrs: &mut Map<String, Value>) {
        let root = self.doc.root();
        let points = |units: i64| exact(units) / 64.0;
        if let (Some(wide), Some(tall)) =
            (count(root, document::PAGE_WIDTH), count(root, document::PAGE_HEIGHT))
        {
            attrs.insert("pdfSheet".to_owned(), json!({ "width": points(wide), "height": points(tall) }));
        }
        let Some(each) = said(root, document::PAGE_SHEETS) else {
            return;
        };
        let size = |page: &str| {
            let (wide, tall) = page.split_once('x')?;
            let (wide, tall) = (wide.parse::<f64>().ok()?, tall.parse::<f64>().ok()?);
            Some(json!({ "width": wide, "height": tall }))
        };
        let sheets: Vec<Value> = each.split(';').map(|page| size(page).unwrap_or(Value::Null)).collect();
        attrs.insert("pdfSheets".to_owned(), Value::Array(sheets));
    }
}

/// Write what floats among the document's attributes: its fields (`blockVariables`), its
/// pictures (`floatingImages`), and for a contract that is a PDF the size of its pages.
pub(crate) fn write(walk: &Walk<'_>, fonts: Option<&Arc<Fonts>>, attrs: &mut Map<String, Value>) {
    // The document is laid out only where something floats on pages of its own.
    let laid = !walk.pictures.is_empty()
        || walk.fields.iter().any(|floating| !walk.pages.contains_key(&floating.block));
    let (pages, stands) = if laid { stands(walk.doc, fonts) } else { (0, BTreeMap::new()) };
    let mut fields: Placed = Vec::new();
    for floating in &walk.fields {
        let (order, written) = walk.field(pages, &stands, floating);
        let name = word(&floating.props, field::FIELD, false).unwrap_or("").to_owned();
        fields.push((order, name, written));
    }
    attrs.insert("blockVariables".to_owned(), sorted(fields));
    let mut pictures: Placed = Vec::new();
    for floating in &walk.pictures {
        let (order, written) = walk.picture(&stands, floating);
        let src = written.get("src").and_then(Value::as_str).unwrap_or("").to_owned();
        pictures.push((order, src, Value::Object(written)));
    }
    let mut pictures = sorted(pictures);
    for (at, picture) in pictures.as_array_mut().into_iter().flatten().enumerate() {
        if let Some(picture) = picture.as_object_mut() {
            picture.insert("id".to_owned(), json!(format!("floating-image-{}", at.saturating_add(1))));
        }
    }
    attrs.insert("floatingImages".to_owned(), pictures);
    if !walk.pages.is_empty() {
        walk.pdf_sheets(attrs);
    }
}
