//! The real plugins on real pages: the document's text, shaped with real fonts, in lines, drawn.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::too_many_lines,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    reason = "test code"
)]

use std::fmt::Write as _;
use std::sync::{Arc, OnceLock};

use ed_api::inline::{Fonts, TextPiece};
use ed_api::{Applied, Args, CommandError, Name, Plugin, Registry, Selection, attr_key, kind_id};
use ed_base::Affinity;
use ed_base::{ActorId, Au, ElemId};
use ed_display::{Color, Item, List};
use ed_engine::{Editor, Motion, Ran, Replica, View};
use ed_layout::{Fragment, Geometry, Hit, Page, Paginator, Policy, Resources, Step as Go, paint};
use ed_model::{AllowAll, AttrValue, Document, Fail, NodeId, NodePos, Op, Shape, Side};
use ed_product_clm::{
    clause, comment, document, editing, field, heading, image, list, marks, paragraph, paste, plugins, quote,
    rule, suggest, table,
};
use ed_testkit::{Toy, text_blocks};
use ed_text::{Base, Break, Font, Span, Style, next_line, shape};
use proptest::prelude::*;
use proptest::sample::Index;

fn cases(default: u32) -> u32 {
    std::env::var("ED_CASES").ok().and_then(|value| value.parse().ok()).unwrap_or(default)
}

fn id(actor: u64, counter: u64) -> ElemId {
    ElemId::new(ActorId::new(actor), counter).unwrap()
}

fn int(value: i64) -> AttrValue {
    AttrValue::Int(value)
}

fn word(value: &str) -> AttrValue {
    AttrValue::Str(Arc::from(value))
}

fn pt(points: i32) -> Au {
    Au::points(points)
}

fn font(file: &str) -> Arc<Font> {
    let path = format!("{}/../../fixtures/fonts/{file}", env!("CARGO_MANIFEST_DIR"));
    Font::new(std::fs::read(path).unwrap()).unwrap()
}

/// Latin and Arabic.
fn files() -> &'static (Arc<Font>, Arc<Font>) {
    static FONTS: OnceLock<(Arc<Font>, Arc<Font>)> = OnceLock::new();
    FONTS.get_or_init(|| (font("CrimsonText-Regular.ttf"), font("Amiri-Regular.ttf")))
}

/// Every text falls back to the Latin font and then the Arabic one. The family `two` has the Latin file
/// as its regular font and the Arabic file as its bold one, so that the two can be told apart.
fn book() -> Arc<Fonts> {
    let (latin, arabic) = files();
    let mut fonts = Fonts::new();
    fonts.add("Crimson", false, false, Arc::clone(latin));
    fonts.add("Amiri", false, false, Arc::clone(arabic));
    fonts.add("Two", false, false, Arc::clone(latin));
    fonts.add("Two", true, false, Arc::clone(arabic));
    fonts.fall_back_to("crimson");
    fonts.fall_back_to("AMIRI");
    Arc::new(fonts)
}

fn sheet(width: i32, height: i32) -> Geometry {
    Geometry {
        width: pt(width),
        height: pt(height),
        top: pt(10),
        bottom: pt(10),
        start: pt(10),
        end: pt(10),
        rtl: false,
    }
}

const CARET: &str = "test-caret";
const PICK: &str = "test-pick";
const ACROSS: &str = "test-pick-across";
const DROP: &str = "test-drop";
const RAW_SIZE: &str = "test-raw-size";
const RAW_OBJECT: &str = "test-raw-object";
const NOTE: &str = "test-note";
const TYPING: &str = "test-typing";
const NOTHING: &str = "test-nothing";
const QUOTE: &str = "test-quote";
const ODD: &str = "test-odd";

fn block_at(doc: &Document, args: &Args) -> Result<NodeId, CommandError> {
    let index = usize::try_from(args.int("block")?).map_err(|_| Fail::Invalid)?;
    Ok(*text_blocks(doc).get(index).ok_or(Fail::Invalid)?)
}

/// What a test needs to write a document: commands the editing plugins will bring.
fn tools() -> Arc<dyn Plugin> {
    Toy::plugin(&Name::new("test-tools"), &[], &[], |r| {
        r.command(&Name::new(CARET), |tx, args| {
            let block = block_at(tx.doc(), args)?;
            tx.place_caret(block, u64::try_from(args.int("offset")?).map_err(|_| Fail::Invalid)?)?;
            Ok(Applied::Yes)
        })?;
        r.command(&Name::new(PICK), |tx, args| {
            let block = block_at(tx.doc(), args)?;
            let offset = |key| u64::try_from(args.int(key)?).map_err(|_| CommandError::Fail(Fail::Invalid));
            let anchor = tx.doc().anchor_at(block, offset("from")?, Side::Before).ok_or(Fail::Invalid)?;
            let head = tx.doc().anchor_at(block, offset("to")?, Side::After).ok_or(Fail::Invalid)?;
            tx.select(Some(Selection { anchor, head }));
            Ok(Applied::Yes)
        })?;
        r.command(&Name::new(ACROSS), |tx, args| {
            let blocks = text_blocks(tx.doc());
            let end = |block: &str, offset: &str, side| {
                let index = usize::try_from(args.int(block)?).map_err(|_| Fail::Invalid)?;
                let offset = u64::try_from(args.int(offset)?).map_err(|_| Fail::Invalid)?;
                let node = *blocks.get(index).ok_or(Fail::Invalid)?;
                tx.doc().anchor_at(node, offset, side).ok_or(CommandError::Fail(Fail::Invalid))
            };
            let anchor = end("block", "offset", Side::Before)?;
            let head = end("to-block", "to-offset", Side::After)?;
            tx.select(Some(Selection { anchor, head }));
            Ok(Applied::Yes)
        })?;
        r.command(&Name::new(DROP), |tx, _| {
            let Some((node, _)) = tx.head() else {
                return Ok(Applied::NotApplicable);
            };
            tx.delete_node(node)?;
            tx.select(None);
            Ok(Applied::Yes)
        })?;
        // A property typed text does not take from its neighbour, set on what is picked.
        let marker = r.prop(ed_api::PropSpec {
            name: Name::new(NOTE),
            value: ed_api::ValueType::Bool,
            inherits: false,
            on: ed_api::Scope::Everywhere,
        })?;
        r.command(&Name::new(NOTE), move |tx, _| {
            let (node, from, to) = tx.span().ok_or(Fail::Invalid)?;
            tx.set_props(node, from, to, vec![(marker, Some(AttrValue::Bool(true)))])?;
            Ok(Applied::Yes)
        })?;
        r.command(&Name::new(NOTHING), |_, _| Ok(Applied::Yes))?;
        // Another kind of text block, and a command that makes the caret's block one.
        let quote = Name::new(QUOTE);
        let groups = vec![Name::new(paragraph::BLOCK), Name::new(paragraph::TEXT_BLOCK)];
        r.node(ed_api::NodeSpec { name: quote.clone(), content: ed_api::Content::Text, groups })?;
        r.text_layout(&quote, ed_api::inline::TextStyle::default(), ed_api::inline::BlockStyle::default())?;
        r.command(&quote, |tx, _| {
            let (block, _) = tx.head().ok_or(Fail::Invalid)?;
            tx.set_kind(block, kind_id(&Name::new(QUOTE)))?;
            Ok(Applied::Yes)
        })?;
        // A block with the odd attribute is labelled with how many blocks come after it, unless that
        // is a multiple of three: a label that changes, goes and comes when something later does. A
        // label another plugin gave stands.
        r.labels(|children| {
            let odd = attr_key(&Name::new(ODD));
            let label = |(at, child): (usize, &Arc<ed_model::Node>)| {
                let more = children.len() - at - 1;
                child.attr(odd).filter(|_| more % 3 != 0).map(|_| Arc::from(format!("{more} more")))
            };
            children.iter().enumerate().map(label).collect()
        });
        // An attribute no plugin registered, as a document from a newer build would have.
        r.command(&Name::new(ODD), |tx, _| {
            let (block, _) = tx.head().ok_or(Fail::Invalid)?;
            tx.set_attr(block, attr_key(&Name::new(ODD)), Some(AttrValue::Int(7)))?;
            Ok(Applied::Yes)
        })?;
        // Lets go of what is picked if the transaction says there is a place to type at.
        r.command(&Name::new(TYPING), |tx, _| {
            if tx.typing().is_none() {
                return Ok(Applied::NotApplicable);
            }
            tx.select(None);
            Ok(Applied::Yes)
        })?;
        // A plugin that makes an object of whatever width its property holds and of no height.
        let object = r.prop(ed_api::PropSpec {
            name: Name::new(RAW_OBJECT),
            value: ed_api::ValueType::Int,
            inherits: false,
            on: ed_api::Scope::Everywhere,
        })?;
        r.text_style(move |props, style| {
            if let Some(AttrValue::Int(width)) = props.get(object) {
                let width = Au(i32::try_from(*width).unwrap_or(i32::MAX));
                style.object = Some(ed_api::inline::Object {
                    shown: ed_api::inline::Shown::Picture(Arc::from("/x")),
                    width,
                    height: Au::ZERO,
                    float: None,
                    page_relative: false,
                    sheet_index: None,
                    wrap: false,
                    clear: false,
                    behind: false,
                    said: None,
                    carried: None,
                    middle: false,
                });
            }
        });
        // A plugin that asks for whatever size its property holds, checking nothing.
        let raw = r.prop(ed_api::PropSpec {
            name: Name::new(RAW_SIZE),
            value: ed_api::ValueType::Int,
            inherits: true,
            on: ed_api::Scope::Everywhere,
        })?;
        r.text_style(move |props, style| {
            if let Some(AttrValue::Int(size)) = props.get(raw) {
                style.size = Au(i32::try_from(*size).unwrap_or(i32::MAX));
            }
        });
        Ok(())
    })
}

fn blank() -> Document {
    let doc = Document::new(id(1, 1), kind_id(&Name::new(document::NODE)));
    let op = Op::InsertNode {
        id: id(1, 2),
        kind: kind_id(&Name::new(paragraph::NODE)),
        shape: Shape::Inline,
        pos: NodePos::FirstIn(id(1, 1)),
    };
    doc.apply(&op).unwrap().0
}

fn registry() -> Arc<Registry> {
    let mut all = plugins();
    all.push(tools());
    Arc::new(Registry::build(&all).unwrap())
}

struct World {
    registry: Arc<Registry>,
    editor: Editor,
    pages: Paginator,
}

/// One piece of a text node on a page, with the corner of its box on the sheet.
struct Piece<'a> {
    node: NodeId,
    x: Au,
    y: Au,
    fragment: &'a Fragment,
    text: &'a TextPiece,
}

fn pieces<'a>(page: &'a Page, geometry: &Geometry) -> Vec<Piece<'a>> {
    assert!(!geometry.rtl);
    let mut found = Vec::new();
    let mut waiting = vec![(&*page.body, geometry.start, geometry.top)];
    while let Some((fragment, x, y)) = waiting.pop() {
        let text = fragment.payload.as_ref().and_then(|payload| payload.as_any().downcast_ref::<TextPiece>());
        if let Some(text) = text {
            found.push(Piece { node: fragment.node, x, y, fragment, text });
        }
        for child in fragment.children.iter().rev() {
            waiting.push((&child.fragment, x.plus(child.inline), y.plus(child.block)));
        }
    }
    found
}

/// The boxes of a page without what is in them, and where the page starts and ends.
fn outline(page: &Page) -> String {
    fn walk(fragment: &Fragment, out: &mut String) {
        let rows = fragment
            .payload
            .as_ref()
            .and_then(|payload| payload.as_any().downcast_ref::<TextPiece>())
            .map(|piece| piece.rows.clone());
        let (size, continues, more) = (fragment.size, fragment.continues, fragment.more);
        write!(out, "[{:?} {size:?} {continues} {more} {rows:?}", fragment.node).unwrap();
        for child in &fragment.children {
            write!(out, " @{},{}", child.inline.0, child.block.0).unwrap();
            walk(&child.fragment, out);
        }
        out.push(']');
    }
    let mut out = format!("{:?} {:?} ", page.token_in, page.token_out);
    walk(&page.body, &mut out);
    out
}

impl World {
    fn new(geometry: Geometry) -> Self {
        let registry = registry();
        let replica = Replica::new(ActorId::new(10), blank(), 0, Arc::new(AllowAll));
        let editor = Editor::new(Arc::clone(&registry), replica, 1);
        let mut pages = Paginator::new(Arc::clone(registry.layouts()), Policy::default(), geometry);
        pages.set_resources(Resources::new().with(book()));
        Self { registry, editor, pages }
    }

    fn doc(&self) -> &Document {
        self.editor.view()
    }

    fn try_run(&mut self, name: &str, args: &Args) -> Result<Ran, CommandError> {
        self.editor.run(&Name::new(name), args)
    }

    fn run(&mut self, name: &str, args: &Args) {
        let ran = self.try_run(name, args);
        assert!(ran.is_ok(), "{name}: {ran:?}");
    }

    fn caret(&mut self, block: usize, offset: usize) {
        self.run(CARET, &Args::new().with("block", int(block as i64)).with("offset", int(offset as i64)));
    }

    fn pick(&mut self, block: usize, from: usize, to: usize) {
        let args = Args::new().with("block", int(block as i64));
        self.run(PICK, &args.with("from", int(from as i64)).with("to", int(to as i64)));
    }

    fn type_text(&mut self, text: &str) {
        self.run(editing::INSERT_TEXT, &Args::new().with("text", word(text)));
    }

    /// Paragraphs of the given texts, the caret left at the end of the last.
    fn write(&mut self, paragraphs: &[&str]) {
        self.caret(0, 0);
        for (at, paragraph) in paragraphs.iter().enumerate() {
            if at > 0 {
                self.run(editing::SPLIT_BLOCK, &Args::new());
            }
            if !paragraph.is_empty() {
                self.type_text(paragraph);
            }
        }
    }

    fn block(&self, index: usize) -> NodeId {
        text_blocks(self.doc())[index]
    }

    fn fresh(&self) -> Paginator {
        let mut fresh =
            Paginator::new(Arc::clone(self.registry.layouts()), Policy::default(), self.pages.geometry());
        fresh.set_resources(Resources::new().with(book()));
        fresh.set_reading(self.pages.reading());
        fresh.update(self.doc());
        assert!(fresh.run(usize::MAX));
        fresh
    }

    /// Finish the pages and check them against a layout from nothing, box by box and stroke by stroke.
    fn settle(&mut self) -> Vec<Page> {
        self.doc().check().unwrap();
        self.pages.update(self.editor.view());
        while !self.pages.run(2) {}
        assert!(!self.pages.gave_up());
        let fresh = self.fresh();
        let (kept, made) = (self.pages.pages(), fresh.pages());
        assert_eq!(kept.len(), made.len(), "page count differs from a layout from nothing");
        for (number, (kept, made)) in kept.iter().zip(made).enumerate() {
            assert_eq!(outline(kept), outline(made), "page {number} differs from a layout from nothing");
            let said = |page: &Page| (page.sheet, page.section, page.shown);
            assert_eq!(said(kept), said(made), "page {number} is on another sheet or number");
            assert_eq!(paint(kept), paint(made), "page {number} is drawn differently");
        }
        check(self.doc(), made);
        self.check_carets();
        made.to_vec()
    }

    /// The caret of a place in the text, found by going through every page.
    fn caret_slowly(&self, at: Hit) -> Option<(usize, ed_display::Rect)> {
        let mut pages = self.pages.pages().iter().enumerate();
        pages.find_map(|(number, page)| Some((number, ed_layout::caret(page, at)?)))
    }

    /// Every place in the text has a caret on one page; the quick way to it finds the same as the slow one.
    fn check_carets(&self) {
        for node in text_blocks(self.doc()) {
            let len = self.doc().text_len(node).unwrap();
            for offset in [0, len / 2, len] {
                for affinity in [Affinity::Before, Affinity::After] {
                    let at = Hit { node, offset, affinity };
                    let slow = self.caret_slowly(at);
                    // An offset may fall inside a character of two units; then it has no caret.
                    assert!(slow.is_some() || (offset != 0 && offset != len), "no caret for {at:?}");
                    assert_eq!(self.pages.caret(at), slow, "{at:?}");
                }
            }
        }
    }

    fn drawn(&mut self) -> Vec<List> {
        self.settle().iter().map(paint).collect()
    }
}

/// Every line of every text node is on exactly one page, in order. What ends below the page is one
/// line that no page holds, with the room it asks above it, set where a page starts: nothing stands
/// above it there. It need not be alone on the page: the other cells of its row stand beside it.
fn check(doc: &Document, pages: &[Page]) {
    let mut next: std::collections::BTreeMap<NodeId, usize> = std::collections::BTreeMap::new();
    let mut total: std::collections::BTreeMap<NodeId, usize> = std::collections::BTreeMap::new();
    for (number, page) in pages.iter().enumerate() {
        let geometry = &page.sheet;
        let bottom = geometry.top.plus(geometry.body().block);
        let found = pieces(page, geometry);
        for piece in &found {
            let at = next.entry(piece.node).or_insert(0);
            assert_eq!(piece.text.rows.start, *at, "page {number}: lines of {:?} out of order", piece.node);
            *at = piece.text.rows.end;
            total.insert(piece.node, piece.text.para.rows.len());
            assert_eq!(piece.fragment.size.block, piece.text.para.span(&piece.text.rows));
            assert_eq!(piece.fragment.continues, piece.text.rows.start > 0);
            assert_eq!(piece.fragment.more, piece.text.rows.end < piece.text.para.rows.len());
            let end = piece.y.plus(piece.fragment.size.block);
            if end > bottom {
                let lines = piece.text.rows.len();
                assert_eq!(lines, 1, "page {number}: {:?} ends at {end:?}, below {bottom:?}", piece.node);
                let across = |piece: &Piece<'_>| (piece.x, piece.x.plus(piece.fragment.size.inline));
                let (from, to) = across(piece);
                let above = found.iter().find(|other| {
                    let (start, stop) = across(other);
                    other.y < piece.y
                        && other.y.plus(other.fragment.size.block) <= piece.y
                        && start < to
                        && from < stop
                });
                let above = above.map(|other| other.node);
                assert_eq!(above, None, "page {number}: {:?} ends at {end:?}, below {bottom:?}", piece.node);
            }
        }
    }
    // What is set at the foot of a page — the words of a note — is on that page whole.
    for stood in pages.iter().flat_map(|page| &page.notes) {
        let mut waiting = vec![&*stood.fragment];
        while let Some(fragment) = waiting.pop() {
            let text =
                fragment.payload.as_ref().and_then(|payload| payload.as_any().downcast_ref::<TextPiece>());
            if let Some(text) = text {
                assert_eq!(
                    text.rows,
                    0..text.para.rows.len(),
                    "{:?} is set whole at a page's foot",
                    fragment.node
                );
                assert!(
                    next.insert(fragment.node, text.rows.end).is_none(),
                    "{:?} stands twice",
                    fragment.node
                );
                total.insert(fragment.node, text.para.rows.len());
            }
            waiting.extend(fragment.children.iter().map(|child| &*child.fragment));
        }
    }
    let blocks = text_blocks(doc);
    assert_eq!(next.len(), blocks.len(), "a text node is on no page");
    for block in blocks {
        assert_eq!(next.get(&block), total.get(&block), "{block:?}: not all of its lines are on pages");
    }
}

/// The first and last place anything of a glyph run or a rule is drawn, left to right.
fn extent(list: &List) -> (Au, Au) {
    let (mut left, mut right) = (Au::MAX, Au(i32::MIN));
    for item in &list.items {
        let (from, to) = match item {
            Item::Glyphs { x, glyphs, .. } => {
                let at = |glyph: &ed_display::GlyphAt| Au(x.0 + glyph.x.0);
                (glyphs.iter().map(at).min().unwrap(), glyphs.iter().map(at).max().unwrap())
            }
            Item::Fill { rect, .. } | Item::Image { rect, .. } => (rect.x, rect.x.plus(rect.width)),
        };
        (left, right) = (left.min(from), right.max(to));
    }
    (left, right)
}

const LATIN: &str = "The parties agree that the term of this agreement begins on the effective date and continues for twelve months unless ended earlier under clause nine.";
const ARABIC: &str = "يتفق الطرفان على أن مدة هذا العقد تبدأ من تاريخ النفاذ وتستمر اثني عشر شهراً ما لم يُنهَ قبل ذلك وفق البند التاسع من هذا العقد.";
const MIXED: &str = "يلتزم الطرف الثاني (Second Party) بسداد مبلغ 12,500 ريال خلال 30 يوماً من تاريخ الفاتورة invoice date دون تأخير.";

#[test]
fn the_set_of_plugins_builds() {
    let registry = Registry::build(&plugins()).unwrap();
    let names: Vec<&str> = registry.plugins().iter().map(Name::as_str).collect();
    let expected = [
        paragraph::ID,
        document::ID,
        heading::ID,
        list::ID,
        table::ID,
        ed_product_clm::languages::ID,
        marks::ID,
        image::ID,
        field::ID,
        rule::ID,
        quote::ID,
        ed_product_clm::note::ID,
        suggest::ID,
        comment::ID,
        editing::ID,
        clause::ID,
        paste::ID,
        ed_product_clm::indent::ID,
        ed_product_clm::field_looks::ID,
    ];
    assert_eq!(names, expected);
}

#[test]
fn a_paragraph_breaks_where_the_text_engine_breaks() {
    let (latin, arabic) = files();
    let style = Arc::new(Style {
        fonts: vec![Arc::clone(latin), Arc::clone(arabic)],
        size: pt(12),
        object: None,
        under: Au::ZERO,
        kern: true,
    });
    for text in [LATIN, ARABIC, MIXED] {
        let mut world = World::new(sheet(260, 2000));
        world.write(&[text]);
        let pages = world.settle();
        let geometry = world.pages.geometry();
        let found = pieces(&pages[0], &geometry);
        let rows = &found[0].text.para.rows;
        let shaped = shape(text, &[Span { end: text.len(), style: Arc::clone(&style) }], Base::Auto);
        assert_eq!(found[0].text.para.shaped, shaped);
        let (mut start, mut expected) = (0, Vec::new());
        loop {
            let end = next_line(&shaped, start, pt(240));
            expected.push((start, end.end));
            if end.kind == Break::End {
                break;
            }
            start = end.end;
        }
        assert!(expected.len() >= 3, "the text should take several lines");
        let lines: Vec<(usize, usize)> = rows.iter().map(|row| (row.line.start, row.line.end)).collect();
        assert_eq!(lines, expected);
        // One line under another, each as tall as its fonts ask.
        let mut top = Au::ZERO;
        for row in rows {
            assert_eq!(row.top, top);
            assert_eq!(row.height, row.line.ascent.plus(row.line.descent));
            assert_eq!(row.baseline, row.line.ascent);
            top = top.plus(row.height);
        }
        assert_eq!(found[0].fragment.size.block, top);
    }
}

#[test]
fn latin_starts_at_the_left_edge_and_arabic_at_the_right() {
    let mut world = World::new(sheet(260, 2000));
    world.write(&[LATIN, ARABIC, MIXED]);
    let pages = world.settle();
    let geometry = world.pages.geometry();
    let found = pieces(&pages[0], &geometry);
    for row in &found[0].text.para.rows {
        assert_eq!(row.x, Au::ZERO);
    }
    for index in [1, 2] {
        let para = &found[index].text.para;
        assert_eq!(para.shaped.base_level, 1);
        for row in &para.rows {
            // The line's text ends at the right edge of the box; white space at its end hangs to the left.
            assert_eq!(row.x.0 + row.line.width.0, pt(240).0, "paragraph {index}");
        }
    }
    assert!(found.iter().all(|piece| piece.x == pt(10)));
    // What is drawn stays between the margins, but for a space at the end of a line.
    let (left, right) = extent(&paint(&pages[0]));
    assert!(left > pt(5) && right <= pt(250), "{left:?} {right:?}");
}

#[test]
fn alignment_shares_out_the_room_a_line_leaves() {
    for (base, text) in [(0u8, LATIN), (1u8, ARABIC)] {
        let mut starts = Vec::new();
        for align in ["start", "center", "end"] {
            let mut world = World::new(sheet(260, 2000));
            world.write(&[text]);
            world.run(paragraph::SET_ALIGN, &Args::new().with("value", word(align)));
            let pages = world.settle();
            let geometry = world.pages.geometry();
            let found = pieces(&pages[0], &geometry);
            let para = &found[0].text.para;
            assert_eq!(para.shaped.base_level, base);
            let last = para.rows.last().unwrap();
            let solid = ed_text::solid(&para.shaped, last.line.start, last.line.end);
            assert_eq!(solid, last.line.width, "the last line ends without white space");
            starts.push((last.x.0, solid.0));
        }
        let room = pt(240).0;
        let (near, middle, far) = (starts[0], starts[1], starts[2]);
        let slack = room - near.1;
        assert!(slack > pt(20).0);
        if base == 0 {
            assert_eq!((near.0, middle.0, far.0), (0, slack / 2, slack));
        } else {
            assert_eq!((near.0, middle.0, far.0), (slack, slack - slack / 2, 0));
        }
    }
}

#[test]
fn the_direction_of_a_paragraph_can_be_set_against_its_text() {
    let mut world = World::new(sheet(260, 2000));
    world.write(&[LATIN]);
    world.run(paragraph::SET_DIRECTION, &Args::new().with("value", word("rtl")));
    let pages = world.settle();
    let geometry = world.pages.geometry();
    let para = &pieces(&pages[0], &geometry)[0].text.para;
    assert_eq!(para.shaped.base_level, 1);
    let last = para.rows.last().unwrap();
    assert_eq!(last.x.0 + last.line.width.0, pt(240).0);
    // Cleared, the text decides again.
    world.run(paragraph::SET_DIRECTION, &Args::new());
    let pages = world.settle();
    assert_eq!(pieces(&pages[0], &geometry)[0].text.para.shaped.base_level, 0);
}

#[test]
fn indents_narrow_the_lines_and_move_them() {
    let au = |points: i32| int(i64::from(pt(points).0));
    for (text, rtl) in [(LATIN, false), (ARABIC, true)] {
        let mut world = World::new(sheet(260, 2000));
        world.write(&[text]);
        let geometry = world.pages.geometry();
        let args = Args::new().with(paragraph::INDENT_START, au(30)).with(paragraph::INDENT_END, au(20));
        world.run(paragraph::SET_INDENT, &args.with(paragraph::FIRST_LINE, au(40)));
        let pages = world.settle();
        let para = Arc::clone(&pieces(&pages[0], &geometry)[0].text.para);
        for (at, row) in para.rows.iter().enumerate() {
            let lead = if at == 0 { pt(70).0 } else { pt(30).0 };
            let solid = ed_text::solid(&para.shaped, row.line.start, row.line.end).0;
            assert!(solid <= pt(240).0 - lead - pt(20).0, "line {at} is wider than its room");
            if rtl {
                assert_eq!(row.x.0 + row.line.width.0, pt(240).0 - lead, "line {at}");
            } else {
                assert_eq!(row.x.0, lead, "line {at}");
            }
        }
        // A hanging indent moves every line but the first.
        let args = Args::new().with(paragraph::FIRST_LINE, AttrValue::Null).with(paragraph::HANGING, au(25));
        world.run(paragraph::SET_INDENT, &args);
        let pages = world.settle();
        let para = Arc::clone(&pieces(&pages[0], &geometry)[0].text.para);
        for (at, row) in para.rows.iter().enumerate() {
            let lead = if at == 0 { pt(30).0 } else { pt(55).0 };
            let from_start = if rtl { pt(240).0 - row.x.0 - row.line.width.0 } else { row.x.0 };
            assert_eq!(from_start, lead, "line {at}");
        }
    }
}

#[test]
fn line_height_and_spacing_move_what_follows() {
    let mut world = World::new(sheet(260, 2000));
    world.write(&[LATIN, LATIN]);
    let geometry = world.pages.geometry();
    let plain = world.settle();
    let found = pieces(&plain[0], &geometry);
    let natural = found[0].text.para.rows[0].height;
    let lines = found[0].text.para.rows.len() as u32;
    assert_eq!(found[1].y, pt(10).plus(natural.times(lines)));

    world.caret(0, 0);
    world.run(paragraph::SET_LINE_HEIGHT, &Args::new().with("percent", int(150)));
    let pages = world.settle();
    let found = pieces(&pages[0], &geometry);
    let row = &found[0].text.para.rows[1];
    let tall = Au(natural.0 * 150 / 100);
    assert_eq!(row.height, tall);
    assert_eq!(row.top, tall);
    // The room a share adds is under the text, as Word and LibreOffice leave it.
    assert_eq!(row.baseline, row.line.ascent);
    assert_eq!(found[1].y, pt(10).plus(tall.times(lines)));

    // An exact height, smaller than the font asks: lines overlap rather than change their distance.
    world.run(paragraph::SET_LINE_HEIGHT, &Args::new().with("exact", int(i64::from(pt(9).0))));
    let pages = world.settle();
    let found = pieces(&pages[0], &geometry);
    let row = &found[0].text.para.rows[1];
    assert_eq!((row.height, row.top), (pt(9), pt(9)));
    // Four fifths of an exact line stand above its baseline, as LibreOffice sets Word's.
    assert_eq!(row.baseline.0, pt(9).0 * 4 / 5);
    let node = world.doc().node(world.block(0)).unwrap();
    assert_eq!(node.attr(attr_key(&Name::new(paragraph::LINE_PERCENT))), None);

    // A least height adds its room above the text.
    world.run(paragraph::SET_LINE_HEIGHT, &Args::new());
    world.run(paragraph::SET_LINE_HEIGHT, &Args::new().with("least", int(i64::from(natural.plus(pt(6)).0))));
    let pages = world.settle();
    let row = &pieces(&pages[0], &geometry)[0].text.para.rows[1];
    assert_eq!(row.baseline, row.line.ascent.plus(pt(6)));
    world.run(paragraph::SET_LINE_HEIGHT, &Args::new().with("least", AttrValue::Null));
    let args = Args::new().with(paragraph::SPACE_BEFORE, int(i64::from(pt(50).0)));
    world.run(paragraph::SET_SPACING, &args.with(paragraph::SPACE_AFTER, int(i64::from(pt(7).0))));
    let pages = world.settle();
    let found = pieces(&pages[0], &geometry);
    // The first block of the document stands as far under the top as it asks; the space after it
    // pushes the next.
    assert_eq!(found[0].y, pt(60));
    assert_eq!(found[1].y, pt(60).plus(natural.times(lines)).plus(pt(7)));
    world.run(paragraph::SET_SPACING, &Args::new().with(paragraph::SPACE_BEFORE, AttrValue::Null));

    // A share of the text's size, as a web page counts lines: twice twelve points, whatever the
    // font asks for; saying it takes the other ways away.
    world.run(paragraph::SET_LINE_HEIGHT, &Args::new().with("percent", int(150)));
    world.run(paragraph::SET_LINE_HEIGHT, &Args::new().with("of-size", int(2000)));
    let rows = |world: &mut World| {
        let pages = world.settle();
        let found = pieces(&pages[0], &geometry);
        found[0].text.para.rows.iter().map(|row| row.height).collect::<Vec<_>>()
    };
    assert_eq!(rows(&mut world), vec![pt(24); lines as usize]);
    assert_eq!(world.attr(0, paragraph::LINE_PERCENT), None);
    // As a web page sets it, half the room is above the text and half below.
    let pages = world.settle();
    let row = &pieces(&pages[0], &geometry)[0].text.para.rows[1];
    assert_eq!(row.baseline.0, row.line.ascent.0 + (pt(24).0 - row.line.ascent.0 - row.line.descent.0) / 2);
    // A line with larger text on it is as much taller: the first line alone.
    world.pick(0, 0, 3);
    world.run(marks::SET_SIZE, &Args::new().with("value", int(i64::from(pt(20).0))));
    let mixed = rows(&mut world);
    assert_eq!((mixed[0], mixed[1]), (pt(40), pt(24)));
    world.run(marks::SET_SIZE, &Args::new());
    // The block's own size is what its text is as large as where the text says none: the lines
    // follow it.
    world.run(paragraph::SET_TEXT_SIZE, &Args::new().with("value", int(i64::from(pt(8).0))));
    let smaller = rows(&mut world);
    assert!(smaller.iter().all(|row| *row == pt(16)), "{smaller:?}");
    assert!((smaller.len() as u32) < lines, "smaller text takes fewer lines");
    // No line is less tall than the least said, and the least stands beside the way lines are counted.
    world.run(paragraph::SET_LINE_HEIGHT, &Args::new().with("least", int(i64::from(pt(30).0))));
    assert!(rows(&mut world).iter().all(|row| *row == pt(30)));
    assert_eq!(world.attr(0, paragraph::LINE_OF_SIZE), Some(int(2000)));
    world.run(paragraph::SET_LINE_HEIGHT, &Args::new().with("least", AttrValue::Null));
    assert!(rows(&mut world).iter().all(|row| *row == pt(16)));
    let bad = |world: &mut World, name: &str, args: Args, arg: &str| {
        assert_eq!(world.try_run(name, &args), Err(CommandError::BadArg(Arc::from(arg))));
    };
    bad(&mut world, paragraph::SET_LINE_HEIGHT, Args::new().with("of-size", int(5)), "of-size");
    bad(&mut world, paragraph::SET_LINE_HEIGHT, Args::new().with("least", int(-1)), "least");
    let two = Args::new().with("percent", int(150)).with("of-size", int(1500));
    bad(&mut world, paragraph::SET_LINE_HEIGHT, two, "percent");
    bad(&mut world, paragraph::SET_TEXT_SIZE, Args::new().with("value", int(1)), "value");
    world.run(paragraph::SET_TEXT_SIZE, &Args::new());
    assert_eq!(world.attr(0, paragraph::TEXT_SIZE), None);
}

#[test]
fn a_paragraph_keeps_two_lines_on_each_side_of_a_page_end() {
    // Room for seven lines of this font on a page.
    let mut world = World::new(sheet(260, 20 + 7 * 16));
    world.write(&[LATIN, LATIN, LATIN, LATIN]);
    let pages = world.settle();
    let geometry = world.pages.geometry();
    assert!(pages.len() > 2);
    let mut split = 0;
    for page in &pages {
        for piece in pieces(page, &geometry) {
            let all = piece.text.para.rows.len();
            let rows = &piece.text.rows;
            if rows.len() < all {
                split += 1;
                assert!(rows.len() >= 2, "{rows:?} of {all}: a line alone on a page");
            }
        }
    }
    assert!(split >= 2, "no paragraph was split");
    // Asked to stay whole, a paragraph moves to the next page instead.
    world.caret(1, 0);
    world.run(paragraph::SET_KEEP, &Args::new().with(paragraph::KEEP_LINES, AttrValue::Bool(true)));
    let second = world.block(1);
    let pages = world.settle();
    let whole = pages.iter().flat_map(|page| pieces(page, &geometry)).filter(|piece| piece.node == second);
    assert_eq!(whole.map(|piece| piece.text.rows.clone()).collect::<Vec<_>>().len(), 1);
    // Asked to start a page, it does.
    world.caret(3, 0);
    world.run(paragraph::SET_KEEP, &Args::new().with(paragraph::PAGE_BREAK, AttrValue::Bool(true)));
    let last = world.block(3);
    let pages = world.settle();
    let first = pieces(pages.last().unwrap(), &geometry);
    assert_eq!((first[0].node, first[0].y, first[0].text.rows.start), (last, pt(10), 0));
}

#[test]
fn a_paragraph_that_keeps_with_the_next_is_not_left_at_the_bottom() {
    let mut world = World::new(sheet(260, 20 + 7 * 16));
    world.write(&[LATIN, "Title", LATIN]);
    let geometry = world.pages.geometry();
    let title = world.block(1);
    let page_of = |pages: &[Page]| {
        pages.iter().position(|page| pieces(page, &geometry).iter().any(|piece| piece.node == title))
    };
    let before = world.settle();
    let lines = pieces(&before[0], &geometry)[0].text.rows.len();
    // Fill the first page so that the title is its last line.
    assert_eq!(lines, 4, "the test expects four lines");
    world.caret(0, 0);
    world.run(paragraph::SET_SPACING, &Args::new().with(paragraph::SPACE_AFTER, int(i64::from(pt(30).0))));
    let pages = world.settle();
    assert_eq!(page_of(&pages), Some(0));
    assert_eq!(pieces(&pages[0], &geometry).len(), 2, "the title ends the first page");
    world.caret(1, 0);
    world.run(paragraph::SET_KEEP, &Args::new().with(paragraph::KEEP_NEXT, AttrValue::Bool(true)));
    let pages = world.settle();
    assert_eq!(page_of(&pages), Some(1));
}

#[test]
fn an_empty_paragraph_has_one_line_and_a_final_line_break_adds_one() {
    let mut world = World::new(sheet(260, 2000));
    world.write(&["", "ab\n", "ab\ncd"]);
    let pages = world.settle();
    let geometry = world.pages.geometry();
    let found = pieces(&pages[0], &geometry);
    let rows: Vec<usize> = found.iter().map(|piece| piece.text.para.rows.len()).collect();
    assert_eq!(rows, [1, 2, 2]);
    // The empty line is as tall as a line of the font the paragraph starts in.
    let (latin, _) = files();
    let tall = latin.ascent(pt(12)).plus(latin.descent(pt(12)));
    assert_eq!(found[0].fragment.size.block, tall);
    assert_eq!(found[1].fragment.size.block, tall.times(2));
    assert_eq!(found[1].text.para.rows[1].line.seen.len(), 0);
    // A block that holds only a picture floating from it is as tall as an empty one, as Word sets its mark.
    let mut floated = World::new(sheet(260, 2000));
    floated.write(&["", "after"]);
    floated.caret(0, 0);
    let far = |points: i32| int(i64::from(pt(points).0));
    let picture = Args::new().with("src", word("/band.png")).with("width", far(100)).with("height", far(4));
    floated.run(image::INSERT_IMAGE, &picture.with("x", far(0)).with("y", far(30)));
    let alone = floated.settle();
    assert_eq!(pieces(&alone[0], &floated.pages.geometry())[0].fragment.size.block, tall);
    // A line break is no glyph: two letters are drawn for "ab" and its break, four for the last block.
    let drawn: usize = paint(&pages[0])
        .items
        .iter()
        .map(|item| match item {
            Item::Glyphs { glyphs, .. } => glyphs.len(),
            _ => 0,
        })
        .sum();
    assert_eq!(drawn, 6);
    // Nor is a mark that only says which way text runs, also where a block holds nothing else.
    let mut marked = World::new(sheet(260, 2000));
    marked.write(&["a\u{200F}b\u{200E}", "\n", "\u{200F}"]);
    let pages = marked.settle();
    let drawn: usize = paint(&pages[0])
        .items
        .iter()
        .map(|item| match item {
            Item::Glyphs { glyphs, .. } => glyphs.len(),
            _ => 0,
        })
        .sum();
    assert_eq!(drawn, 2);
}

#[test]
fn erased_text_is_not_laid_out() {
    let mut world = World::new(sheet(260, 2000));
    world.write(&[LATIN]);
    let geometry = world.pages.geometry();
    let before = world.settle();
    let lines = pieces(&before[0], &geometry)[0].text.para.rows.len();
    world.pick(0, 3, LATIN.len() - 5);
    world.run(editing::DELETE_BACKWARD, &Args::new());
    let after = world.settle();
    let para = &pieces(&after[0], &geometry)[0].text.para;
    assert_eq!(&*para.text, "Thenine.");
    assert!(lines > 1 && para.rows.len() == 1);
}

#[test]
fn a_document_emptied_gets_a_paragraph() {
    let mut world = World::new(sheet(260, 2000));
    world.write(&[LATIN]);
    let first = world.block(0);
    world.run(DROP, &Args::new());
    let blocks = text_blocks(world.doc());
    assert_eq!(blocks.len(), 1);
    assert_ne!(blocks[0], first);
    assert_eq!(world.doc().text(blocks[0]).as_deref(), Some(""));
    let pages = world.settle();
    assert_eq!(pieces(&pages[0], &world.pages.geometry())[0].text.para.rows.len(), 1);
}

#[test]
fn lines_that_exactly_fill_a_page_stay_on_it() {
    let (latin, _) = files();
    let line = latin.ascent(pt(12)).plus(latin.descent(pt(12)));
    let lines = |world: &mut World| -> Vec<usize> {
        let geometry = world.pages.geometry();
        let pages = world.settle();
        let on = |page: &Page| pieces(page, &geometry).iter().map(|piece| piece.text.rows.len()).sum();
        pages.iter().map(on).collect()
    };
    let exact = Geometry { height: pt(20).plus(line.times(5)), ..sheet(260, 0) };
    let long = format!("{LATIN} {LATIN} {LATIN}");
    let mut world = World::new(exact);
    world.write(&[&long]);
    let full = lines(&mut world);
    assert_eq!(full[..2], [5usize, 5]);
    // One unit less and the fifth line does not fit.
    let mut world = World::new(Geometry { height: Au(exact.height.0 - 1), ..exact });
    world.write(&[&long]);
    let short = lines(&mut world);
    assert_eq!(short[..2], [4usize, 4]);
    assert_eq!(short.iter().sum::<usize>(), full.iter().sum::<usize>());
}

#[test]
fn a_line_taller_than_the_page_goes_on_a_page_alone() {
    let mut world = World::new(sheet(400, 120));
    world.write(&["Tall words here", "after"]);
    world.pick(0, 0, 15);
    world.run(marks::SET_SIZE, &Args::new().with("value", int(i64::from(pt(150).0))));
    let geometry = world.pages.geometry();
    let pages = world.settle();
    let rows: Vec<Vec<usize>> = pages
        .iter()
        .map(|page| pieces(page, &geometry).iter().map(|piece| piece.text.rows.len()).collect())
        .collect();
    assert_eq!(rows, [vec![1], vec![1], vec![1], vec![1]]);
    assert!(pieces(&pages[0], &geometry)[0].fragment.size.block > pt(100));
}

#[test]
fn fonts_are_tried_in_the_order_asked_then_the_fallbacks() {
    let (latin, arabic) = files();
    let digests = |fonts: Vec<Arc<Font>>| fonts.iter().map(|font| font.digest()).collect::<Vec<_>>();
    let (l, a) = (latin.digest(), arabic.digest());
    let fonts = book();
    let family = |name: &str| vec![Arc::<str>::from(name)];
    assert_eq!(digests(fonts.chain(&[], false, false)), [l, a]);
    assert_eq!(digests(fonts.chain(&family("AMIRI"), false, false)), [a, l]);
    // A family with no bold or italic file gives its font drawn heavier or slanted: another font
    // by its digest, the same file underneath.
    let drawn = |font: &Arc<Font>, heavy, slanted| font.styled(heavy, slanted).digest();
    let (l_both, a_both) = (drawn(latin, true, true), drawn(arabic, true, true));
    assert_eq!(digests(fonts.chain(&family("nowhere"), true, true)), [l_both, a_both]);
    // A family is asked for its nearest font: the weight first, then the slant.
    let l_heavy = drawn(latin, true, false);
    assert_eq!(digests(fonts.chain(&family("two"), true, false)), [a, l_heavy, drawn(arabic, true, false)]);
    assert_eq!(
        digests(fonts.chain(&family("two"), true, true)),
        [drawn(arabic, false, true), l_both, a_both]
    );
    let (l_slanted, a_slanted) = (drawn(latin, false, true), drawn(arabic, false, true));
    assert_eq!(digests(fonts.chain(&family("two"), false, true)), [l_slanted, a_slanted]);
    let mut slanted = Fonts::new();
    slanted.add("s", false, false, Arc::clone(latin));
    slanted.add("s", false, true, Arc::clone(arabic));
    assert_eq!(digests(slanted.chain(&family("s"), false, true)), [a]);
    assert_eq!(digests(slanted.chain(&family("s"), true, true)), [drawn(arabic, true, false)]);
    assert_eq!(digests(slanted.chain(&family("s"), true, false)), [l_heavy]);
    assert_eq!(digests(slanted.chain(&[Arc::from("s"), Arc::from("S")], false, false)), [l]);
    let mut either = Fonts::new();
    either.add("e", true, false, Arc::clone(latin));
    either.add("e", false, true, Arc::clone(arabic));
    assert_eq!(digests(either.chain(&family("e"), true, true)), [l_slanted]);
    // A font that is bold already is not made lighter, nor an italic one upright.
    assert_eq!(digests(either.chain(&family("e"), false, false)), [a]);
    assert_eq!(digests(either.chain(&family("e"), true, false)), [l]);
}

#[test]
fn a_family_with_one_file_draws_bold_and_italic_from_it() {
    let (latin, arabic) = files();
    // Drawn heavier or slanted is a font of its own that says what is added and of which font;
    // asked twice it is the same one, and its measures are the file's.
    let heavy = latin.styled(true, false);
    assert_ne!(heavy.digest(), latin.digest());
    assert_eq!(heavy.digest(), latin.styled(true, false).digest());
    let looks: Vec<_> = [(true, false), (false, true), (true, true)]
        .iter()
        .map(|(heavy, slanted)| {
            latin.styled(*heavy, *slanted).look().map(|look| (look.of, look.heavy, look.slanted))
        })
        .collect();
    let l = latin.digest();
    assert_eq!(looks, [Some((l, true, false)), Some((l, false, true)), Some((l, true, true))]);
    assert_eq!(latin.look(), None);
    assert_eq!(latin.styled(false, false).digest(), l);
    assert_eq!(heavy.styled(false, true).digest(), latin.styled(true, true).digest());
    assert_eq!((heavy.ascent(pt(12)), heavy.descent(pt(12))), (latin.ascent(pt(12)), latin.descent(pt(12))));
    let fonts = book();
    assert_eq!(fonts.by_digest(heavy.digest()).map(|font| font.look()), Some(heavy.look()));
    assert_eq!(fonts.by_digest(l).map(|font| font.look()), Some(None));
    assert!(fonts.by_digest(1).is_none());

    // On the page: bold and italic text of a family with one file is drawn in those fonts, and
    // every glyph stands where it stood, so no line breaks elsewhere.
    let places = |list: &List| -> Vec<(Au, Au, u32)> {
        let mut found = Vec::new();
        for item in &list.items {
            if let Item::Glyphs { x, y, glyphs, .. } = item {
                found.extend(glyphs.iter().map(|glyph| (x.plus(glyph.x), y.plus(glyph.y), glyph.id)));
            }
        }
        found
    };
    let mut world = World::new(sheet(120, 2000));
    world.write(&["plain words that take more than one line of this narrow page"]);
    let before = world.drawn();
    let lines: std::collections::BTreeSet<Au> = places(&before[0]).iter().map(|place| place.1).collect();
    assert!(lines.len() > 2, "several lines");
    world.pick(0, 0, 60);
    world.run(marks::TOGGLE_BOLD, &Args::new());
    let bold = world.drawn();
    assert_eq!(places(&bold[0]), places(&before[0]));
    assert!(glyph_runs(&bold[0]).iter().all(|run| run.0 == heavy.digest()), "{:?}", glyph_runs(&bold[0]));
    assert_ne!(bold[0].digest(), before[0].digest(), "a page of bold text is another page");
    world.run(marks::TOGGLE_ITALIC, &Args::new());
    let both = world.drawn();
    assert_eq!(places(&both[0]), places(&before[0]));
    assert!(glyph_runs(&both[0]).iter().all(|run| run.0 == latin.styled(true, true).digest()));
    // A family that has a file for bold uses it, and only leans it for italic.
    world.run(marks::SET_FONT, &Args::new().with("value", word("two")));
    let own = glyph_runs(&world.drawn()[0]);
    assert!(own.iter().all(|run| run.0 == arabic.styled(false, true).digest()), "{own:?}");
    world.run(marks::TOGGLE_ITALIC, &Args::new());
    assert!(glyph_runs(&world.drawn()[0]).iter().all(|run| run.0 == arabic.digest()));
}

fn glyph_runs(list: &List) -> Vec<(u128, Au, Color, usize)> {
    let run = |item: &Item| match item {
        Item::Glyphs { font, size, color, glyphs, .. } => Some((*font, *size, *color, glyphs.len())),
        Item::Fill { .. } | Item::Image { .. } => None,
    };
    list.items.iter().filter_map(run).collect()
}

#[test]
fn the_look_of_text_reaches_the_page() {
    let (latin, arabic) = files();
    let mut world = World::new(sheet(400, 2000));
    world.write(&["plain bold big red"]);
    let before = world.drawn();
    assert_eq!(glyph_runs(&before[0]), [(latin.digest(), pt(12), Color::BLACK, 18)]);

    // The family `two` has another file for bold: bold text is drawn with it.
    world.pick(0, 0, 18);
    world.run(marks::SET_FONT, &Args::new().with("value", word("two")));
    world.pick(0, 6, 10);
    world.run(marks::TOGGLE_BOLD, &Args::new());
    world.pick(0, 11, 14);
    world.run(marks::SET_SIZE, &Args::new().with("value", int(i64::from(pt(24).0))));
    world.pick(0, 15, 18);
    world.run(marks::SET_COLOR, &Args::new().with("value", int(0xFF00_00FF)));
    let after = world.drawn();
    let red = Color(0xFF00_00FF);
    assert_eq!(
        glyph_runs(&after[0]),
        [
            (latin.digest(), pt(12), Color::BLACK, 6),
            (arabic.digest(), pt(12), Color::BLACK, 4),
            (latin.digest(), pt(12), Color::BLACK, 1),
            (latin.digest(), pt(24), Color::BLACK, 3),
            (latin.digest(), pt(12), Color::BLACK, 1),
            (latin.digest(), pt(12), red, 3),
        ]
    );
    // The bigger text makes its line taller, and all of the line stands on one baseline.
    let baselines: Vec<Au> = after[0]
        .items
        .iter()
        .filter_map(|item| if let Item::Glyphs { y, .. } = item { Some(*y) } else { None })
        .collect();
    assert_eq!(baselines, vec![pt(10).plus(latin.ascent(pt(24))); 6]);

    // Toggled again over a stretch that is only partly bold, all of it becomes bold; once more, none.
    world.pick(0, 0, 10);
    world.run(marks::TOGGLE_BOLD, &Args::new());
    assert_eq!(glyph_runs(&world.drawn()[0])[0], (arabic.digest(), pt(12), Color::BLACK, 10));
    world.run(marks::TOGGLE_BOLD, &Args::new());
    assert_eq!(glyph_runs(&world.drawn()[0])[0], (latin.digest(), pt(12), Color::BLACK, 11));
}

#[test]
fn a_block_that_says_so_is_set_without_kerning() {
    let mut world = World::new(sheet(400, 2000));
    world.write(&[""]);
    let blocks = |second: AttrValue| {
        let text = word("وزير وركا");
        let said =
            [("n", int(2)), ("0.n", int(1)), ("0.0.text", text.clone()), ("1.n", int(1)), ("1.0.text", text)];
        brought(&said).with("1.no-kern", second)
    };
    world.run(paste::PASTE, &blocks(AttrValue::Bool(true)));
    let list = paint(&world.settle()[0]);
    let runs: Vec<Vec<Au>> = list
        .items
        .iter()
        .filter_map(|item| match item {
            Item::Glyphs { glyphs, .. } => Some(glyphs.iter().map(|glyph| glyph.x).collect()),
            _ => None,
        })
        .collect();
    assert_eq!(runs.len(), 2, "{runs:?}");
    assert_ne!(runs[0], runs[1], "Amiri's kerning moves letters of the first block, not of the second");
    assert_eq!(
        (world.attr(0, paragraph::NO_KERN), world.attr(1, paragraph::NO_KERN)),
        (None, Some(AttrValue::Bool(true)))
    );
    let bad = blocks(AttrValue::Bool(false));
    assert_eq!(world.try_run(paste::PASTE, &bad), Err(CommandError::BadArg(Arc::from("1.no-kern"))));
}

#[test]
fn a_mark_is_drawn_over_its_letter_and_a_later_part_at_the_top_of_its_page() {
    let mut world = World::new(sheet(400, 2000));
    world.write(&["x\u{301}y"]);
    let drawn = world.drawn();
    let [Item::Glyphs { glyphs, .. }] = &drawn[0].items[..] else { panic!("one run expected") };
    let at: Vec<i32> = glyphs.iter().map(|glyph| glyph.x.0).collect();
    assert_eq!(at.len(), 3, "the letter, its mark and the next letter");
    assert!(at[0] == 0 && at[1] > at[0] && at[1] <= at[2], "{at:?}");

    // The part of a paragraph carried to the next page is drawn from the top of that page.
    let mut world = World::new(sheet(260, 20 + 7 * 16));
    world.write(&[LATIN, LATIN, LATIN]);
    let geometry = world.pages.geometry();
    let pages = world.settle();
    let found = pieces(&pages[1], &geometry);
    let first = &found[0];
    assert!(first.text.rows.start > 0, "the second page starts inside a paragraph");
    let row = &first.text.para.rows[first.text.rows.start];
    let list = paint(&pages[1]);
    let Item::Glyphs { y, .. } = &list.items[0] else { panic!("glyphs expected") };
    assert_eq!(*y, pt(10).plus(row.baseline));
}

#[test]
fn every_place_in_the_text_has_a_caret_and_a_click_there_finds_it() {
    let mut world = World::new(sheet(260, 20 + 7 * 16));
    let long = format!("{LATIN} {LATIN} {LATIN}");
    world.write(&[&long, ARABIC, MIXED, "", "ab\ncd\n", &long.replace("The", "هذا")]);
    world.settle();
    let geometry = world.pages.geometry();
    let parts = |node: NodeId| {
        let all = world.pages.pages().iter().flat_map(|page| pieces(page, &geometry));
        all.filter(|piece| piece.node == node).count()
    };
    assert!(parts(world.block(0)) > 1 && parts(world.block(5)) > 1, "paragraphs over several pages");
    let mut pages_used = std::collections::BTreeSet::new();
    for node in text_blocks(world.doc()) {
        let len = world.doc().text_len(node).unwrap();
        let mut lines = std::collections::BTreeSet::new();
        for offset in 0..=len {
            for affinity in [Affinity::Before, Affinity::After] {
                let at = Hit { node, offset, affinity };
                let (number, caret) = world.pages.caret(at).unwrap();
                assert_eq!(world.caret_slowly(at), Some((number, caret)));
                assert_eq!(caret.width, Au::ZERO);
                assert!(caret.height > pt(10) && caret.y >= pt(10), "{caret:?}");
                assert!(caret.y.plus(caret.height) <= geometry.height.minus(pt(10)), "{at:?} {caret:?}");
                assert!(caret.x > pt(5) && caret.x <= pt(250), "{at:?} {caret:?}");
                pages_used.insert(number);
                lines.insert((number, caret.y));
                // A click on the caret finds a place whose caret is the very same.
                let page = &world.pages.pages()[number];
                let middle = caret.y.plus(Au(caret.height.0 / 2));
                let found = ed_layout::hit(page, caret.x, middle).unwrap();
                assert_eq!(found.node, node);
                assert_eq!(world.pages.caret(found), Some((number, caret)), "{at:?} clicked gives {found:?}");
            }
        }
        // Carets stand on every line of the node.
        let rows: usize = world
            .pages
            .pages()
            .iter()
            .flat_map(|page| pieces(page, &geometry))
            .filter(|piece| piece.node == node)
            .map(|piece| piece.text.rows.len())
            .sum();
        assert_eq!(lines.len(), rows, "{node:?}");
    }
    assert!(pages_used.len() > 1);
}

#[test]
fn carets_stand_where_the_direction_of_the_text_puts_them() {
    let mut world = World::new(sheet(260, 2000));
    world.write(&[LATIN, ARABIC, "", "ab\n"]);
    world.settle();
    let geometry = world.pages.geometry();
    let page = world.pages.pages()[0].clone();
    let found = pieces(&page, &geometry);
    let caret = |block: usize, offset: u64, affinity| {
        world.pages.caret(Hit { node: world.block(block), offset, affinity }).unwrap().1
    };
    // The start of Latin text is at the left edge, of Arabic text at the right.
    assert_eq!(caret(0, 0, Affinity::After).x, pt(10));
    assert_eq!(caret(1, 0, Affinity::After).x, pt(250));
    assert_eq!(caret(1, 0, Affinity::After).y, found[1].y);
    // Where a line ends and the next begins, the side of the offset says which line.
    let para = &found[0].text.para;
    let wrap = para.units(para.shaped.clusters[para.rows[0].line.end].start);
    let (upper, lower) = (caret(0, wrap, Affinity::Before), caret(0, wrap, Affinity::After));
    assert_eq!((upper.y, lower.y), (pt(10), pt(10).plus(para.rows[0].height)));
    assert_eq!(lower.x, pt(10));
    assert_eq!(upper.x, pt(10).plus(para.rows[0].line.width));
    // An empty paragraph has a caret, and so has the empty line after a final line break.
    let empty = caret(2, 0, Affinity::After);
    assert_eq!((empty.x, empty.y, empty.height), (pt(10), found[2].y, found[2].fragment.size.block));
    let last = caret(3, 3, Affinity::Before);
    assert_eq!((last.x, last.y), (pt(10), found[3].y.plus(found[3].text.para.rows[0].height)));
    // No caret at a place that is not there: past the end, or inside a character of two units.
    assert_eq!(world.pages.caret(Hit { node: world.block(3), offset: 4, affinity: Affinity::After }), None);
    world.caret(2, 0);
    world.type_text("a\u{1F600}b");
    world.settle();
    let places: Vec<bool> = (0..=5)
        .map(|offset| {
            world.pages.caret(Hit { node: world.block(2), offset, affinity: Affinity::After }).is_some()
        })
        .collect();
    assert_eq!(places, [true, true, false, true, true, false]);
}

#[test]
fn a_click_beside_the_text_goes_to_the_nearest_text() {
    let mut world = World::new(sheet(260, 20 + 12 * 16));
    world.write(&[LATIN, ARABIC, LATIN, LATIN]);
    world.settle();
    let geometry = world.pages.geometry();
    let page = world.pages.pages()[0].clone();
    let found = pieces(&page, &geometry);
    let click = |x: i32, y: i32| ed_layout::hit(&page, pt(x), pt(y)).unwrap();
    // Above everything: the first line. Left of a Latin line: its start. Right of it: its end.
    assert_eq!(click(0, 0), Hit { node: found[0].node, offset: 0, affinity: Affinity::After });
    assert_eq!(click(0, 12).offset, 0);
    let para = &found[0].text.para;
    let end = para.units(para.shaped.clusters[para.rows[0].line.end].start);
    assert_eq!(click(259, 12), Hit { node: found[0].node, offset: end, affinity: Affinity::Before });
    // Right of an Arabic line is its start.
    let arabic = found.iter().find(|piece| piece.text.para.shaped.base_level == 1).unwrap();
    let at = arabic.y.0 / 64 + 3;
    assert_eq!(click(259, at), Hit { node: arabic.node, offset: 0, affinity: Affinity::After });
    // Where two paragraphs meet, the point belongs to the lower one.
    let meet = found[1].y;
    assert_eq!(ed_layout::hit(&page, pt(100), meet).unwrap().node, found[1].node);
    assert_eq!(ed_layout::hit(&page, pt(100), Au(meet.0 - 1)).unwrap().node, found[0].node);
    // Below the last line of the page: that line, not the next page.
    let last = found.last().unwrap();
    let row = &last.text.para.rows[last.text.rows.end - 1];
    let below = click(0, 10_000);
    let caret = ed_layout::caret(&page, below).unwrap();
    assert_eq!(below.node, last.node);
    assert_eq!(caret.y, last.y.plus(last.fragment.size.block).minus(row.height));
}

#[test]
fn what_is_picked_is_covered_by_boxes_line_by_line() {
    let mut world = World::new(sheet(260, 20 + 7 * 16));
    world.write(&[LATIN, LATIN, MIXED]);
    world.settle();
    let geometry = world.pages.geometry();
    let all: Vec<_> = world.pages.pages().to_vec();
    let cover = |block: usize, from: u64, to: u64| {
        let node = world.block(block);
        all.iter().map(|page| ed_layout::cover(page, node, from, to)).collect::<Vec<_>>()
    };
    let found = pieces(&all[0], &geometry);
    let para = Arc::clone(&found[0].text.para);
    // Inside one line: one box from caret to caret.
    let one = cover(0, 2, 9);
    let caret = |offset| {
        ed_layout::caret(&all[0], Hit { node: world.block(0), offset, affinity: Affinity::After }).unwrap()
    };
    assert_eq!(one[0].len(), 1);
    assert_eq!((one[0][0].x, one[0][0].x.plus(one[0][0].width)), (caret(2).x, caret(9).x));
    assert_eq!((one[0][0].y, one[0][0].height), (pt(10), para.rows[0].height));
    assert!(one[1..].iter().all(Vec::is_empty));
    // The whole paragraph: one box a line, each as wide as the line with its white space.
    let whole = cover(0, 0, LATIN.len() as u64);
    let widths: Vec<Au> = whole[0].iter().map(|rect| rect.width).collect();
    assert_eq!(widths, para.rows.iter().map(|row| row.line.width).collect::<Vec<_>>());
    // Arabic text is covered from the right edge, where it starts.
    let mut arabic = World::new(sheet(260, 2000));
    arabic.write(&[ARABIC]);
    arabic.caret(0, 0);
    arabic.run(paragraph::SET_INDENT, &Args::new().with(paragraph::INDENT_START, int(i64::from(pt(30).0))));
    let pages = arabic.settle();
    let boxes = ed_layout::cover(&pages[0], arabic.block(0), 0, 5);
    assert_eq!(boxes.len(), 1);
    assert_eq!(boxes[0].x.plus(boxes[0].width), pt(220));
    // Nothing picked, nothing covered.
    assert!(cover(0, 5, 5).iter().all(Vec::is_empty));
    // A paragraph over two pages is covered on both.
    let second = cover(1, 0, LATIN.len() as u64);
    assert!(!second[0].is_empty() && !second[1].is_empty());
    assert_eq!(second[1][0].y, pt(10));
    // Text of both directions: what is picked may be in two places on one line, and the boxes together are
    // as wide as the letters picked.
    let mixed = all
        .iter()
        .flat_map(|page| pieces(page, &geometry))
        .find(|piece| piece.node == world.block(2))
        .unwrap();
    let para = Arc::clone(&mixed.text.para);
    let (from, to) = (10usize, 30usize);
    let (from_byte, to_byte) = (para.byte(from as u64).unwrap(), para.byte(to as u64).unwrap());
    let boxes: Vec<_> = cover(2, from as u64, to as u64).concat();
    let picked =
        para.shaped.clusters.iter().filter(|cluster| cluster.start >= from_byte && cluster.end <= to_byte);
    let wide: i32 = picked.map(|cluster| cluster.advance.0).sum();
    assert_eq!(boxes.iter().map(|rect| rect.width.0).sum::<i32>(), wide);
    let first_line = boxes.iter().filter(|rect| rect.y == boxes[0].y).count();
    assert!(first_line >= 2, "{boxes:?}");
}

#[test]
fn underline_and_strike_are_rules_under_and_through_the_text() {
    let mut world = World::new(sheet(400, 2000));
    world.write(&["one two three"]);
    world.pick(0, 4, 7);
    world.run(marks::TOGGLE_UNDERLINE, &Args::new());
    let drawn = world.drawn();
    let geometry = world.pages.geometry();
    let pages = world.settle();
    let para = Arc::clone(&pieces(&pages[0], &geometry)[0].text.para);
    let row = &para.rows[0];
    let seen = |cluster: usize| row.line.seen.iter().find(|seen| seen.cluster == cluster).unwrap();
    let (from, to) = (pt(10).plus(seen(4).x), pt(10).plus(seen(6).x).plus(seen(6).width));
    let baseline = pt(10).plus(row.baseline);
    let rules: Vec<_> = drawn[0]
        .items
        .iter()
        .filter_map(|item| if let Item::Fill { rect, color } = item { Some((*rect, *color)) } else { None })
        .collect();
    assert_eq!(rules.len(), 1);
    let (rect, color) = rules[0];
    assert_eq!((rect.x, rect.x.plus(rect.width), color), (from, to, Color::BLACK));
    assert!(rect.y > baseline && rect.y < baseline.plus(row.line.descent), "under the baseline");
    assert_eq!(rect.height, Au(pt(12).0 / 16));

    world.run(marks::TOGGLE_UNDERLINE, &Args::new());
    world.run(marks::TOGGLE_STRIKE, &Args::new());
    let drawn = world.drawn();
    let through: Vec<_> = drawn[0].items.iter().filter(|item| matches!(item, Item::Fill { .. })).collect();
    let [Item::Fill { rect, .. }] = through[..] else { panic!("one rule expected") };
    assert_eq!((rect.x, rect.x.plus(rect.width)), (from, to));
    assert!(rect.y < baseline && rect.y > baseline.minus(row.line.ascent), "above the baseline");
}

#[test]
fn a_sheet_that_starts_at_the_right_is_drawn_from_the_right() {
    let mut world = World::new(Geometry { start: pt(60), end: pt(10), rtl: true, ..sheet(300, 2000) });
    world.write(&[ARABIC, LATIN]);
    world.pages.update(world.editor.view());
    assert!(world.pages.run(usize::MAX));
    let (left, right) = extent(&paint(&world.pages.pages()[0]));
    // The wide margin is on the right; the text fills the room between the margins.
    assert!(left >= pt(10) && left < pt(20), "{left:?}");
    assert!(right <= pt(240) && right > pt(225), "{right:?}");
}

#[test]
fn without_fonts_text_still_takes_room_and_fonts_that_arrive_change_the_pages() {
    let mut world = World::new(sheet(260, 200));
    world.write(&[LATIN, ARABIC, LATIN]);
    world.pages.set_resources(Resources::new());
    world.pages.update(world.editor.view());
    assert!(world.pages.run(usize::MAX));
    let geometry = world.pages.geometry();
    let bare = world.pages.pages().to_vec();
    let found = pieces(&bare[0], &geometry);
    // Nothing can be measured, so each paragraph is one line as tall as its text size, and nothing is drawn.
    assert_eq!(found.len(), 3);
    assert!(found.iter().all(|piece| piece.fragment.size.block == pt(12)));
    assert_eq!(paint(&bare[0]).items.len(), 0);
    world.pages.set_resources(Resources::new().with(book()));
    assert!(world.pages.pages().is_empty());
    let pages = world.settle();
    assert!(pages.len() > 1);
}

#[test]
fn values_no_command_would_store_still_give_sane_pages() {
    let mut world = World::new(sheet(260, 200));
    world.write(&[LATIN, ARABIC, MIXED]);
    let mut doc = world.doc().clone();
    let blocks = text_blocks(&doc);
    let mut block = blocks[0];
    let mut counter = 500;
    let mut set = |block: NodeId, name: &str, value: AttrValue| {
        counter += 1;
        let key = attr_key(&Name::new(name));
        doc = doc.apply(&Op::SetAttr { op: id(7, counter), node: block, key, value: Some(value) }).unwrap().0;
    };
    for name in
        [paragraph::INDENT_START, paragraph::FIRST_LINE, paragraph::SPACE_AFTER, paragraph::LINE_EXACT]
    {
        set(block, name, int(i64::MAX));
    }
    set(block, paragraph::INDENT_END, int(i64::MIN));
    set(block, paragraph::LINE_PERCENT, int(-5));
    set(block, paragraph::ALIGN, word("sideways"));
    set(block, paragraph::DIRECTION, int(3));
    // Lengths a little below nothing.
    block = blocks[1];
    let below = int(-i64::from(pt(50).0));
    for name in [paragraph::INDENT_START, paragraph::HANGING, paragraph::SPACE_AFTER] {
        set(block, name, below.clone());
    }
    set(block, paragraph::INDENT_END, int(i64::MAX));
    set(block, paragraph::LINE_EXACT, int(-64));
    set(block, paragraph::LINE_PERCENT, int(i64::MAX));
    // Text sizes of no size, below it and beyond any.
    for (at, size) in [(0, 0), (10, -640), (20, i64::MAX), (30, i64::MIN), (40, 1)] {
        let elems = doc.ids_between(blocks[2], at, at + 8).unwrap();
        let key = ed_api::prop_key(&Name::new(marks::SIZE), true);
        doc = doc.apply(&Op::SetPropsOn { elems, changes: vec![(key, Some(int(size)))] }).unwrap().0;
    }
    let mut pages = Paginator::new(Arc::clone(world.registry.layouts()), Policy::default(), sheet(260, 200));
    pages.set_resources(Resources::new().with(book()));
    pages.update(&doc);
    assert!(pages.run(usize::MAX));
    assert!(!pages.gave_up());
    check(&doc, pages.pages());
    // What is read is the nearest value that makes sense: the tallest and the smallest text there is.
    let all = pages.pages().iter().flat_map(|page| pieces(page, &sheet(260, 200)));
    let mixed: Vec<Au> =
        all.filter(|piece| piece.node == blocks[2]).map(|piece| piece.text.para.height).collect();
    let (latin, arabic) = files();
    let tallest = latin.ascent(pt(1000)).max(arabic.ascent(pt(1000)));
    assert!(mixed[0] > tallest && mixed[0] < tallest.times(40), "{:?}", mixed[0]);
    // No line is wider than the box, and none starts outside it.
    for page in pages.pages() {
        for piece in pieces(page, &sheet(260, 200)) {
            let para = &piece.text.para;
            // The third paragraph has letters wider than the box.
            let fits = piece.node != blocks[2];
            assert!(!fits || para.rows.len() * 2 <= para.shaped.clusters.len(), "a letter to a line");
            for row in &para.rows {
                let solid = ed_text::solid(&para.shaped, row.line.start, row.line.end);
                assert!(!fits || solid <= pt(240), "a line of {solid:?} in a box of 240 points");
                // From the edge where the block's lines start, the text keeps 36 points of the box.
                let rtl = para.shaped.base_level == 1;
                let lead = if rtl { pt(240).0 - row.x.0 - row.line.width.0 } else { row.x.0 };
                assert!(!fits || (0..=pt(240 - 36).0).contains(&lead), "a line starts {lead} from its edge");
                assert!(row.height > Au::ZERO && row.height <= pt(4000), "a line {:?} tall", row.height);
                assert!(row.line.width >= Au::ZERO && row.top >= Au::ZERO);
            }
        }
    }
}

#[test]
fn a_plugin_that_asks_for_a_senseless_size_gets_a_sane_one() {
    let (latin, _) = files();
    let key = ed_api::prop_key(&Name::new(RAW_SIZE), true);
    for (size, expected) in [(0, pt(1)), (-640, pt(1)), (i64::MAX, pt(4000)), (640, pt(10))] {
        let world = {
            let mut world = World::new(sheet(260, 200));
            world.write(&["abc"]);
            world
        };
        let elems = world.doc().ids_between(world.block(0), 0, 3).unwrap();
        let op = Op::SetPropsOn { elems, changes: vec![(key, Some(int(size)))] };
        let doc = world.doc().apply(&op).unwrap().0;
        let mut pages =
            Paginator::new(Arc::clone(world.registry.layouts()), Policy::default(), sheet(260, 200));
        pages.set_resources(Resources::new().with(book()));
        pages.update(&doc);
        assert!(pages.run(usize::MAX));
        let found = pieces(&pages.pages()[0], &sheet(260, 200));
        let row = &found[0].text.para.rows[0];
        assert_eq!(row.height, latin.ascent(expected).plus(latin.descent(expected)), "size {size}");
        let Item::Glyphs { size: drawn, .. } = &paint(&pages.pages()[0]).items[0] else {
            panic!("glyphs expected")
        };
        assert_eq!(*drawn, expected);
    }
    // A line asked to have no height still has some.
    let mut world = World::new(sheet(260, 200));
    world.write(&[LATIN]);
    let key = attr_key(&Name::new(paragraph::LINE_EXACT));
    let op = Op::SetAttr { op: id(7, 900), node: world.block(0), key, value: Some(int(0)) };
    let doc = world.doc().apply(&op).unwrap().0;
    world.pages.update(&doc);
    assert!(world.pages.run(usize::MAX));
    let found = pieces(&world.pages.pages()[0], &sheet(260, 200));
    assert!(found[0].text.para.rows.iter().all(|row| row.height == pt(1)));
}

impl World {
    fn texts(&self) -> Vec<String> {
        text_blocks(self.doc()).into_iter().map(|block| self.doc().text(block).unwrap()).collect()
    }

    fn head(&self) -> (usize, u64) {
        let at = self.doc().anchor_offset(&self.editor.selection().unwrap().head).unwrap();
        (text_blocks(self.doc()).iter().position(|block| *block == at.container).unwrap(), at.offset)
    }

    /// The end of what is picked that stays where it is: where a cell gone into by the tab key starts.
    fn kept(&self) -> (usize, u64) {
        let at = self.doc().anchor_offset(&self.editor.selection().unwrap().anchor).unwrap();
        (text_blocks(self.doc()).iter().position(|block| *block == at.container).unwrap(), at.offset)
    }

    fn across(&mut self, from: (usize, usize), to: (usize, usize)) {
        let args = Args::new().with("block", int(from.0 as i64)).with("offset", int(from.1 as i64));
        self.run(ACROSS, &args.with("to-block", int(to.0 as i64)).with("to-offset", int(to.1 as i64)));
    }

    fn press(&mut self, name: &str) -> Ran {
        self.try_run(name, &Args::new()).unwrap()
    }
}

#[test]
fn typing_puts_text_at_the_caret_or_in_place_of_what_is_picked() {
    let mut world = World::new(sheet(260, 2000));
    world.write(&["one three"]);
    world.caret(0, 4);
    world.type_text("two ");
    assert_eq!((world.texts(), world.head()), (vec!["one two three".to_owned()], (0, 8)));
    world.pick(0, 4, 7);
    world.type_text("ثلاثة");
    assert_eq!((world.texts(), world.head()), (vec!["one ثلاثة three".to_owned()], (0, 9)));
    world.press(editing::INSERT_LINE_BREAK);
    assert_eq!(world.texts(), ["one ثلاثة\n three"]);
    // What no key types is refused, and nothing changes.
    for text in ["", "a\u{7}b", "a\rb", "\u{0}"] {
        let ran = world.try_run(editing::INSERT_TEXT, &Args::new().with("text", word(text)));
        assert_eq!(ran.err(), Some(CommandError::BadArg(Arc::from("text"))), "{text:?}");
    }
    assert_eq!(world.texts(), ["one ثلاثة\n three"]);
    world.settle();
}

#[test]
fn erasing_backwards_takes_a_mark_alone_but_a_joined_sign_whole() {
    let mut world = World::new(sheet(260, 2000));
    // A letter with a vowel sign, a letter with an accent, a family of three joined into one sign, a flag.
    let family = "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}";
    let flag = "\u{1F1F8}\u{1F1E6}";
    world.write(&[&format!("كَe\u{301}{family}{flag}")]);
    let steps = [
        format!("كَe\u{301}{family}"),
        "كَe\u{301}".to_owned(),
        "كَe".to_owned(),
        "كَ".to_owned(),
        "ك".to_owned(),
        String::new(),
    ];
    for expected in steps {
        assert!(matches!(world.press(editing::DELETE_BACKWARD), Ran::Sent(_)));
        assert_eq!(world.texts(), std::slice::from_ref(&expected));
        assert_eq!(world.head(), (0, expected.encode_utf16().count() as u64));
    }
    // Nothing before the start of the document.
    assert_eq!(world.press(editing::DELETE_BACKWARD), Ran::NotApplicable);
    // A selection with nothing in it is a caret: the key erases as it does at a caret.
    world.type_text("abcdef");
    world.pick(0, 3, 3);
    world.press(editing::DELETE_BACKWARD);
    world.pick(0, 2, 2);
    world.press(editing::DELETE_FORWARD);
    assert_eq!(world.texts(), ["abef"]);
    world.pick(0, 0, 4);
    world.press(editing::DELETE_FORWARD);
    // A letter held in its joined form by a joiner goes with the joiner.
    world.type_text("ه\u{200D}");
    world.press(editing::DELETE_BACKWARD);
    assert_eq!(world.texts(), [""]);
    world.settle();
}

#[test]
fn erasing_forwards_takes_a_whole_sign() {
    let mut world = World::new(sheet(260, 2000));
    let family = "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}";
    world.write(&[&format!("كَe\u{301}{family}z")]);
    world.caret(0, 0);
    for expected in [format!("e\u{301}{family}z"), format!("{family}z"), "z".to_owned(), String::new()] {
        world.press(editing::DELETE_FORWARD);
        assert_eq!((world.texts(), world.head()), (vec![expected], (0, 0)));
    }
    assert_eq!(world.press(editing::DELETE_FORWARD), Ran::NotApplicable);
}

#[test]
fn blocks_are_split_and_joined_at_the_caret() {
    let mut world = World::new(sheet(260, 2000));
    world.write(&["first second"]);
    world.caret(0, 6);
    world.press(editing::SPLIT_BLOCK);
    assert_eq!((world.texts(), world.head()), (vec!["first ".to_owned(), "second".to_owned()], (1, 0)));
    // Erasing backwards at the start of a block joins it to the one before.
    world.press(editing::DELETE_BACKWARD);
    assert_eq!((world.texts(), world.head()), (vec!["first second".to_owned()], (0, 6)));
    // Split with text picked: the text goes, then the block is split.
    world.pick(0, 5, 6);
    world.press(editing::SPLIT_BLOCK);
    assert_eq!(world.texts(), ["first", "second"]);
    // Erasing forwards at the end of a block joins the next one to it.
    world.caret(0, 5);
    world.press(editing::DELETE_FORWARD);
    assert_eq!((world.texts(), world.head()), (vec!["firstsecond".to_owned()], (0, 5)));
    world.settle();
}

#[test]
fn what_is_picked_across_blocks_goes_in_one_step() {
    for backwards in [false, true] {
        let mut world = World::new(sheet(260, 2000));
        world.write(&["alpha", "beta", "", "gamma", "delta"]);
        let before = world.texts();
        let (from, to) = ((0, 2), (3, 3));
        if backwards {
            world.across(to, from);
        } else {
            world.across(from, to);
        }
        world.type_text("X");
        assert_eq!((world.texts(), world.head()), (vec!["alXma".to_owned(), "delta".to_owned()], (0, 3)));
        world.settle();
        // One step back brings all of it again.
        assert!(world.editor.undo().is_some());
        assert_eq!(world.texts(), before);
        world.settle();
        // Erased with either key, or by a new block.
        for (name, expected) in [
            (editing::DELETE_BACKWARD, vec!["alma", "delta"]),
            (editing::DELETE_FORWARD, vec!["alma", "delta"]),
            (editing::SPLIT_BLOCK, vec!["al", "ma", "delta"]),
        ] {
            if backwards {
                world.across(to, from);
            } else {
                world.across(from, to);
            }
            world.press(name);
            assert_eq!(world.texts(), expected, "{name}");
            assert!(world.editor.undo().is_some());
            assert_eq!(world.texts(), before, "{name}");
        }
    }
}

#[test]
fn commands_refuse_what_they_cannot_mean() {
    let mut world = World::new(sheet(260, 200));
    world.write(&[LATIN]);
    let bad = |world: &mut World, name: &str, args: Args, arg: &str| {
        assert_eq!(world.try_run(name, &args).err(), Some(CommandError::BadArg(Arc::from(arg))), "{name}");
    };
    bad(&mut world, paragraph::SET_ALIGN, Args::new().with("value", word("left")), "value");
    bad(&mut world, paragraph::SET_DIRECTION, Args::new().with("value", int(1)), "value");
    let args = Args::new().with(paragraph::HANGING, int(-1));
    bad(&mut world, paragraph::SET_INDENT, args, paragraph::HANGING);
    let args = Args::new().with(paragraph::SPACE_AFTER, word("1"));
    bad(&mut world, paragraph::SET_SPACING, args, paragraph::SPACE_AFTER);
    let args = Args::new().with(paragraph::KEEP_NEXT, int(1));
    bad(&mut world, paragraph::SET_KEEP, args, paragraph::KEEP_NEXT);
    bad(&mut world, paragraph::SET_LINE_HEIGHT, Args::new().with("percent", int(5)), "percent");
    bad(&mut world, paragraph::SET_LINE_HEIGHT, Args::new().with("exact", int(63)), "exact");
    let args = Args::new().with("percent", int(120)).with("exact", int(640));
    bad(&mut world, paragraph::SET_LINE_HEIGHT, args, "percent");
    world.pick(0, 0, 5);
    bad(&mut world, marks::SET_SIZE, Args::new().with("value", int(0)), "value");
    bad(&mut world, marks::SET_FONT, Args::new().with("value", word("")), "value");
    bad(&mut world, marks::SET_COLOR, Args::new().with("value", int(-1)), "value");
    // Nothing was changed by any of them. With no text picked a look is carried by the caret, written
    // nowhere, and a value that makes no sense is refused all the same.
    let node = world.doc().node(world.block(0)).unwrap();
    assert_eq!(node.attrs().count(), 0);
    world.caret(0, 3);
    let before = world.doc().clone();
    bad(&mut world, marks::SET_SIZE, Args::new().with("value", int(0)), "value");
    assert_eq!(world.try_run(marks::TOGGLE_BOLD, &Args::new()), Ok(Ran::Selected));
    assert_eq!(world.editor.carried().len(), 1);
    // A command with nothing to do, one that is refused and the caret put where it is leave it carried.
    assert_eq!(world.try_run(paragraph::SET_INDENT, &Args::new()), Ok(Ran::NotApplicable));
    bad(&mut world, marks::SET_SIZE, Args::new().with("value", int(0)), "value");
    world.editor.select(world.editor.selection());
    assert_eq!(world.editor.carried().len(), 1);
    assert!(world.editor.can(&Name::new(marks::TOGGLE_BOLD), &Args::new()));
    assert_eq!(world.doc().state_hash(), before.state_hash());
    // A look chosen twice is carried once, with the later word.
    world.run(marks::TOGGLE_BOLD, &Args::new());
    assert_eq!(world.editor.carried(), [(ed_api::prop_key(&Name::new(marks::BOLD), true), None)]);
    // A change to the block is a change to the document: the caret carries nothing after it.
    world.run(paragraph::SET_ALIGN, &Args::new().with("value", word("center")));
    assert_eq!(world.editor.carried().len(), 0);
    // A command that ran and changed nothing has done nothing: what is carried stays.
    world.run(marks::TOGGLE_ITALIC, &Args::new());
    let same = world.try_run(NOTHING, &Args::new());
    assert_eq!((same, world.editor.carried().len()), (Ok(Ran::NotApplicable), 1));
    // One that only moves the caret lets go of it.
    world.caret(0, 1);
    assert_eq!(world.editor.carried().len(), 0);
    // A transaction says there is a place to type at only when nothing is picked.
    assert_eq!(world.try_run(TYPING, &Args::new()), Ok(Ran::Selected));
    world.pick(0, 1, 3);
    assert_eq!(world.try_run(TYPING, &Args::new()), Ok(Ran::NotApplicable));
}

#[test]
fn a_change_of_look_lays_out_only_its_paragraph() {
    let mut world = World::new(sheet(260, 200));
    world.write(&[LATIN, ARABIC, MIXED, LATIN, ARABIC, MIXED, LATIN, ARABIC]);
    world.settle();
    let before = world.pages.stats();
    world.pick(7, 0, 10);
    world.run(marks::SET_SIZE, &Args::new().with("value", int(i64::from(pt(18).0))));
    let pages = world.settle();
    let after = world.pages.stats();
    assert_eq!(after.prepared - before.prepared, 1);
    assert_eq!(after.pages - before.pages, 1, "of {} pages", pages.len());
}

/// The digest of everything drawn for one fixed document. It is the same on every machine and inside the
/// browser's kind of machine; a change means text would be drawn differently somewhere.
#[test]
fn the_drawing_of_a_fixed_document_is_fixed() {
    let mut world = World::new(sheet(300, 150));
    world.write(&[LATIN, ARABIC, MIXED, "ab\tcd\nef"]);
    world.pick(2, 5, 30);
    world.run(marks::TOGGLE_UNDERLINE, &Args::new());
    world.run(marks::SET_SIZE, &Args::new().with("value", int(i64::from(pt(15).0))));
    world.caret(1, 0);
    world.run(paragraph::SET_ALIGN, &Args::new().with("value", word("center")));
    world.run(paragraph::SET_LINE_HEIGHT, &Args::new().with("percent", int(115)));
    let drawn = world.drawn();
    let digests: Vec<String> = drawn.iter().map(|list| format!("{:032x}", list.digest())).collect();
    for list in &drawn {
        // The bytes hold what is drawn; the text the glyphs stand for stays behind.
        let back = ed_display::decode(&ed_display::encode(list)).unwrap();
        assert_eq!((&back.items, back.texts.len()), (&list.items, 0));
        assert_ne!(list.texts.len(), 0);
    }
    assert_eq!(digests, ["d77b4ba3425e4c8a84630cf65dd5bcc9", "687abbc224c87e870f11b11ba6b3faa8"]);
}

/// A view of a document of the given paragraphs, the caret at the very start.
fn looking_at(geometry: Geometry, paragraphs: &[&str]) -> View {
    let mut world = World::new(geometry);
    world.write(paragraphs);
    world.caret(0, 0);
    let mut view = View::new(world.editor, world.pages);
    view.layout(usize::MAX);
    view
}

fn blocks(view: &View) -> Vec<NodeId> {
    text_blocks(view.editor().view())
}

/// The caret as block number, offset and side.
fn at(view: &View) -> (usize, u64, Affinity) {
    let head = view.head().unwrap();
    (blocks(view).iter().position(|node| *node == head.node).unwrap(), head.offset, head.affinity)
}

fn caret_box(view: &View) -> (usize, ed_display::Rect) {
    view.pages().caret(view.head().unwrap()).unwrap()
}

fn key(view: &mut View, step: Go) -> bool {
    view.press(Motion::Text(step), false)
}

#[test]
fn arrows_move_one_sign_the_way_the_text_is_seen() {
    let mut view = looking_at(sheet(260, 2000), &["abc", "اكَج", "xy"]);
    let mut seen = vec![at(&view)];
    while key(&mut view, Go::Right) && seen.len() < 20 {
        seen.push(at(&view));
    }
    // To the right through Latin text; at its end, on to the next paragraph, which reads from the right:
    // there the same key goes back, to the end of the paragraph before.
    let (b, a) = (Affinity::Before, Affinity::After);
    assert_eq!(seen[..7], [(0, 0, a), (0, 1, b), (0, 2, b), (0, 3, b), (1, 0, a), (0, 3, b), (1, 0, a)]);
    assert_eq!(seen.len(), 20, "the two paragraphs hand the caret to each other for ever");
    // To the left goes on through the Arabic text, a letter with its mark at a time, then into the next.
    view.press(Motion::DocStart, false);
    for _ in 0..4 {
        key(&mut view, Go::Right);
    }
    let mut seen = vec![at(&view)];
    while key(&mut view, Go::Left) && seen.len() < 20 {
        seen.push(at(&view));
    }
    assert_eq!(seen[..7], [(1, 0, a), (1, 1, b), (1, 3, b), (1, 4, b), (2, 0, a), (1, 4, b), (2, 0, a)]);
}

#[test]
fn word_keys_go_to_the_start_of_words() {
    let mut view = looking_at(sheet(400, 2000), &["one two,  three", "هذا عقد جديد", "z"]);
    let offsets = |view: &mut View, step: Go, count: usize| {
        (0..count).map(|_| (key(view, step), at(view).0, at(view).1)).collect::<Vec<_>>()
    };
    assert_eq!(
        offsets(&mut view, Go::WordRight, 5),
        [(true, 0, 4), (true, 0, 7), (true, 0, 10), (true, 0, 15), (true, 1, 0)]
    );
    // In text that reads from the right, the left key goes onwards.
    assert_eq!(
        offsets(&mut view, Go::WordLeft, 4),
        [(true, 1, 4), (true, 1, 8), (true, 1, 12), (true, 2, 0)]
    );
    // White space at the start of a text is before its first word, and still in the text.
    let mut led = looking_at(sheet(400, 2000), &["x", " ab"]);
    led.press(Motion::DocEnd, false);
    assert_eq!(offsets(&mut led, Go::WordLeft, 3), [(true, 1, 1), (true, 1, 0), (true, 0, 1)]);
    view.press(Motion::DocStart, false);
    for _ in 0..4 {
        key(&mut view, Go::WordRight);
    }
    assert_eq!(
        offsets(&mut view, Go::WordLeft, 5),
        [(true, 0, 10), (true, 0, 7), (true, 0, 4), (true, 0, 0), (false, 0, 0)]
    );
}

#[test]
fn line_keys_go_to_the_two_ends_of_the_caret_s_line() {
    let mut view = looking_at(sheet(260, 2000), &[LATIN, ARABIC, "ab\ncd", ""]);
    let geometry = view.pages().geometry();
    let page = view.pages().pages()[0].clone();
    let found = pieces(&page, &geometry);
    for (block, piece) in found.iter().enumerate().take(2) {
        let para = Arc::clone(&piece.text.para);
        for (number, row) in para.rows.iter().enumerate() {
            // Click in the middle of the line, then go to its ends.
            let y = piece.y.plus(row.top).plus(Au(row.height.0 / 2));
            assert!(view.click(0, pt(130), y, false));
            let middle = caret_box(&view).1;
            assert!(key(&mut view, Go::LineStart));
            let (start, start_box) = (at(&view), caret_box(&view).1);
            assert!(key(&mut view, Go::LineEnd));
            let (end, end_box) = (at(&view), caret_box(&view).1);
            assert_eq!((start_box.y, end_box.y), (middle.y, middle.y), "block {block} line {number}");
            let first = para.units(para.shaped.clusters[row.line.start].start);
            let last = para.units(para.shaped.clusters[row.line.end - 1].end);
            assert_eq!((start.1, end.1), (first, last), "block {block} line {number}");
            // The start is at the left for Latin and at the right for Arabic; pressing again stays there.
            assert_eq!(start_box.x < end_box.x, block == 0);
            assert!(!key(&mut view, Go::LineEnd));
        }
    }
    // A line break is not passed by the end key, and an empty line has one place.
    let y = found[2].y.plus(pt(3));
    view.click(0, pt(10), y, false);
    key(&mut view, Go::LineEnd);
    assert_eq!(at(&view), (2, 2, Affinity::Before));
    view.click(0, pt(10), found[3].y.plus(pt(3)), false);
    assert!(!key(&mut view, Go::LineEnd) && !key(&mut view, Go::LineStart));
    assert_eq!(at(&view), (3, 0, Affinity::After));
}

#[test]
fn up_and_down_go_through_the_columns_of_a_page_as_the_text_reads() {
    let mut world = World::new(sheet(400, 20 + 6 * 16));
    world.write(&[LATIN, LATIN, LATIN, LATIN, LATIN]);
    world.run(document::SET_PAGE, &Args::new().with(document::COLUMNS, int(2)));
    world.caret(0, 0);
    let mut view = View::new(world.editor, world.pages);
    view.layout(usize::MAX);
    let geometry = view.pages().geometry();
    let lines: usize = view
        .pages()
        .pages()
        .iter()
        .map(|page| pieces(page, &geometry).iter().map(|piece| piece.text.rows.len()).sum::<usize>())
        .sum();
    assert!(view.pages().pages().len() > 1 && lines > 12);
    // Down from the first line, a little way into it: every line once, down the first column, then
    // down the second, then on the next page — never back up the text.
    view.click(0, pt(40), pt(12), false);
    let place = |view: &View| {
        let (block, offset, _) = at(view);
        (block, offset)
    };
    let mut seen = vec![(caret_box(&view), place(&view))];
    while view.press(Motion::Down, false) {
        seen.push((caret_box(&view), place(&view)));
        assert!(seen.len() <= lines + 1, "more moves down than lines");
    }
    assert!(seen.len() == lines || seen.len() == lines + 1, "{} moves over {lines} lines", seen.len());
    assert!(seen.windows(2).all(|pair| pair[0].1 < pair[1].1), "the caret only goes on in the text");
    // Both columns of the first page were gone through, the second after the first, and the caret
    // stood as far into each column's lines as it set out.
    let column = Au(pt(380).minus(document::GAP).0 / 2);
    let second = pt(10).plus(column).plus(document::GAP);
    let on_first: Vec<&ed_display::Rect> =
        seen.iter().filter(|((page, _), _)| *page == 0).map(|((_, rect), _)| rect).collect();
    let turned = on_first.iter().position(|rect| rect.x >= second).unwrap();
    assert!(turned > 1 && on_first[..turned].iter().all(|rect| rect.x < second));
    assert!(on_first[turned..].iter().all(|rect| rect.x >= second));
    let into = |rect: &ed_display::Rect, edge: Au| (rect.x.minus(edge).0 - pt(30).0).abs() < pt(8).0;
    assert!(into(on_first[1], pt(10)) && into(on_first[turned], second), "{:?}", on_first[turned]);
    assert!(on_first[turned].y < on_first[turned - 1].y, "the second column starts at the top again");
    // And all the way up again over the same lines.
    let mut back = vec![(caret_box(&view), place(&view))];
    while view.press(Motion::Up, false) {
        back.push((caret_box(&view), place(&view)));
        assert!(back.len() <= lines + 2);
    }
    assert!(back.windows(2).all(|pair| pair[0].1 > pair[1].1), "and only back");
    assert_eq!(place(&view), (0, 0));
    assert!(back.len() >= lines);
}

#[test]
fn up_and_down_go_line_by_line_and_keep_to_where_they_set_out() {
    let short = "ab";
    let mut view = looking_at(sheet(260, 20 + 7 * 16), &[LATIN, short, LATIN, ARABIC, LATIN]);
    let geometry = view.pages().geometry();
    let lines: usize = view
        .pages()
        .pages()
        .iter()
        .map(|page| pieces(page, &geometry).iter().map(|piece| piece.text.rows.len()).sum::<usize>())
        .sum();
    assert!(view.pages().pages().len() > 1);
    // Set out from the middle of the first line.
    view.click(0, pt(150), pt(12), false);
    let mut seen = vec![caret_box(&view)];
    while view.press(Motion::Down, false) {
        seen.push(caret_box(&view));
        assert!(seen.len() <= lines + 1, "more moves down than lines");
    }
    // Every line once, top to bottom, page after page; then one more move to the very end, unless the
    // caret is there already.
    assert!(seen.len() == lines || seen.len() == lines + 1, "{} moves over {lines} lines", seen.len());
    for pair in seen.windows(2).take(lines - 1) {
        let ((page, from), (next_page, to)) = (pair[0], pair[1]);
        assert!(next_page > page || (next_page == page && to.y >= from.y.plus(from.height)), "{pair:?}");
    }
    let last = blocks(&view).len() - 1;
    assert_eq!(at(&view), (last, LATIN.len() as u64, Affinity::Before));
    // On the short line the caret is at its end; on the next it is back near where it set out.
    assert!(seen[4].1.x < pt(40), "{:?}", seen[4]);
    let near = |rect: &ed_display::Rect| (rect.x.0 - pt(150).0).abs() < pt(6).0;
    assert!(near(&seen[2].1) && near(&seen[5].1), "{:?} {:?}", seen[2], seen[5]);
    // And all the way up again, the same lines; past the first, to the very start.
    view.click(seen[lines - 1].0, pt(150), seen[lines - 1].1.y.plus(pt(2)), false);
    let mut back = vec![caret_box(&view)];
    while view.press(Motion::Up, false) {
        back.push(caret_box(&view));
        assert!(back.len() <= lines + 1);
    }
    assert_eq!(back.len(), lines + 1);
    let ys = |boxes: &[(usize, ed_display::Rect)]| {
        boxes.iter().map(|(page, rect)| (*page, rect.y)).collect::<Vec<_>>()
    };
    let mut down = ys(&seen[..lines]);
    down.reverse();
    assert_eq!(ys(&back[..lines]), down);
    assert_eq!(at(&view), (0, 0, Affinity::After));
    // Another key, or writing, ends the run: the next move down sets out from where the caret then is.
    view.click(0, pt(150), pt(12), false);
    view.press(Motion::Down, false);
    key(&mut view, Go::LineStart);
    view.press(Motion::Down, false);
    assert_eq!(caret_box(&view).1.x, pt(10));
    view.click(0, pt(150), pt(12), false);
    view.press(Motion::Down, false);
    assert!(caret_box(&view).1.x > pt(140));
    view.run(&Name::new(editing::SPLIT_BLOCK), &Args::new()).unwrap();
    view.layout(usize::MAX);
    assert_eq!(caret_box(&view).1.x, pt(10));
    view.press(Motion::Down, false);
    assert_eq!(caret_box(&view).1.x, pt(10));
}

#[test]
fn held_keys_and_clicks_pick_text_and_the_marks_follow() {
    let mut view = looking_at(sheet(260, 20 + 7 * 16), &["abcdef", LATIN, LATIN, "end"]);
    let nodes = blocks(&view);
    // Nothing picked: a caret on its page only, one point wide, nothing behind the text.
    let overlay = view.overlay(0);
    let caret = caret_box(&view).1;
    assert_eq!(overlay.behind.items.len(), 0);
    assert_eq!(
        overlay.front.items,
        [Item::Fill { rect: ed_display::Rect { width: pt(1), ..caret }, color: Color::BLACK }]
    );
    assert_eq!(view.overlay(1), ed_engine::Overlay::default());
    assert_eq!(view.overlay(99), ed_engine::Overlay::default());
    // Two steps with the key held: two letters picked, the anchor where it was.
    for _ in 0..2 {
        assert!(view.press(Motion::Text(Go::Right), true));
    }
    assert_eq!((view.anchor().unwrap().offset, view.head().unwrap().offset), (0, 2));
    let picked = |view: &View, page: usize| -> Vec<ed_display::Rect> {
        let fill = |item: &Item| match item {
            Item::Fill { rect, color } if *color == ed_engine::PICKED => *rect,
            other => panic!("only boxes of the picking colour are expected behind the text: {other:?}"),
        };
        view.overlay(page).behind.items.iter().map(fill).collect()
    };
    let page = view.pages().pages()[0].clone();
    assert_eq!(picked(&view, 0), ed_layout::cover(&page, nodes[0], 0, 2));
    assert_eq!(view.overlay(0).front.items.len(), 1);
    // A step without holding lets go of what is picked, at the end the step goes towards.
    assert!(view.press(Motion::Text(Go::Left), false));
    assert_eq!((at(&view).1, view.anchor().unwrap().offset), (0, 0));
    for _ in 0..3 {
        view.press(Motion::Text(Go::Right), true);
    }
    assert!(view.press(Motion::Text(Go::Right), false));
    assert_eq!((at(&view).1, view.anchor().unwrap().offset), (3, 3));
    assert_eq!(picked(&view, 0).len(), 0);
    // Held to the end of the document: every paragraph from the caret on is covered, on every page.
    assert!(view.press(Motion::DocEnd, true));
    let pages = view.pages().pages().to_vec();
    assert!(pages.len() > 1);
    for (number, page) in pages.iter().enumerate() {
        let mut expected = Vec::new();
        for (index, node) in nodes.iter().enumerate() {
            let from = if index == 0 { 3 } else { 0 };
            expected.extend(ed_layout::cover(
                page,
                *node,
                from,
                1000.min(view.editor().view().text_len(*node).unwrap()),
            ));
        }
        assert_ne!(expected.len(), 0);
        assert_eq!(picked(&view, number), expected, "page {number}");
    }
    // The same picked backwards covers the same.
    let forwards: Vec<_> = (0..pages.len()).map(|number| picked(&view, number)).collect();
    view.press(Motion::DocEnd, false);
    view.click(0, pt(10).plus(caret.x).minus(pt(10)), pt(12), false);
    for _ in 0..3 {
        view.press(Motion::Text(Go::Right), false);
    }
    let end = caret_box(&view);
    view.press(Motion::DocEnd, false);
    assert!(view.click(end.0, end.1.x, end.1.y.plus(pt(2)), true));
    assert_eq!((view.head().unwrap().offset, at(&view).0), (3, 0));
    assert_eq!((0..pages.len()).map(|number| picked(&view, number)).collect::<Vec<_>>(), forwards);
    // Typing replaces all of it, and the pages follow.
    let ran = view.run(&Name::new(editing::INSERT_TEXT), &Args::new().with("text", word("!")));
    assert!(matches!(ran, Ok(Ran::Sent(_))));
    view.layout(usize::MAX);
    assert_eq!(view.editor().view().text(blocks(&view)[0]).as_deref(), Some("abc!"));
    assert_eq!((blocks(&view).len(), view.pages().pages().len()), (1, 1));
    assert_eq!(view.overlay(0).front.items.len(), 1);
}

#[derive(Clone, Debug)]
enum Act {
    Press(u8, bool),
    Click(Index, i32, i32, bool),
    Type(Index),
    Erase(bool),
    Split,
}

fn act() -> impl Strategy<Value = Act> {
    prop_oneof![
        6 => (0u8..10, any::<bool>()).prop_map(|(motion, extend)| Act::Press(motion, extend)),
        2 => (any::<Index>(), -20i32..420, -20i32..420, any::<bool>())
            .prop_map(|(page, x, y, extend)| Act::Click(page, x, y, extend)),
        2 => any::<Index>().prop_map(Act::Type),
        1 => any::<bool>().prop_map(Act::Erase),
        1 => Just(Act::Split),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig { cases: cases(48), failure_persistence: None, ..ProptestConfig::default() })]

    /// Whatever keys are pressed and wherever is clicked, between writing and erasing: there is a caret,
    /// it shows on exactly one page, and what is picked is covered only where text is.
    #[test]
    fn the_caret_is_always_somewhere(
        width in 120i32..400,
        height in 80i32..300,
        acts in prop::collection::vec(act(), 1..60),
    ) {
        let mut view = looking_at(sheet(width, height), &[MIXED, "", LATIN, "ab\ncd\n", ARABIC]);
        let none = Args::new();
        for act in &acts {
            match act {
                Act::Press(motion, extend) => {
                    let motion = match motion {
                        0 => Motion::Text(Go::Left),
                        1 => Motion::Text(Go::Right),
                        2 => Motion::Text(Go::WordLeft),
                        3 => Motion::Text(Go::WordRight),
                        4 => Motion::Text(Go::LineStart),
                        5 => Motion::Text(Go::LineEnd),
                        6 => Motion::Up,
                        7 => Motion::Down,
                        8 => Motion::DocStart,
                        _ => Motion::DocEnd,
                    };
                    view.press(motion, *extend);
                }
                Act::Click(page, x, y, extend) => {
                    let page = page.index(view.pages().pages().len());
                    prop_assert!(view.click(page, pt(*x), pt(*y), *extend));
                }
                Act::Type(pick) => {
                    let text = WORDS[pick.index(WORDS.len())];
                    view.run(&Name::new(editing::INSERT_TEXT), &none.clone().with("text", word(text))).unwrap();
                }
                Act::Erase(back) => {
                    let name = if *back { editing::DELETE_BACKWARD } else { editing::DELETE_FORWARD };
                    view.run(&Name::new(name), &none).unwrap();
                }
                Act::Split => drop(view.run(&Name::new(editing::SPLIT_BLOCK), &none).unwrap()),
            }
            view.layout(usize::MAX);
            let head = view.head().unwrap();
            let (page, caret) = view.pages().caret(head).unwrap();
            let fronts: Vec<usize> =
                (0..view.pages().pages().len()).filter(|page| !view.overlay(*page).front.items.is_empty()).collect();
            prop_assert_eq!(&fronts, &vec![page]);
            prop_assert!(caret.height > Au::ZERO);
            let collapsed = view.anchor() == view.head();
            let behind: usize = (0..view.pages().pages().len()).map(|page| view.overlay(page).behind.items.len()).sum();
            prop_assert!(!collapsed || behind == 0);
        }
    }
}

const WORDS: &[&str] = &[
    "agreement",
    "the",
    "of",
    "party",
    "العقد",
    "الطرف",
    "في",
    "مدة",
    "12,500",
    "(a)",
    "ـ",
    "شهراً",
    "x",
    "\u{1F468}\u{200D}\u{1F469}",
    "كَ",
    "e\u{301}",
    "invoice-date",
    "لا",
    "\n",
    "\t",
];

#[derive(Clone, Debug)]
enum Step {
    Type {
        block: Index,
        at: Index,
        words: Vec<Index>,
    },
    Split {
        block: Index,
        at: Index,
    },
    Erase {
        block: Index,
        from: Index,
        to: Index,
    },
    /// Press an erase key at a caret, or with text picked over several blocks.
    Key {
        block: Index,
        at: Index,
        to_block: Index,
        to: Index,
        which: u8,
    },
    Look {
        block: Index,
        from: Index,
        to: Index,
        what: u8,
        value: u8,
    },
    Setting {
        block: Index,
        what: u8,
        value: u8,
    },
    /// Make some pages and stop.
    Pages(u8),
    /// Give the whole document, or the pages from one block to another, another sheet or other
    /// numbers; put a section break in, or take one away (ADR 0068).
    Section {
        block: Index,
        until: Index,
        what: u8,
        value: u8,
    },
    /// Make a table after a block, or change the one the block is in.
    Table {
        block: Index,
        what: u8,
        value: u8,
    },
    /// Bring content from elsewhere to a caret, or in place of text picked over several blocks.
    Bring {
        block: Index,
        at: Index,
        to_block: Index,
        to: Index,
        shape: u8,
    },
}

fn step() -> impl Strategy<Value = Step> {
    let index = || any::<Index>();
    prop_oneof![
        4 => (index(), index(), prop::collection::vec(index(), 1..30))
            .prop_map(|(block, at, words)| Step::Type { block, at, words }),
        1 => (index(), index()).prop_map(|(block, at)| Step::Split { block, at }),
        1 => (index(), index(), index()).prop_map(|(block, from, to)| Step::Erase { block, from, to }),
        2 => (index(), index(), index(), index(), 0u8..6)
            .prop_map(|(block, at, to_block, to, which)| Step::Key { block, at, to_block, to, which }),
        2 => (index(), index(), index(), 0u8..11, any::<u8>())
            .prop_map(|(block, from, to, what, value)| Step::Look { block, from, to, what, value }),
        3 => (index(), 0u8..13, any::<u8>()).prop_map(|(block, what, value)| Step::Setting { block, what, value }),
        1 => (0u8..4).prop_map(Step::Pages),
        1 => (index(), index(), 0u8..6, any::<u8>())
            .prop_map(|(block, until, what, value)| Step::Section { block, until, what, value }),
        1 => (index(), 0u8..13, any::<u8>()).prop_map(|(block, what, value)| Step::Table { block, what, value }),
        1 => (index(), index(), index(), index(), any::<u8>())
            .prop_map(|(block, at, to_block, to, shape)| Step::Bring { block, at, to_block, to, shape }),
    ]
}

impl World {
    /// A step of [`Step::Section`]: what it does is refused where it makes no sense, and that is
    /// as good.
    fn section(&mut self, blocks: usize, (block, until): (Index, Index), what: u8, value: u8) {
        let value = i64::from(value);
        let (from, to) = (self.block(block.index(blocks)), self.block(until.index(blocks)));
        let side = |base: i64| int((base + value % 5 * 40) * 64);
        let settings = match value % 4 {
            0 => Args::new().with(document::PAGE_WIDTH, side(120)).with(document::PAGE_HEIGHT, side(80)),
            1 => Args::new()
                .with(document::MARGIN_TOP, int(value % 30 * 64))
                .with(document::MARGIN_START, int(value % 20 * 64)),
            2 => Args::new()
                .with(document::PAGE_NUMBERS, word("foot-center"))
                .with(document::PAGE_NUMBER_START, int(value % 7)),
            _ => Args::new()
                .with(document::PAGE_WIDTH, AttrValue::Null)
                .with(document::PAGE_NUMBER_DIGITS, word("arabic")),
        };
        let id = |node: NodeId| word(&node.to_string());
        let _ = match what {
            0 => self.try_run(document::SET_SECTION, &settings),
            1 => self.try_run(document::SET_SECTION, &settings.with("from", id(from)).with("until", id(to))),
            2 => self.try_run(document::SET_SECTION, &settings.with("from", id(from))),
            3 => {
                self.caret(block.index(blocks), 0);
                self.try_run(document::INSERT_SECTION, &Args::new())
            }
            4 => self.try_run(document::REMOVE_SECTION, &Args::new().with("id", id(from))),
            _ => {
                let place = self.place(block.index(blocks), until);
                self.caret(block.index(blocks), place);
                self.try_run(document::INSERT_SECTION, &Args::new())
            }
        };
    }

    /// One of the places of a block where a caret can stand, as an offset in UTF-16 units.
    fn place(&self, block: usize, pick: Index) -> usize {
        let text = self.doc().text(self.block(block)).unwrap();
        let mut places = vec![0];
        for c in text.chars() {
            places.push(places.last().unwrap() + c.len_utf16());
        }
        places[pick.index(places.len())]
    }

    fn apply(&mut self, step: &Step) {
        let blocks = text_blocks(self.doc()).len();
        match step {
            Step::Type { block, at, words } => {
                let block = block.index(blocks);
                self.caret(block, self.place(block, *at));
                let text: Vec<&str> = words.iter().map(|word| WORDS[word.index(WORDS.len())]).collect();
                self.type_text(&text.join(" "));
            }
            Step::Split { block, at } => {
                let block = block.index(blocks);
                self.caret(block, self.place(block, *at));
                self.run(editing::SPLIT_BLOCK, &Args::new());
            }
            // Cells merged from one block to the next, a merged cell split, a column given a width.
            Step::Table { block, what: 7, value } if value % 3 != 0 => {
                let at = block.index(blocks);
                if value % 3 == 1 {
                    self.across((at, 0), ((at + 1).min(blocks - 1), 0));
                    self.try_run(table::MERGE_CELLS, &Args::new()).unwrap();
                } else {
                    self.caret(at, 0);
                    self.try_run(table::SPLIT_CELL, &Args::new()).unwrap();
                    let width = Args::new().with("width", int(i64::from(pt(10 + i32::from(*value)).0)));
                    self.try_run(table::SET_COLUMN_WIDTH, &width).unwrap();
                }
            }
            // A column or a row picked, and its cells emptied or given a colour.
            Step::Table { block, what: what @ (9 | 10), value } => {
                self.caret(block.index(blocks), 0);
                let picked =
                    self.try_run([table::PICK_COLUMN, table::PICK_ROW][usize::from(*what % 2)], &Args::new());
                if picked != Ok(Ran::NotApplicable) {
                    if value % 2 == 0 {
                        self.try_run(editing::DELETE_BACKWARD, &Args::new()).unwrap();
                    } else {
                        let fill = Args::new().with("value", int(i64::from(*value) << 8 | 0xFF));
                        self.try_run(table::SET_CELL_FILL, &fill).unwrap();
                    }
                }
            }
            Step::Bring { block, at, to_block, to, shape } => {
                let block = block.index(blocks);
                let at = self.place(block, *at);
                if shape % 3 == 0 {
                    let to_block = to_block.index(blocks);
                    self.across((block, at), (to_block, self.place(to_block, *to)));
                } else {
                    self.caret(block, at);
                }
                let yes = AttrValue::Bool(true);
                let content = match shape % 5 {
                    0 => brought(&[
                        ("n", int(1)),
                        ("0.n", int(2)),
                        ("0.0.text", word("brought ")),
                        ("0.0.bold", yes),
                        ("0.1.text", word("words")),
                        ("0.1.link", word("https://example.com/b")),
                    ]),
                    1 => brought(&[
                        ("n", int(3)),
                        ("0.kind", word("h")),
                        ("0.level", int(i64::from(1 + shape % 6))),
                        ("0.n", int(1)),
                        ("0.0.text", word("Title brought")),
                        ("1.list", word(list::KINDS[usize::from(*shape) % list::KINDS.len()])),
                        ("1.depth", int(i64::from(shape % 3))),
                        ("1.n", int(1)),
                        ("1.0.text", word("item")),
                        ("1.0.italic", yes),
                        ("2.n", int(0)),
                    ]),
                    2 => brought(&[
                        ("n", int(2)),
                        ("0.kind", word("table")),
                        ("0.rows", int(i64::from(1 + shape % 2))),
                        ("0.cols", int(2)),
                        ("0.0.0.n", int(2)),
                        ("0.0.0.0.n", int(1)),
                        ("0.0.0.0.0.text", word("cell")),
                        ("0.0.0.1.align", word("center")),
                        ("0.0.1.n", int(0)),
                        ("0.1.0.n", int(0)),
                        ("0.1.1.n", int(1)),
                        ("0.1.1.0.n", int(1)),
                        ("0.1.1.0.0.text", word("last")),
                        ("1.n", int(1)),
                        ("1.0.text", word("after the table")),
                    ]),
                    3 => brought(&[
                        ("n", int(2)),
                        ("0.n", int(2)),
                        ("0.0.image", word("/fixtures/images/red.png")),
                        ("0.0.width", int(64 * 20)),
                        ("0.0.height", int(64 * 10)),
                        ("0.1.text", word("a\tb\nc")),
                        ("1.dir", word("rtl")),
                        ("1.n", int(1)),
                        ("1.0.text", word("نص عربي")),
                        ("1.0.size", int(64 * 9)),
                    ]),
                    _ => brought(&[("n", int(2)), ("1.n", int(1)), ("1.0.text", word("second"))]),
                };
                if let Err(error) = self.try_run(paste::PASTE, &content) {
                    panic!("content was refused: {error:?}");
                }
            }
            Step::Table { block, what, value } => {
                self.caret(block.index(blocks), 0);
                let size = |n: u8| int(i64::from(1 + n % 3));
                let (name, args) = match what {
                    0 | 1 => (
                        table::INSERT_TABLE,
                        Args::new().with("rows", size(*value)).with("cols", size(*value / 3)),
                    ),
                    2 => (table::ADD_ROW, Args::new().with("before", AttrValue::Bool(value % 2 == 0))),
                    3 => (table::ADD_COLUMN, Args::new().with("before", AttrValue::Bool(value % 2 == 0))),
                    4 => (table::DELETE_ROW, Args::new()),
                    5 => (table::DELETE_COLUMN, Args::new()),
                    11 => (
                        [table::DUPLICATE_ROW, table::DUPLICATE_COLUMN][usize::from(*value % 2)],
                        Args::new(),
                    ),
                    12 => (
                        [table::MOVE_ROW, table::MOVE_COLUMN][usize::from(*value % 2)],
                        Args::new().with("before", AttrValue::Bool(value % 4 < 2)),
                    ),
                    6 if value % 4 == 0 => (table::DELETE_TABLE, Args::new()),
                    6 | 7 => (editing::TAB, Args::new()),
                    _ => (editing::BACK_TAB, Args::new()),
                };
                self.try_run(name, &args).unwrap();
            }
            Step::Erase { block, from, to } => {
                let block = block.index(blocks);
                let (from, to) = (self.place(block, *from), self.place(block, *to));
                self.pick(block, from.min(to), from.max(to));
                self.run(editing::DELETE_BACKWARD, &Args::new());
            }
            Step::Key { block, at, to_block, to, which } => {
                let block = block.index(blocks);
                let at = self.place(block, *at);
                if *which < 4 {
                    self.caret(block, at);
                } else {
                    let to_block = to_block.index(blocks);
                    self.across((block, at), (to_block, self.place(to_block, *to)));
                }
                let name = [editing::DELETE_BACKWARD, editing::DELETE_FORWARD][usize::from(*which % 2)];
                // An offset inside a character of two units has no caret; the key then does nothing.
                let _ = self.try_run(name, &Args::new());
            }
            Step::Look { block, from, to, what, value } => {
                let block = block.index(blocks);
                let (from, to) = (self.place(block, *from), self.place(block, *to));
                self.pick(block, from.min(to), from.max(to));
                let value = i64::from(*value);
                let (name, args) = match what {
                    0 => (marks::TOGGLE_BOLD, Args::new()),
                    1 => (marks::TOGGLE_ITALIC, Args::new()),
                    2 => (marks::TOGGLE_UNDERLINE, Args::new()),
                    3 => (marks::TOGGLE_STRIKE, Args::new()),
                    4 => (
                        marks::SET_FONT,
                        Args::new().with("value", word(["two", "amiri", "none"][value as usize % 3])),
                    ),
                    5 => (marks::SET_SIZE, Args::new().with("value", int(64 * (6 + value % 30)))),
                    7 => (marks::SET_HIGHLIGHT, Args::new().with("value", int(value << 16 | 0x80))),
                    9 => (
                        image::INSERT_IMAGE,
                        Args::new()
                            .with("src", word("/fixtures/images/red.png"))
                            .with("width", int(64 * (5 + value % 300)))
                            .with("height", int(64 * (5 + value / 4))),
                    ),
                    10 => (marks::TOGGLE_CODE, Args::new()),
                    8 if value % 2 == 0 => (marks::SET_LINK, Args::new()),
                    8 => (marks::SET_LINK, Args::new().with("value", word("https://example.com/a"))),
                    _ => (marks::SET_COLOR, Args::new().with("value", int(value << 8 | 0xFF))),
                };
                self.try_run(name, &args).unwrap();
            }
            Step::Setting { block, what, value } => {
                self.caret(block.index(blocks), 0);
                let value = i64::from(*value);
                let length = int(value % 60 * 64);
                let flag = AttrValue::Bool(value % 2 == 0);
                let (name, args) = match what {
                    0 => (
                        paragraph::SET_ALIGN,
                        Args::new()
                            .with("value", word(["start", "center", "end", "justify"][value as usize % 4])),
                    ),
                    1 => (
                        paragraph::SET_DIRECTION,
                        Args::new().with("value", word(["ltr", "rtl"][value as usize % 2])),
                    ),
                    2 => {
                        let name = [
                            paragraph::INDENT_START,
                            paragraph::INDENT_END,
                            paragraph::FIRST_LINE,
                            paragraph::HANGING,
                        ];
                        (paragraph::SET_INDENT, Args::new().with(name[value as usize % 4], length))
                    }
                    3 => {
                        let name = [paragraph::SPACE_BEFORE, paragraph::SPACE_AFTER];
                        (paragraph::SET_SPACING, Args::new().with(name[value as usize % 2], length))
                    }
                    4 if value % 2 == 0 => {
                        (paragraph::SET_LINE_HEIGHT, Args::new().with("percent", int(60 + value)))
                    }
                    4 => (paragraph::SET_LINE_HEIGHT, Args::new().with("exact", int(64 * (4 + value % 40)))),
                    5 => (heading::SET_HEADING, Args::new().with("level", int(value % 7))),
                    6 => {
                        let kind = list::KINDS[value as usize % list::KINDS.len()];
                        (list::TOGGLE_LIST, Args::new().with("kind", word(kind)))
                    }
                    7 => ([list::INDENT_LIST, list::OUTDENT_LIST][value as usize % 2], Args::new()),
                    9 => {
                        let name = [
                            document::PAGE_WIDTH,
                            document::PAGE_HEIGHT,
                            document::MARGIN_TOP,
                            document::MARGIN_START,
                            document::MARGIN_END,
                        ][value as usize % 5];
                        let length =
                            if name.starts_with("page") { int(64 * (100 + value % 200)) } else { length };
                        (document::SET_PAGE, Args::new().with(name, length))
                    }
                    11 => (heading::SET_NUMBERED, Args::new().with("value", flag)),
                    12 => (quote::TOGGLE_QUOTE, Args::new()),
                    8 if value % 3 == 0 => (list::SET_LIST_START, Args::new()),
                    8 => (list::SET_LIST_START, Args::new().with("value", int(1 + value % 40))),
                    _ => {
                        let name = [paragraph::KEEP_NEXT, paragraph::KEEP_LINES, paragraph::PAGE_BREAK];
                        (paragraph::SET_KEEP, Args::new().with(name[value as usize % 3], flag))
                    }
                };
                self.try_run(name, &args).unwrap();
            }
            Step::Pages(budget) => {
                self.pages.update(self.editor.view());
                self.pages.run(usize::from(*budget));
            }
            Step::Section { block, until, what, value } => {
                self.section(blocks, (*block, *until), *what, *value);
            }
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: cases(48), failure_persistence: None, ..ProptestConfig::default() })]

    /// Whatever is written and however it is set, with layouts left half done in between: the pages are the
    /// pages a layout from nothing gives, they are drawn the same, and every line is on one page.
    #[test]
    fn real_pages_after_edits_equal_pages_from_nothing(
        width in 120i32..400,
        height in 80i32..400,
        steps in prop::collection::vec(step(), 1..40),
        checks in prop::collection::vec(any::<bool>(), 40),
    ) {
        let mut world = World::new(sheet(width, height));
        for (step, check) in steps.iter().zip(&checks) {
            world.apply(step);
            if *check {
                world.settle();
            }
        }
        world.settle();
    }
}

/// Found by the random test, which then asked that a line set below a page's end be alone on its
/// page: in a table's row it is not, and cannot be.
#[test]
fn a_line_no_page_holds_stands_at_a_page_s_top_with_the_cells_of_its_row_beside_it() {
    let geometry = sheet(120, 80);
    let (top, bottom) = (geometry.top, geometry.top.plus(geometry.body().block));
    let mut world = World::new(geometry);
    world.caret(0, 0);
    // Nine lines, three to a page: the table after them starts a page.
    world.type_text(
        "agreement في agreement agreement agreement agreement agreement agreement العقد agreement agreement",
    );
    world.run(table::INSERT_TABLE, &Args::new().with("rows", int(1)).with("cols", int(2)));
    world.caret(1, 0);
    world.type_text("العقد");
    world.run(paragraph::SET_LINE_HEIGHT, &Args::new().with("percent", int(310)));
    world.caret(2, 0);
    world.type_text("beside");
    // Where the two cells' text stands: its page, its top and its end.
    let stood = |world: &mut World| -> Vec<(usize, Au, Au)> {
        let (tall, beside) = (world.block(1), world.block(2));
        let pages = world.settle();
        let geometry = world.pages.geometry();
        let on = |node: NodeId| {
            let found = pages.iter().enumerate().find_map(|(number, page)| {
                let pieces = pieces(page, &geometry);
                let piece = pieces.iter().find(|piece| piece.node == node)?;
                Some((number, piece.y, piece.y.plus(piece.fragment.size.block)))
            });
            found.unwrap()
        };
        vec![on(tall), on(beside)]
    };
    let found = stood(&mut world);
    let (tall, beside) = (found[0], found[1]);
    assert!(tall.2.minus(tall.1) > bottom.minus(top), "the line is taller than a page: {tall:?}");
    // The row starts a page: the tall line at the top of its cell and running out below the page,
    // the other cell's text beside it and on the page.
    assert_eq!((tall.0, beside.0), (3, 3));
    assert_eq!(tall.1, beside.1, "side by side");
    assert!(tall.1 < top.plus(pt(6)) && tall.2 > bottom && beside.2 <= bottom, "{tall:?} {beside:?}");
    // So too a line a bare page would hold and a cell's room on a page does not: the sheet's
    // margins leave thirty-six points, the line takes thirty-five and its cell six around it.
    world.caret(1, 0);
    world.run(paragraph::SET_LINE_HEIGHT, &Args::new().with("exact", int(i64::from(pt(35).0))));
    world.run(document::SET_PAGE, &Args::new().with(document::MARGIN_TOP, int(i64::from(pt(57).0))));
    let found = stood(&mut world);
    let (tall, beside) = (found[0], found[1]);
    let geometry = world.pages.geometry();
    let (top, bottom) = (geometry.top, geometry.top.plus(geometry.body().block));
    assert_eq!((bottom.minus(top), tall.2.minus(tall.1)), (pt(36), pt(35)));
    assert_eq!((tall.0, tall.1), (beside.0, beside.1), "{tall:?} {beside:?}");
    assert!(tall.1 < top.plus(pt(6)) && tall.2 > bottom && beside.2 <= bottom, "{tall:?} {beside:?}");
}

#[test]
fn the_look_said_for_a_place_is_the_look_text_typed_there_gets() {
    let mut world = World::new(sheet(400, 2000));
    world.write(&["plain bold size plain", ""]);
    world.pick(0, 6, 10);
    world.run(marks::TOGGLE_BOLD, &Args::new());
    world.pick(0, 11, 15);
    world.run(marks::SET_SIZE, &Args::new().with("value", int(i64::from(pt(20).0))));
    world.pick(0, 2, 8);
    world.run(NOTE, &Args::new());
    let props_at = |world: &World, block: usize, offset: u64| {
        let doc = world.doc();
        let ids = doc.ids_between(world.block(block), offset, offset + 1).unwrap();
        let range = ids.iter().next().unwrap();
        doc.char_props(range)[0].1.clone()
    };
    for offset in 0..=21 {
        let said = world.doc().inherited_at(world.block(0), offset).unwrap();
        world.caret(0, offset as usize);
        world.type_text("x");
        assert_eq!(props_at(&world, 0, offset), said, "at {offset}");
        world.editor.undo().unwrap();
    }
    // At the very start the look is that of the text after; in an empty block there is none to take.
    assert_eq!(world.doc().inherited_at(world.block(0), 0), Some(props_at(&world, 0, 0)));
    assert_eq!(world.doc().inherited_at(world.block(1), 0).map(|props| props.is_empty()), Some(true));
    assert_eq!(world.doc().inherited_at(world.block(1), 1), None);
    assert_eq!(world.doc().inherited_at(world.doc().root().id(), 0), None);
}

#[test]
fn a_title_is_larger_stands_apart_and_stays_with_its_text() {
    let mut world = World::new(sheet(260, 20 + 7 * 16));
    world.write(&[LATIN, "Title", LATIN]);
    let geometry = world.pages.geometry();
    let title = world.block(1);
    let piece_of = |pages: &[Page]| {
        let found = pages.iter().enumerate().find_map(|(number, page)| {
            let pieces = pieces(page, &geometry);
            let piece = pieces.iter().find(|piece| piece.node == title)?;
            Some((number, piece.fragment.size.block))
        });
        found.unwrap()
    };
    world.caret(0, 0);
    world.run(paragraph::SET_SPACING, &Args::new().with(paragraph::SPACE_AFTER, int(i64::from(pt(12).0))));
    let (page, plain) = piece_of(&world.settle());
    assert_eq!(page, 0, "as a paragraph it ends the first page");
    world.caret(1, 0);
    world.run(heading::SET_HEADING, &Args::new().with("level", int(3)));
    let (page, height) = piece_of(&world.settle());
    assert_eq!(page, 1, "a title goes with the text after it");
    assert!(height > plain, "{height:?} {plain:?}");
    // With room for both: the title stands the larger of the two spaces below the text before it.
    let mut world = World::new(sheet(260, 2000));
    world.write(&["text", "Title", "text"]);
    let tops = |world: &mut World| -> Vec<Au> {
        let pages = world.settle();
        pieces(&pages[0], &geometry).iter().map(|piece| piece.y).collect()
    };
    let before = tops(&mut world);
    world.caret(1, 0);
    world.run(heading::SET_HEADING, &Args::new().with("level", int(6)));
    let after = tops(&mut world);
    assert_eq!(after[1], before[1].plus(pt(12)), "twelve points above a title");
    let grown = after[2].minus(after[1]).minus(before[2].minus(before[1]));
    assert!(grown >= pt(6), "six points below it, and a bold line is no shorter: {grown:?}");
    // A level outside the six, however it got there, is laid out as the nearest one.
    let height_at = |world: &World, value: Option<i64>| {
        let mut doc = world.doc().clone();
        if let Some(value) = value {
            let key = attr_key(&Name::new(heading::LEVEL));
            let op = Op::SetAttr { op: id(7, 900), node: world.block(1), key, value: Some(int(value)) };
            doc = doc.apply(&op).unwrap().0;
        }
        let mut pages = Paginator::new(Arc::clone(world.registry.layouts()), Policy::default(), geometry);
        pages.set_resources(Resources::new().with(book()));
        pages.update(&doc);
        assert!(pages.run(usize::MAX));
        pieces(&pages.pages()[0], &geometry)[1].fragment.size.block
    };
    let sixth = height_at(&world, None);
    world.run(heading::SET_HEADING, &Args::new().with("level", int(1)));
    let first = height_at(&world, None);
    assert!(first > sixth);
    assert_eq!(height_at(&world, Some(-3)), first);
    assert_eq!(height_at(&world, Some(i64::MIN)), first);
    assert_eq!(height_at(&world, Some(99)), sixth);
}

#[test]
fn titles_that_say_so_are_numbered_by_their_levels() {
    let mut world = World::new(sheet(400, 4000));
    world.write(&[
        "Scope",
        "text",
        "Parties",
        "Buyer",
        "Seller",
        "Agent",
        "Price",
        "Unnumbered",
        "Terms",
        "Late",
    ]);
    let levels = [(0, 1), (2, 1), (3, 2), (4, 2), (5, 3), (6, 1), (7, 2), (8, 2), (9, 3)];
    for (block, level) in levels {
        world.caret(block, 0);
        world.run(heading::SET_HEADING, &Args::new().with("level", int(level)));
    }
    assert_eq!(world.labels(), [""; 10], "a title has no number unless it says so");
    // Every title but one is numbered; a paragraph has nothing to number.
    let number = |on: bool| Args::new().with("value", AttrValue::Bool(on));
    for block in 0..10 {
        world.caret(block, 0);
        let ran = world.try_run(heading::SET_NUMBERED, &number(true));
        assert_eq!(ran == Ok(Ran::NotApplicable), block == 1, "{block}: {ran:?}");
    }
    world.caret(7, 0);
    world.run(heading::SET_NUMBERED, &number(false));
    // Each level counts on under the title above and starts again under the next; a paragraph and
    // a title without a number are passed over.
    assert_eq!(world.labels(), ["1.", "", "2.", "2.1.", "2.2.", "2.2.1.", "3.", "", "3.1.", "3.1.1."]);
    assert_eq!(world.attr(1, heading::NUMBERED), None, "a paragraph says nothing of it");
    // Asked for the outline, the registry tells every title with its level, its words and its
    // number, each about the title's start; a paragraph is none, nor is a title without words.
    let outline = |world: &World| -> Vec<(i64, String, String)> {
        let told = world.registry.ask(&Name::new(ed_api::TITLES), world.doc(), &Args::new()).unwrap();
        let line = |told: &ed_api::Told| {
            let said = |key: &str| match told.said.get(key) {
                Some(AttrValue::Str(said)) => said.to_string(),
                _ => String::new(),
            };
            let Some(AttrValue::Int(level)) = told.said.get("level") else { panic!("no level") };
            assert_eq!(told.at.map(|at| at.1), Some(0));
            (*level, said("text"), said("number"))
        };
        told.iter().map(line).collect()
    };
    let told = outline(&world);
    assert_eq!(told.len(), 9);
    assert_eq!(told[0], (1, "Scope".to_owned(), "1.".to_owned()));
    assert_eq!(told[4], (3, "Agent".to_owned(), "2.2.1.".to_owned()));
    assert_eq!(told[6], (2, "Unnumbered".to_owned(), String::new()));
    let first = world.registry.ask(&Name::new(ed_api::TITLES), world.doc(), &Args::new()).unwrap();
    assert_eq!(first[1].at, Some((world.block(2), 0)));
    assert_eq!(world.registry.ask(&Name::new("no-such-question"), world.doc(), &Args::new()), None);
    // Asked for what is so already, nothing is done; the answer must be yes or no.
    world.caret(0, 0);
    assert_eq!(world.try_run(heading::SET_NUMBERED, &number(true)), Ok(Ran::NotApplicable));
    world.caret(7, 0);
    assert_eq!(world.try_run(heading::SET_NUMBERED, &number(false)), Ok(Ran::NotApplicable));
    let bad = Err(CommandError::BadArg(Arc::from("value")));
    assert_eq!(world.try_run(heading::SET_NUMBERED, &Args::new()), bad);
    assert_eq!(world.try_run(heading::SET_NUMBERED, &Args::new().with("value", int(1))), bad);
    // The number stands in room of its own before the title's words: more room the lower the level.
    let geometry = world.pages.geometry();
    let pages = world.settle();
    let found = pieces(&pages[0], &geometry);
    let x = |piece: &Piece<'_>| piece.x.plus(piece.text.para.rows[0].x);
    let edge = x(&found[1]);
    assert_eq!(x(&found[0]), edge.plus(heading::NUMBER_ROOM));
    assert_eq!(x(&found[3]), edge.plus(heading::NUMBER_ROOM).plus(heading::NUMBER_STEP));
    assert_eq!(
        x(&found[5]),
        edge.plus(heading::NUMBER_ROOM).plus(heading::NUMBER_STEP).plus(heading::NUMBER_STEP)
    );
    assert_eq!(x(&found[7]), edge, "a title without a number starts where text does");
    // A title taken away, the ones after it count on from before it; made a paragraph, a title
    // loses its number and is passed over.
    world.caret(2, 0);
    world.run(heading::SET_HEADING, &Args::new());
    assert_eq!(world.attr(2, heading::NUMBERED), None);
    assert_eq!(world.labels(), ["1.", "", "", "1.1.", "1.2.", "1.2.1.", "2.", "", "2.1.", "2.1.1."]);
    // Titles that begin below the first level are numbered from one all the same.
    world.caret(0, 0);
    world.run(heading::SET_HEADING, &Args::new());
    assert_eq!(world.labels()[3..6], ["1.", "2.", "2.1."]);
    // A clause's title is in the outline, at the second level; a title emptied of its words is not.
    world.clause(1, 4, "c");
    world.type_text("Clause");
    assert_eq!(world.texts()[5], "Buyer");
    world.pick(5, 0, 5);
    world.run(editing::DELETE_BACKWARD, &Args::new());
    let told = outline(&world);
    assert_eq!(told[0], (2, "Clause".to_owned(), "1.".to_owned()));
    assert!(!told.iter().any(|line| line.1.is_empty()) && told.len() == 7, "{told:?}");
    world.doc().check().unwrap();
    world.settle();
}

#[test]
fn only_a_paragraph_or_a_title_becomes_the_other() {
    let mut world = World::new(sheet(260, 2000));
    world.write(&["one"]);
    let bad = world.try_run(heading::SET_HEADING, &Args::new().with("level", word("one")));
    assert_eq!(bad, Err(CommandError::BadArg(Arc::from("level"))));
    assert_eq!(world.try_run(heading::SET_HEADING, &Args::new()).map(|_| ()), Ok(()), "already a paragraph");
    world.run(heading::SET_HEADING, &Args::new().with("level", int(6)));
    let node = world.doc().node(world.block(0)).unwrap();
    assert_eq!(node.kind(), kind_id(&Name::new(heading::NODE)));
    // A title cannot become a kind that may not carry a level; a paragraph can.
    assert!(matches!(world.try_run(QUOTE, &Args::new()), Err(CommandError::Schema(_))));
    world.run(heading::SET_HEADING, &Args::new());
    // A block of another kind is left as it is.
    world.run(QUOTE, &Args::new());
    let first = Args::new().with("level", int(1));
    assert_eq!(world.try_run(heading::SET_HEADING, &first), Ok(Ran::NotApplicable));
    assert_eq!(world.try_run(heading::SET_HEADING, &Args::new()), Ok(Ran::NotApplicable));
    world.run(DROP, &Args::new());
    assert_eq!(world.try_run(heading::SET_HEADING, &first), Ok(Ran::NotApplicable));
}

#[test]
fn a_title_is_set_in_the_bold_font_of_its_family() {
    let mut world = World::new(sheet(260, 2000));
    world.write(&["Title"]);
    world.pick(0, 0, 5);
    world.run(marks::SET_FONT, &Args::new().with("value", word("two")));
    let (latin, arabic) = files();
    let font_of = |world: &mut World| {
        let pages = world.settle();
        glyph_runs(&paint(&pages[0]))[0].0
    };
    // The family's plain font is the Latin file and its bold one the Arabic file.
    assert_eq!(font_of(&mut world), latin.digest());
    world.run(heading::SET_HEADING, &Args::new().with("level", int(2)));
    assert_eq!(font_of(&mut world), arabic.digest());
    world.run(heading::SET_HEADING, &Args::new());
    assert_eq!(font_of(&mut world), latin.digest());
}

#[test]
fn an_item_s_number_is_set_as_its_first_words_are() {
    let (latin, arabic) = files();
    let mut world = World::new(sheet(400, 2000));
    world.write(&["Item one"]);
    world.list(0, list::DECIMAL);
    let runs = |world: &mut World| {
        let pages = world.settle();
        glyph_runs(&paint(&pages[0]))
    };
    // As the text starts, so the number: the family every text falls back to, black, at 12 points.
    let plain = runs(&mut world);
    assert!(
        plain.len() >= 2
            && plain.iter().all(|run| (run.0, run.1, run.2) == (latin.digest(), pt(12), Color::BLACK))
    );
    // The first word in another family, larger and red: the number with it, and not the rest.
    let red = Color(0xFF00_00FF);
    world.pick(0, 0, 4);
    world.run(marks::SET_FONT, &Args::new().with("value", word("two")));
    world.run(marks::SET_SIZE, &Args::new().with("value", int(i64::from(pt(20).0))));
    world.run(marks::SET_COLOR, &Args::new().with("value", int(0xFF00_00FF)));
    world.run(marks::TOGGLE_BOLD, &Args::new());
    let looked = runs(&mut world);
    // The family's bold file is another: the word is set in it, and the number — which is not
    // bold because its item's first word is — in the family's plain one.
    let word_runs =
        looked.iter().filter(|run| (run.0, run.1, run.2) == (arabic.digest(), pt(20), red)).count();
    let number: Vec<_> = looked.iter().filter(|run| (run.1, run.2, run.3) == (pt(20), red, 2)).collect();
    assert_eq!((word_runs, number.len()), (1, 1), "{looked:?}");
    assert_eq!(number[0].0, latin.digest());
    // The rest of the item is as it was.
    assert!(looked.iter().any(|run| (run.0, run.1, run.2) == (latin.digest(), pt(12), Color::BLACK)));
}

#[test]
fn a_document_whose_pages_end_loosely_lets_a_line_stand_alone_at_a_page_s_end() {
    // Short paragraphs, then one of several lines: with some number of short ones before it, it
    // comes to the foot of the first page where only its first line has room.
    let starts_on = |short: usize, loose: bool| {
        let mut world = World::new(sheet(260, 400));
        let mut lines: Vec<&str> = vec!["short"; short];
        lines.push(LATIN);
        world.write(&lines);
        if loose {
            world.run(document::SET_PAGE, &Args::new().with(document::PAGE_ENDS, word("loose")));
        }
        world.settle();
        assert_eq!(world.registry.prose_on_pages(world.doc(), &world.pages).loose_ends, loose);
        world.pages.frame(world.block(short)).unwrap().0
    };
    // A document that says nothing carries the paragraph whole to the next page where fewer
    // than two of its lines fit; one whose pages end loosely starts it at the foot of the page.
    let differs: Vec<usize> =
        (1..40).filter(|short| starts_on(*short, false) != starts_on(*short, true)).collect();
    assert!(!differs.is_empty(), "some number of short paragraphs leaves room for one line");
    for short in differs {
        assert_eq!((starts_on(short, true), starts_on(short, false)), (0, 1), "{short} before it");
    }
    // Its last line may stand alone at the head of the next page too: where a document that
    // says nothing carries two lines over, more of the paragraph stays on the first page.
    let stays = |short: usize, loose: bool| {
        let mut world = World::new(sheet(260, 400));
        let mut lines: Vec<&str> = vec!["short"; short];
        lines.push(LATIN);
        world.write(&lines);
        if loose {
            world.run(document::SET_PAGE, &Args::new().with(document::PAGE_ENDS, word("loose")));
        }
        world.settle();
        world.pages.frame(world.block(short)).unwrap()
    };
    let taller = (1..40).filter(|short| {
        let (tight, loose) = (stays(*short, false), stays(*short, true));
        tight.0 == loose.0 && loose.1.height > tight.1.height
    });
    assert!(taller.count() > 0, "some number of short paragraphs leaves one line over");
    // Pages laid out loosely are laid out again when the document no longer says so, and the
    // other way about.
    let short = (1..40).find(|short| starts_on(*short, false) != starts_on(*short, true)).unwrap();
    let mut world = World::new(sheet(260, 400));
    let mut lines: Vec<&str> = vec!["short"; short];
    lines.push(LATIN);
    world.write(&lines);
    world.settle();
    let mut stands = Vec::new();
    for ends in [word("loose"), AttrValue::Null, word("loose")] {
        world.run(document::SET_PAGE, &Args::new().with(document::PAGE_ENDS, ends));
        world.settle();
        stands.push(world.pages.frame(world.block(short)).unwrap().0);
    }
    assert_eq!(stands, [0, 1, 0]);
    // What it says is kept, taken away again, and nothing else is a way for pages to end.
    let mut world = World::new(sheet(260, 400));
    world.write(&["x"]);
    world.run(document::SET_PAGE, &Args::new().with(document::PAGE_ENDS, word("loose")));
    let said = |world: &World| world.doc().root().attr(attr_key(&Name::new(document::PAGE_ENDS))).cloned();
    assert_eq!(said(&world), Some(word("loose")));
    world.run(document::SET_PAGE, &Args::new().with(document::PAGE_ENDS, AttrValue::Null));
    assert_eq!(said(&world), None);
    assert!(
        world.try_run(document::SET_PAGE, &Args::new().with(document::PAGE_ENDS, word("tight"))).is_err()
    );
}

#[test]
fn the_paragraph_after_a_title_keeps_what_a_paragraph_may_carry() {
    let mut world = World::new(sheet(260, 2000));
    world.write(&["Title"]);
    world.run(heading::SET_HEADING, &Args::new().with("level", int(2)));
    world.run(paragraph::SET_ALIGN, &Args::new().with("value", word("center")));
    world.run(ODD, &Args::new());
    world.caret(0, 5);
    world.run(editing::SPLIT_BLOCK, &Args::new());
    let node = world.doc().node(world.block(1)).unwrap();
    assert_eq!(node.kind(), kind_id(&Name::new(paragraph::NODE)));
    let mut names: Vec<_> =
        node.attrs().filter(|(_, value, _)| value.is_some()).map(|(key, ..)| key).collect();
    names.sort();
    let mut expected = vec![attr_key(&Name::new(paragraph::ALIGN)), attr_key(&Name::new(ODD))];
    expected.sort();
    assert_eq!(names, expected, "the alignment and the unknown attribute stay; the level goes");
    world.settle();
}

#[test]
fn the_kind_that_follows_a_kind_is_one_somebody_registered_and_the_first_word_stands() {
    let nowhere = Toy::plugin(&Name::new("test-nowhere"), &[], &[], |r| {
        r.followed_by(&Name::new(paragraph::NODE), &Name::new("test-no-such-kind"));
        Ok(())
    });
    let mut all = plugins();
    all.push(nowhere);
    assert!(matches!(Registry::build(&all), Err(ed_api::RegisterError::Unresolved { .. })));
    let second = Toy::plugin(&Name::new("test-second"), &[], &[], |r| {
        r.followed_by(&Name::new(heading::NODE), &Name::new(heading::NODE));
        r.followed_by(&Name::new(paragraph::NODE), &Name::new(heading::NODE));
        Ok(())
    });
    let mut all = plugins();
    all.push(second);
    let registry = Registry::build(&all).unwrap();
    let (title, plain) = (kind_id(&Name::new(heading::NODE)), kind_id(&Name::new(paragraph::NODE)));
    assert_eq!(registry.schema().follower(title), Some(plain));
    assert_eq!(registry.schema().follower(plain), Some(title));
    assert_eq!(registry.schema().follower(kind_id(&Name::new(document::NODE))), None);
}

impl World {
    /// What each block of text is labelled with; nothing for a block without a label.
    fn labels(&self) -> Vec<String> {
        let labels = self.registry.layouts().labels(self.doc());
        let label = |block: &NodeId| labels.get(block).map_or(String::new(), ToString::to_string);
        text_blocks(self.doc()).iter().map(label).collect()
    }

    fn list(&mut self, block: usize, kind: &str) {
        self.caret(block, 0);
        self.run(list::TOGGLE_LIST, &Args::new().with("kind", word(kind)));
    }

    fn start_at(&mut self, block: usize, value: Option<i64>) {
        self.caret(block, 0);
        let args = value.map_or(Args::new(), |value| Args::new().with("value", int(value)));
        self.run(list::SET_LIST_START, &args);
    }
}

#[test]
fn items_are_numbered_after_the_items_before_them() {
    let mut world = World::new(sheet(260, 2000));
    world.write(&["a", "b", "c", "plain", "d", "e"]);
    for block in 0..3 {
        world.list(block, list::DECIMAL);
    }
    assert_eq!(world.labels(), ["1.", "2.", "3.", "", "", ""]);
    // A block made an item after one that is none starts a list of its own; the next one joins it.
    world.list(4, list::DECIMAL);
    world.list(5, list::DECIMAL);
    assert_eq!(world.labels(), ["1.", "2.", "3.", "", "1.", "2."]);
    // Told to count on, it counts on past the plain block; told a number, it starts there.
    world.start_at(4, None);
    assert_eq!(world.labels(), ["1.", "2.", "3.", "", "4.", "5."]);
    world.start_at(1, Some(7));
    assert_eq!(world.labels(), ["1.", "7.", "8.", "", "9.", "10."]);
    world.start_at(1, None);
    // A deeper item counts within the item above it and starts again under the next one.
    world.caret(1, 0);
    world.run(list::INDENT_LIST, &Args::new());
    world.caret(4, 0);
    world.run(list::INDENT_LIST, &Args::new());
    assert_eq!(world.labels(), ["1.", "1.", "2.", "", "1.", "3."]);
    // Signs do not count, and say how deep they are.
    world.list(2, list::BULLET);
    world.list(4, list::BULLET);
    assert_eq!(world.labels(), ["1.", "1.", "•", "", "–", "2."]);
    // Chosen again, the kind is taken away, with the level.
    world.list(4, list::BULLET);
    world.list(1, list::DECIMAL);
    assert_eq!(world.labels(), ["1.", "", "•", "", "", "2."]);
    let node = world.doc().node(world.block(1)).unwrap();
    assert_eq!(node.attrs().filter(|(_, value, _)| value.is_some()).count(), 0);
    // A change of kind keeps the count where it was; leaving the list forgets where it started.
    world.start_at(5, Some(5));
    world.list(5, list::ALPHA);
    assert_eq!(world.labels()[5], "e.");
    world.list(5, list::ALPHA);
    let node = world.doc().node(world.block(5)).unwrap();
    assert_eq!(node.attrs().filter(|(_, value, _)| value.is_some()).count(), 0);
    // An item that is deleted is not counted.
    world.list(1, list::DECIMAL);
    world.list(2, list::DECIMAL);
    assert_eq!(world.labels()[..3], ["1.", "2.", "3."]);
    world.caret(1, 0);
    world.run(DROP, &Args::new());
    assert_eq!(world.labels()[..2], ["1.", "2."]);
    // Where two plugins label a block, the first to register is heard.
    world.caret(0, 0);
    world.run(ODD, &Args::new());
    world.caret(2, 0);
    world.run(ODD, &Args::new());
    assert_eq!(world.labels(), ["1.", "2.", "2 more", "", ""]);
    world.settle();
}

#[test]
fn what_is_stored_for_a_list_is_read_as_the_nearest_thing_that_makes_sense() {
    let mut world = World::new(sheet(400, 2000));
    world.write(&["a", "b", "c", "d"]);
    let mut doc = world.doc().clone();
    let blocks = text_blocks(&doc);
    let mut counter = 700;
    let mut set = |block: usize, name: &str, value: AttrValue| {
        counter += 1;
        let key = attr_key(&Name::new(name));
        let op = Op::SetAttr { op: id(7, counter), node: blocks[block], key, value: Some(value) };
        doc = doc.apply(&op).unwrap().0;
    };
    // A kind nobody knows is no list; a level past the deepest is the deepest; a start below one is one.
    set(0, list::LIST, word("spiral"));
    set(0, list::LEVEL, int(3));
    set(1, list::LIST, word(list::LEGAL));
    set(1, list::LEVEL, int(i64::MAX));
    set(1, list::START, int(-5));
    set(2, list::LIST, int(4));
    set(3, list::LIST, word(list::DECIMAL));
    set(3, list::START, int(-5));
    let labels = world.registry.layouts().labels(&doc);
    assert_eq!(labels.len(), 2);
    assert_eq!(&*labels[&blocks[3]], "1.");
    assert_eq!(&*labels[&blocks[1]], "1.1.1.1.1.1.1.1.1");
    let mut pages = Paginator::new(Arc::clone(world.registry.layouts()), Policy::default(), sheet(400, 2000));
    pages.set_resources(Resources::new().with(book()));
    pages.update(&doc);
    assert!(pages.run(usize::MAX));
    let found = pieces(&pages.pages()[0], &sheet(400, 2000));
    let leads: Vec<Au> = found.iter().map(|piece| piece.text.para.lead).collect();
    assert_eq!(leads, [Au::ZERO, list::STEP.times(9), Au::ZERO, list::STEP]);
}

#[test]
fn a_label_that_depends_on_later_blocks_is_kept_right_on_earlier_pages() {
    let mut world = World::new(sheet(260, 20 + 4 * 16));
    world.write(&["a", "b", "c", "d", "e", "f", "g", "h", "i", "j"]);
    let before = world.settle();
    assert!(before.len() >= 3);
    // One labelled block on the first page and one on the second.
    world.caret(1, 0);
    world.run(ODD, &Args::new());
    world.caret(5, 0);
    world.run(ODD, &Args::new());
    world.settle();
    assert_eq!((world.labels()[1].as_str(), world.labels()[5].as_str()), ("8 more", "4 more"));
    // A block added at the very end changes both labels, on pages the change itself never touched.
    world.caret(9, 1);
    world.run(editing::SPLIT_BLOCK, &Args::new());
    // The first of them only goes: the test's labels leave out a count that is a multiple of three.
    assert_eq!((world.labels()[1].as_str(), world.labels()[5].as_str()), ("", "5 more"));
    world.settle();
    // And with the new block gone again it only comes back.
    world.caret(9, 0);
    world.run(DROP, &Args::new());
    assert_eq!((world.labels()[1].as_str(), world.labels()[5].as_str()), ("8 more", "4 more"));
    world.settle();
    world.caret(8, 0);
    world.type_text("x");
    let stats = world.pages.stats();
    world.settle();
    world.caret(8, 0);
    world.type_text("y");
    world.settle();
    let after = world.pages.stats();
    assert!(after.reused > stats.reused, "blocks that did not change are placed as they were kept");
}

#[test]
fn numbers_are_written_in_the_way_of_their_list() {
    let mut world = World::new(sheet(260, 2000));
    world.write(&["a", "b", "c", "d"]);
    let mut written = |kind: &str, start: i64| {
        for block in 0..4 {
            let node = world.doc().node(world.block(block)).unwrap();
            let now = node.attr(attr_key(&Name::new(list::LIST))).cloned();
            if now != Some(word(kind)) {
                world.list(block, kind);
            }
        }
        world.start_at(0, Some(start));
        world.labels().join(" ")
    };
    assert_eq!(written(list::ALPHA, 25), "y. z. aa. ab.");
    assert_eq!(written(list::ROMAN, 8), "viii. ix. x. xi.");
    assert_eq!(written(list::ROMAN, 1994), "mcmxciv. mcmxcv. mcmxcvi. mcmxcvii.");
    assert_eq!(written(list::ABJAD, 1), "أ. ب. ج. د.");
    assert_eq!(written(list::ABJAD, 27), "ظ. غ. أأ. أب.");
    assert_eq!(written(list::DECIMAL, 99), "99. 100. 101. 102.");
    // The numbers of every level down to the item's own.
    assert_eq!(written(list::LEGAL, 2), "2. 3. 4. 5.");
    for (block, levels) in [(1, 1), (2, 2), (3, 1)] {
        world.caret(block, 0);
        for _ in 0..levels {
            world.run(list::INDENT_LIST, &Args::new());
        }
    }
    assert_eq!(world.labels().join(" "), "2. 2.1 2.1.1 2.2");
    // An item two levels down with none between counts the missing level as its first.
    world.caret(1, 0);
    world.run(list::OUTDENT_LIST, &Args::new());
    assert_eq!(world.labels().join(" "), "2. 3. 3.1.1 3.1");
    // Nothing is deeper than the deepest level, and a list it is not in has no levels to move by.
    world.caret(2, 0);
    for _ in 0..10 {
        let _ = world.try_run(list::INDENT_LIST, &Args::new());
    }
    assert_eq!(world.try_run(list::INDENT_LIST, &Args::new()), Ok(Ran::NotApplicable));
    assert_eq!(world.labels()[2], "3.1.1.1.1.1.1.1.1");
    world.caret(0, 0);
    world.run(list::OUTDENT_LIST, &Args::new());
    assert_eq!(world.try_run(list::OUTDENT_LIST, &Args::new()), Ok(Ran::NotApplicable));
    assert_eq!(
        world.try_run(list::SET_LIST_START, &Args::new().with("value", int(3))),
        Ok(Ran::NotApplicable)
    );
    let bad = world.try_run(list::TOGGLE_LIST, &Args::new().with("kind", word("spiral")));
    assert_eq!(bad, Err(CommandError::BadArg(Arc::from("kind"))));
    world.caret(1, 0);
    let bad = world.try_run(list::SET_LIST_START, &Args::new().with("value", int(0)));
    assert_eq!(bad, Err(CommandError::BadArg(Arc::from("value"))));
    world.settle();
}

#[test]
fn a_label_stands_before_the_first_line_of_its_item_on_the_side_lines_start() {
    let mut world = World::new(sheet(260, 2000));
    world.write(&[LATIN, ARABIC]);
    let geometry = world.pages.geometry();
    let before: Vec<Au> =
        pieces(&world.settle()[0], &geometry).iter().map(|piece| piece.text.para.rows[0].x).collect();
    world.list(0, list::DECIMAL);
    world.list(1, list::DECIMAL);
    world.caret(1, 0);
    world.run(list::INDENT_LIST, &Args::new());
    let pages = world.settle();
    let found = pieces(&pages[0], &geometry);
    let (latin, arabic) = (&found[0], &found[1]);
    // One step in for the first level and two for the second, on the side the lines start.
    assert_eq!(latin.text.para.rows[0].x, before[0].plus(list::STEP));
    assert_eq!(latin.text.para.lead, list::STEP);
    assert_eq!(arabic.text.para.lead, list::STEP.times(2));
    assert!(arabic.text.para.rtl && !latin.text.para.rtl);
    // What is drawn first for each block is its label: one run of two glyphs, on the first line's
    // baseline, ending a gap before the text on the left and starting a gap after it on the right.
    let list = paint(&pages[0]);
    let runs: Vec<(Au, Au, usize)> = list
        .items
        .iter()
        .filter_map(|item| match item {
            Item::Glyphs { x, y, glyphs, .. } => Some((*x, *y, glyphs.len())),
            Item::Fill { .. } | Item::Image { .. } => None,
        })
        .collect();
    let label = latin.text.label.as_ref().unwrap();
    let width = label.rows[0].line.width;
    assert_eq!(&*label.text, "1.");
    let gap = ed_api::inline::LABEL_GAP;
    assert_eq!(
        runs[0],
        (latin.x.plus(list::STEP).minus(gap).minus(width), latin.y.plus(latin.text.para.rows[0].baseline), 2)
    );
    let second = arabic.text.label.as_ref().unwrap();
    assert_eq!(&*second.text, "1.");
    let right = arabic.x.plus(pt(240)).minus(list::STEP.times(2)).plus(gap);
    let at = runs.iter().position(|run| run.0 == right).expect("a label right of the Arabic text");
    assert_eq!(runs[at].1, arabic.y.plus(arabic.text.para.rows[0].baseline));
    // In a block read from the right the full stop is drawn left of the number.
    assert!(second.rtl && second.rows[0].line.seen.len() == 2);
    // The label keeps to where the first line starts, whatever the later lines do, after the block's
    // own indent; and it is set in the look the block's text starts from: large and bold in a title.
    world.caret(0, 0);
    let ten = int(i64::from(pt(10).0));
    let indents = Args::new().with(paragraph::INDENT_START, ten.clone()).with(paragraph::FIRST_LINE, ten);
    world.run(paragraph::SET_INDENT, &indents.with(paragraph::HANGING, int(i64::from(pt(30).0))));
    world.run(heading::SET_HEADING, &Args::new().with("level", int(1)));
    let pages = world.settle();
    let found = pieces(&pages[0], &geometry);
    assert_eq!(found[0].text.para.lead, list::STEP.plus(pt(20)));
    let label = found[0].text.label.as_ref().unwrap();
    assert_eq!(label.shaped.items[0].size, pt(20));
    let runs = glyph_runs(&paint(&pages[0]));
    assert_eq!(runs[0].1, pt(20), "the label is drawn first, in the title's size");
}

#[test]
fn only_the_first_part_of_an_item_has_its_label_and_a_new_number_costs_no_shaping() {
    let mut world = World::new(sheet(260, 20 + 6 * 16));
    world.write(&[LATIN, LATIN, LATIN, LATIN]);
    for block in 0..4 {
        world.list(block, list::DECIMAL);
    }
    let pages = world.settle();
    assert!(pages.len() > 2);
    let geometry = world.pages.geometry();
    let mut labelled = Vec::new();
    for page in &pages {
        for piece in pieces(page, &geometry) {
            assert_eq!(piece.text.label.is_some(), piece.text.rows.start == 0);
            labelled.extend(piece.text.label.as_ref().map(|label| label.text.to_string()));
        }
    }
    assert_eq!(labelled, ["1.", "2.", "3.", "4."]);
    // The first item leaves its list: every other item has a new number, and none is shaped again.
    let before = world.pages.stats();
    world.list(0, list::DECIMAL);
    assert_eq!(world.labels(), ["", "1.", "2.", "3."]);
    let pages = world.settle();
    let after = world.pages.stats();
    assert_eq!(after.prepared - before.prepared, 1, "only the block that changed is prepared again");
    let shown: Vec<String> = pages
        .iter()
        .flat_map(|page| pieces(page, &geometry))
        .filter_map(|piece| piece.text.label.as_ref().map(|label| label.text.to_string()))
        .collect();
    assert_eq!(shown, ["1.", "2.", "3."]);
}

#[test]
fn keys_in_a_list_end_it_take_the_label_away_and_carry_it_on() {
    let mut world = World::new(sheet(260, 2000));
    world.write(&["one", "two"]);
    world.list(0, list::DECIMAL);
    world.list(1, list::DECIMAL);
    world.start_at(0, Some(5));
    // A new block in the middle or at the end of an item is the next item; the number to start from
    // stays with the first half.
    world.caret(0, 3);
    world.run(editing::SPLIT_BLOCK, &Args::new());
    assert_eq!(
        (world.texts(), world.labels()),
        (vec!["one".into(), String::new(), "two".into()], vec!["5.".into(), "6.".into(), "7.".to_owned()])
    );
    // At the start of an item with text a new block is made as anywhere: an empty item above it.
    world.caret(2, 0);
    world.run(editing::SPLIT_BLOCK, &Args::new());
    assert_eq!(world.texts(), ["one", "", "", "two"]);
    world.caret(2, 0);
    world.run(DROP, &Args::new());
    world.caret(1, 0);
    // Asked for again in the empty item it leaves the list instead, and no block is made.
    world.run(editing::SPLIT_BLOCK, &Args::new());
    assert_eq!(
        (world.texts().len(), world.labels()),
        (3, vec!["5.".to_owned(), String::new(), "6.".to_owned()])
    );
    world.run(editing::SPLIT_BLOCK, &Args::new());
    assert_eq!(world.texts().len(), 4, "outside a list an empty block splits as ever");
    // A deeper empty item goes up a level first.
    world.list(2, list::DECIMAL);
    world.run(list::INDENT_LIST, &Args::new());
    world.run(editing::SPLIT_BLOCK, &Args::new());
    assert_eq!((world.texts().len(), world.labels()[2].as_str()), (4, "1."));
    world.run(editing::SPLIT_BLOCK, &Args::new());
    assert_eq!((world.texts().len(), world.labels()[2].as_str()), (4, ""));
    // Erasing backwards at the start of an item takes its label away and leaves its text; again, it
    // joins the block before.
    world.caret(3, 0);
    world.run(editing::DELETE_BACKWARD, &Args::new());
    assert_eq!((world.texts()[3].as_str(), world.labels()[3].as_str()), ("two", ""));
    world.caret(0, 2);
    world.run(editing::DELETE_BACKWARD, &Args::new());
    assert_eq!(
        (world.texts()[0].as_str(), world.labels()[0].as_str()),
        ("oe", "5."),
        "inside an item it erases"
    );
    world.pick(0, 0, 1);
    world.run(editing::DELETE_BACKWARD, &Args::new());
    assert_eq!(
        (world.texts()[0].as_str(), world.labels()[0].as_str()),
        ("e", "5."),
        "with text picked it erases"
    );
    world.settle();
}

#[test]
fn a_page_break_before_a_block_stays_with_its_first_half() {
    let mut world = World::new(sheet(260, 2000));
    world.write(&["first", "second half"]);
    world.caret(1, 0);
    world.run(paragraph::SET_KEEP, &Args::new().with(paragraph::PAGE_BREAK, AttrValue::Bool(true)));
    world.run(paragraph::SET_ALIGN, &Args::new().with("value", word("center")));
    assert_eq!(world.settle().len(), 2);
    world.caret(1, 6);
    world.run(editing::SPLIT_BLOCK, &Args::new());
    assert_eq!(world.settle().len(), 2, "one break, not two");
    let last = world.doc().node(world.block(2)).unwrap();
    let kept: Vec<_> = last.attrs().filter(|(_, value, _)| value.is_some()).map(|(key, ..)| key).collect();
    assert_eq!(kept, [attr_key(&Name::new(paragraph::ALIGN))]);
}

impl World {
    /// For each letter of a block, whether it is bold.
    fn bold(&self, block: usize) -> String {
        let doc = self.doc();
        let node = self.block(block);
        let key = ed_api::prop_key(&Name::new(marks::BOLD), true);
        let ids = doc.ids_between(node, 0, doc.text_len(node).unwrap()).unwrap();
        let mut out = String::new();
        for range in ids.iter() {
            for (part, props) in doc.char_props(range) {
                let sign = if props.get(key).is_some() { 'B' } else { '-' };
                out.extend(std::iter::repeat_n(sign, (part.end - part.start) as usize));
            }
        }
        out
    }

    fn attr(&self, block: usize, name: &str) -> Option<AttrValue> {
        self.doc().node(self.block(block)).unwrap().attr(attr_key(&Name::new(name))).cloned()
    }
}

#[test]
fn a_look_is_given_to_all_the_text_picked_over_several_blocks() {
    let mut world = World::new(sheet(260, 2000));
    world.write(&["first", "second", "third", "fourth"]);
    world.across((0, 2), (2, 1));
    world.run(marks::TOGGLE_BOLD, &Args::new());
    let all = |world: &World| (0..4).map(|block| world.bold(block)).collect::<Vec<_>>();
    assert_eq!(all(&world), ["--BBB", "BBBBBB", "B----", "------"]);
    // Where only part of what is picked has the look, all of it gets it; where all has it, it goes.
    world.across((1, 3), (3, 2));
    world.run(marks::TOGGLE_BOLD, &Args::new());
    assert_eq!(all(&world), ["--BBB", "BBBBBB", "BBBBB", "BB----"]);
    world.across((3, 1), (0, 4));
    world.run(marks::TOGGLE_BOLD, &Args::new());
    assert_eq!(all(&world), ["--BB-", "------", "-----", "-B----"], "picked from the end backwards");
    // A value is given the same way, and one that makes no sense is refused before anything is done.
    world.across((0, 0), (3, 6));
    let bad = world.try_run(marks::SET_SIZE, &Args::new().with("value", int(0)));
    assert_eq!(bad, Err(CommandError::BadArg(Arc::from("value"))));
    world.run(marks::SET_SIZE, &Args::new().with("value", int(i64::from(pt(20).0))));
    let pages = world.settle();
    let sizes: Vec<Au> = glyph_runs(&paint(&pages[0])).iter().map(|run| run.1).collect();
    assert!(sizes.len() >= 4 && sizes.iter().all(|size| *size == pt(20)), "{sizes:?}");
}

#[test]
fn a_setting_is_given_to_every_block_picked() {
    let mut world = World::new(sheet(260, 2000));
    world.write(&["first", "second", "third", "fourth"]);
    let center = Args::new().with("value", word("center"));
    let aligned =
        |world: &World| (0..4).map(|block| world.attr(block, paragraph::ALIGN).is_some()).collect::<Vec<_>>();
    // From inside the first block to the very start of the fourth: the fourth is not one of them.
    world.across((0, 3), (3, 0));
    world.run(paragraph::SET_ALIGN, &center);
    assert_eq!(aligned(&world), [true, true, true, false]);
    world.across((3, 2), (2, 5));
    world.run(paragraph::SET_ALIGN, &Args::new());
    assert_eq!(aligned(&world), [true, true, false, false], "taken away from two, picked backwards");
    world.across((1, 6), (2, 0));
    world.run(paragraph::SET_ALIGN, &Args::new());
    assert_eq!(aligned(&world), [true, false, false, false], "a block picked only at its end is one of them");
    // Several settings at once, a line height, and a title, each on every block picked.
    world.across((1, 0), (3, 1));
    let ten = int(i64::from(pt(10).0));
    let both =
        Args::new().with(paragraph::INDENT_START, ten.clone()).with(paragraph::SPACE_AFTER, ten.clone());
    world.run(paragraph::SET_INDENT, &both);
    world.run(paragraph::SET_LINE_HEIGHT, &Args::new().with("percent", int(150)));
    world.run(heading::SET_HEADING, &Args::new().with("level", int(2)));
    for block in 1..4 {
        assert_eq!(world.attr(block, paragraph::INDENT_START), Some(ten.clone()));
        assert_eq!(world.attr(block, paragraph::SPACE_AFTER), None, "not a setting of that command");
        assert_eq!(world.attr(block, paragraph::LINE_PERCENT), Some(int(150)));
        assert_eq!(world.attr(block, heading::LEVEL), Some(int(2)));
    }
    assert_eq!(world.attr(0, heading::LEVEL), None);
    assert_eq!(world.attr(0, paragraph::LINE_PERCENT), None);
    // A block of another kind among them is left as it is; the others still change.
    world.across((1, 0), (3, 1));
    world.run(heading::SET_HEADING, &Args::new());
    world.caret(2, 0);
    world.run(QUOTE, &Args::new());
    world.across((0, 0), (3, 1));
    world.run(heading::SET_HEADING, &Args::new().with("level", int(4)));
    let levels: Vec<_> = (0..4).map(|block| world.attr(block, heading::LEVEL)).collect();
    assert_eq!(levels, [Some(int(4)), Some(int(4)), None, Some(int(4))]);
    assert_eq!(world.try_run(paragraph::SET_INDENT, &Args::new()), Ok(Ran::NotApplicable));
    world.settle();
}

#[test]
fn a_list_is_made_of_every_block_picked() {
    let mut world = World::new(sheet(260, 2000));
    world.write(&["plain", "a", "b", "c", "after"]);
    let decimal = Args::new().with("kind", word(list::DECIMAL));
    world.across((1, 0), (3, 1));
    world.run(list::TOGGLE_LIST, &decimal);
    assert_eq!(world.labels(), ["", "1.", "2.", "3.", ""]);
    // Only the first of them is told where to start.
    assert_eq!((world.attr(1, list::START), world.attr(2, list::START)), (Some(int(1)), None));
    // All of them one level in, then the count started again at the first of those picked.
    world.across((2, 0), (3, 1));
    world.run(list::INDENT_LIST, &Args::new());
    assert_eq!(world.labels(), ["", "1.", "1.", "2.", ""]);
    world.run(list::SET_LIST_START, &Args::new().with("value", int(4)));
    assert_eq!(world.labels(), ["", "1.", "4.", "5.", ""]);
    // Picked with blocks that are no items: a move by a level moves the items only; the kind chosen
    // goes on all of them, since not all had it; chosen again it is taken from all.
    world.across((0, 0), (4, 2));
    world.run(list::OUTDENT_LIST, &Args::new());
    assert_eq!(world.labels(), ["", "", "4.", "5.", ""], "the top item left, the deeper two came up");
    world.run(list::TOGGLE_LIST, &decimal);
    assert_eq!(world.labels(), ["1.", "2.", "4.", "5.", "6."]);
    world.run(list::TOGGLE_LIST, &decimal);
    assert_eq!(world.labels(), ["", "", "", "", ""]);
    for block in 0..5 {
        let node = world.doc().node(world.block(block)).unwrap();
        assert_eq!(node.attrs().filter(|(_, value, _)| value.is_some()).count(), 0);
    }
    assert_eq!(world.try_run(list::OUTDENT_LIST, &Args::new()), Ok(Ran::NotApplicable));
    world.settle();
}

impl World {
    fn table(&mut self, block: usize, rows: i64, cols: i64) {
        self.caret(block, 0);
        self.run(table::INSERT_TABLE, &Args::new().with("rows", int(rows)).with("cols", int(cols)));
    }

    /// Write a letter and a number into every block of text that is empty, in reading order.
    fn name_cells(&mut self) {
        for block in 0..text_blocks(self.doc()).len() {
            if self.texts()[block].is_empty() {
                self.caret(block, 0);
                self.type_text(&format!("c{block}"));
            }
        }
    }
}

/// The black lines of a page: (x, y, width, height) in points and 64ths.
fn rules(list: &List) -> Vec<ed_display::Rect> {
    let rule = |item: &Item| match item {
        Item::Fill { rect, color } if *color == ed_product_clm::TABLE_LINES => Some(*rect),
        _ => None,
    };
    list.items.iter().filter_map(rule).collect()
}

#[test]
fn a_table_puts_its_cells_in_columns_of_equal_width_between_its_lines() {
    let mut world = World::new(sheet(260, 2000));
    world.write(&["before"]);
    world.table(0, 2, 3);
    // Six cells and a block to write in after the table; the caret is in the first cell.
    assert_eq!((world.texts().len(), world.head()), (8, (1, 0)));
    world.name_cells();
    assert_eq!(world.texts(), ["before", "c1", "c2", "c3", "c4", "c5", "c6", "c7"]);
    let pages = world.settle();
    let geometry = world.pages.geometry();
    let found = pieces(&pages[0], &geometry);
    let (column, line) = (pt(80), found[0].fragment.size.block);
    let top = found[0].y.plus(line).plus(pt(6));
    let row = line.plus(table::PAD_V.times(2));
    for (at, piece) in found[1..7].iter().enumerate() {
        let (r, c) = ((at / 3) as u32, (at % 3) as u32);
        assert_eq!(piece.x, pt(10).plus(column.times(c)).plus(table::PAD), "cell {at}");
        assert_eq!(piece.y, top.plus(row.times(r)).plus(table::PAD_V), "cell {at}");
        assert_eq!(piece.fragment.size.inline, column.minus(table::PAD.times(2)));
    }
    assert_eq!(found[7].y, top.plus(row.times(2)).plus(pt(6)), "six points below the table");
    // Three lines across and four down, each as long as the table.
    let lines = rules(&paint(&pages[0]));
    let across: Vec<_> = lines.iter().filter(|rule| rule.height == table::RULE).collect();
    let down: Vec<_> = lines.iter().filter(|rule| rule.width == table::RULE).collect();
    assert_eq!((across.len(), down.len()), (3, 4));
    for (at, rule) in across.iter().enumerate() {
        assert_eq!((rule.x, rule.y), (pt(10), top.plus(row.times(at as u32))));
        assert_eq!(rule.width, pt(240).plus(table::RULE));
    }
    for (at, rule) in down.iter().enumerate() {
        assert_eq!((rule.x, rule.y), (pt(10).plus(column.times(at as u32)), top));
        assert_eq!(rule.height, row.times(2).plus(table::RULE));
    }
    // A row is as tall as its tallest cell: the row below moves down, the cell beside stays at the top.
    world.caret(2, 0);
    world.type_text(LATIN);
    let pages = world.settle();
    let found = pieces(&pages[0], &geometry);
    assert!(found[2].fragment.size.block > line.times(3));
    assert_eq!(found[4].y, found[2].y.plus(found[2].fragment.size.block).plus(table::PAD_V.times(2)));
    assert_eq!(found[1].y, found[2].y);
    assert_eq!(found[3].fragment.size.block, line);
}

#[test]
fn the_tab_key_goes_from_cell_to_cell_and_makes_a_row_after_the_last() {
    let mut world = World::new(sheet(260, 2000));
    world.write(&["before"]);
    world.table(0, 2, 2);
    world.name_cells();
    world.caret(1, 0);
    let tab = |world: &mut World, back: bool| {
        world.run(if back { editing::BACK_TAB } else { editing::TAB }, &Args::new());
        world.kept()
    };
    assert_eq!(tab(&mut world, false), (2, 0));
    // What the cell holds is picked, from its start to its end: typed over, it is written anew.
    assert_eq!(world.head(), (2, 2));
    assert_eq!(tab(&mut world, false), (3, 0));
    assert_eq!(tab(&mut world, true), (2, 0));
    assert_eq!(tab(&mut world, true), (1, 0));
    assert_eq!(tab(&mut world, true), (1, 0), "nothing before the first cell");
    world.type_text("new");
    assert_eq!(world.texts()[1], "new");
    world.editor.undo().unwrap();
    world.caret(4, 1);
    assert_eq!(tab(&mut world, false), (5, 0), "past the last cell a row is made");
    assert_eq!(world.texts(), ["before", "c1", "c2", "c3", "c4", "", "", "c5"]);
    // Outside a table the key writes a tab, and with shift does nothing; in a list it moves the item.
    world.caret(0, 6);
    world.run(editing::TAB, &Args::new());
    assert_eq!(world.texts()[0], "before\t");
    assert_eq!(world.try_run(editing::BACK_TAB, &Args::new()), Ok(Ran::NotApplicable));
    world.list(0, list::DECIMAL);
    world.run(editing::TAB, &Args::new());
    assert_eq!((world.texts()[0].as_str(), world.attr(0, list::LEVEL)), ("before\t", Some(int(1))));
    world.run(editing::BACK_TAB, &Args::new());
    assert_eq!(world.attr(0, list::LEVEL), None);
    // An item inside a cell is moved a level too: the list has the first say.
    world.list(1, list::BULLET);
    world.run(editing::TAB, &Args::new());
    assert_eq!((world.attr(1, list::LEVEL), world.head()), (Some(int(1)), (1, 0)));
    world.settle();
}

#[test]
fn rows_and_columns_are_added_beside_the_caret_s_and_taken_away() {
    let mut world = World::new(sheet(260, 2000));
    world.write(&["before"]);
    world.table(0, 2, 2);
    world.name_cells();
    let yes = |before: bool| Args::new().with("before", AttrValue::Bool(before));
    let cells = |world: &World| world.texts()[1..world.texts().len() - 1].join(" ");
    // From the second cell of the first row.
    world.caret(2, 0);
    world.run(table::ADD_ROW, &yes(false));
    assert_eq!(cells(&world), "c1 c2   c3 c4");
    world.run(table::ADD_ROW, &yes(true));
    assert_eq!(cells(&world), "  c1 c2   c3 c4");
    world.run(table::ADD_COLUMN, &yes(false));
    assert_eq!(cells(&world), "   c1 c2     c3 c4 ");
    world.run(table::ADD_COLUMN, &yes(true));
    assert_eq!(cells(&world), "    c1  c2      c3  c4 ");
    assert_eq!(world.head().1, 0);
    world.settle();
    // Taking away the caret's column, then its row: the caret goes to the cell that takes its place.
    let at = world.head().0;
    assert_eq!(world.texts()[at], "c2");
    world.run(table::DELETE_COLUMN, &Args::new());
    assert_eq!(cells(&world), "   c1      c3  ");
    assert_eq!(world.head(), (6, 0), "the second row's cell in the column after it");
    world.caret(4, 0);
    assert_eq!(world.texts()[4], "c1");
    world.run(table::DELETE_ROW, &Args::new());
    assert_eq!(cells(&world), "      c3  ");
    world.settle();
    // The last column goes to the one before it; the last row or column takes the table with it.
    let cells_now = world.texts().len() - 2;
    assert_eq!(cells_now, 9);
    world.caret(9, 0);
    world.run(table::DELETE_COLUMN, &Args::new());
    assert_eq!(world.texts().len() - 2, 6);
    for _ in 0..2 {
        world.run(table::DELETE_ROW, &Args::new());
    }
    assert_eq!(world.texts().len() - 2, 2);
    world.run(table::DELETE_ROW, &Args::new());
    assert_eq!((world.texts(), world.head()), (vec!["before".to_owned(), "c5".to_owned()], (1, 0)));
    // Outside a table there is nothing to add to or take from; undo brings the table back.
    for name in
        [table::ADD_ROW, table::ADD_COLUMN, table::DELETE_ROW, table::DELETE_COLUMN, table::DELETE_TABLE]
    {
        assert_eq!(world.try_run(name, &Args::new()), Ok(Ran::NotApplicable), "{name}");
    }
    world.editor.undo().unwrap();
    assert_eq!(world.texts().len(), 4);
    world.settle();
}

#[test]
fn a_table_is_made_where_it_makes_sense_and_goes_whole() {
    let mut world = World::new(sheet(260, 2000));
    world.write(&["one", "two"]);
    for (rows, cols) in [(0, 2), (2, 0), (101, 2), (2, 21), (-1, 1)] {
        let args = Args::new().with("rows", int(rows)).with("cols", int(cols));
        assert!(world.try_run(table::INSERT_TABLE, &args).is_err(), "{rows} by {cols}");
    }
    assert!(world.try_run(table::INSERT_TABLE, &Args::new().with("rows", int(2))).is_err());
    let bad = world.try_run(table::ADD_ROW, &Args::new().with("before", int(1)));
    assert_eq!(bad, Err(CommandError::BadArg(Arc::from("before"))));
    // A cell holds blocks of text and tables, and no other kind of block: not the blocks for the head
    // of pages, nor a cell.
    let (cell, grid) = (kind_id(&Name::new(table::CELL)), kind_id(&Name::new(table::NODE)));
    let schema = world.registry.schema();
    assert!(schema.allows_child(cell, kind_id(&Name::new(paragraph::NODE))));
    assert!(schema.allows_child(cell, kind_id(&Name::new(heading::NODE))));
    assert!(schema.allows_child(cell, grid));
    assert!(!schema.allows_child(cell, kind_id(&Name::new(document::PAGE_HEAD))));
    assert!(!schema.allows_child(cell, cell));
    // Between two blocks no block is added after it; from inside a table the new one goes after it.
    world.table(0, 1, 2);
    assert_eq!((world.texts().len(), world.head()), (4, (1, 0)));
    world.caret(2, 0);
    world.run(table::INSERT_TABLE, &Args::new().with("rows", int(1)).with("cols", int(1)));
    assert_eq!((world.texts().len(), world.head()), (5, (3, 0)));
    world.name_cells();
    assert_eq!(world.texts(), ["one", "c1", "c2", "c3", "two"]);
    world.settle();
    // The table goes whole, and the caret to the block after it; the last block's table leaves the
    // caret before it.
    world.caret(3, 1);
    world.run(table::DELETE_TABLE, &Args::new());
    assert_eq!(
        (world.texts(), world.head()),
        (vec!["one".into(), "c1".into(), "c2".into(), "two".to_owned()], (3, 0))
    );
    world.caret(3, 0);
    world.run(DROP, &Args::new());
    world.caret(1, 0);
    world.run(table::DELETE_TABLE, &Args::new());
    // A table that ended the document had an empty paragraph put after it, to write on in.
    assert_eq!((world.texts(), world.head()), (vec!["one".to_owned(), String::new()], (1, 0)));
    world.settle();
}

#[test]
fn a_table_goes_over_pages_row_by_row_and_a_tall_row_cell_by_cell() {
    let mut world = World::new(sheet(260, 20 + 6 * 16));
    world.write(&["before"]);
    world.table(0, 12, 2);
    world.name_cells();
    let pages = world.settle();
    assert!(pages.len() >= 3, "{}", pages.len());
    let geometry = world.pages.geometry();
    // Every part of the table is ruled: a line above each of its rows and one below the last.
    let mut rows = 0;
    for page in &pages {
        let lines = rules(&paint(page));
        let across = lines.iter().filter(|rule| rule.height == table::RULE).count();
        let down = lines.iter().filter(|rule| rule.width == table::RULE).count();
        if across > 0 {
            assert_eq!(down, 3);
            rows += across - 1;
        }
    }
    assert_eq!(rows, 12);
    // A cell with more text than a page holds goes over the page by itself; the cell beside it does not.
    world.caret(3, 0);
    world.type_text(&[LATIN; 3].join(" "));
    let pages = world.settle();
    let tall = world.block(3);
    let parts: Vec<usize> = pages
        .iter()
        .map(|page| pieces(page, &geometry).iter().filter(|piece| piece.node == tall).count())
        .collect();
    assert!(parts.iter().sum::<usize>() >= 2, "{parts:?}");
    // Where the tall cell ends, the row below starts after the room under the one and above the other.
    let last = parts.iter().rposition(|count| *count > 0).unwrap();
    let found = pieces(&pages[last], &geometry);
    let end =
        found.iter().find(|piece| piece.node == tall).map(|piece| piece.y.plus(piece.fragment.size.block));
    let below = world.block(5);
    let next = found.iter().find(|piece| piece.node == below).map(|piece| piece.y);
    assert_eq!(next, end.map(|end| end.plus(table::PAD_V.times(2))));
    let beside = world.block(4);
    let once: usize = pages
        .iter()
        .map(|page| pieces(page, &geometry).iter().filter(|piece| piece.node == beside).count())
        .sum();
    assert_eq!(once, 1);
}

#[test]
fn the_document_says_what_sheet_it_is_written_on() {
    let mut world = World::new(sheet(260, 200));
    world.write(&[LATIN, ARABIC, MIXED]);
    let before = world.settle().len();
    let length = |points: i32| int(i64::from(pt(points).0));
    // A narrower sheet with wider margins: lines that start further in and are shorter.
    let args = Args::new().with(document::PAGE_WIDTH, length(200)).with(document::MARGIN_START, length(40));
    world.run(document::SET_PAGE, &args.with(document::MARGIN_TOP, length(30)));
    let narrow = Geometry { width: pt(200), start: pt(40), top: pt(30), ..sheet(260, 200) };
    let pages = world.settle();
    assert_eq!(world.pages.geometry(), narrow);
    assert!(pages.len() >= before);
    let first = &pieces(&pages[0], &narrow)[0];
    assert_eq!((first.x, first.y, first.fragment.size.inline), (pt(40), pt(30), pt(150)));
    // From the right: the margin where lines start is the right one.
    world.run(document::SET_PAGE, &Args::new().with(document::PAGE_DIRECTION, word("rtl")));
    world.pages.update(world.editor.view());
    assert!(world.pages.run(usize::MAX) && world.pages.geometry().rtl);
    let list = paint(&world.pages.pages()[0]);
    assert_eq!(extent(&list).0, pt(10), "Latin text starts at the left of the box, after the end margin");
    world.run(document::SET_PAGE, &Args::new().with(document::PAGE_DIRECTION, word("ltr")));
    // A setting taken away is as on the sheet the pages were given; one of nothing changes nothing.
    world.run(document::SET_PAGE, &Args::new().with(document::PAGE_WIDTH, AttrValue::Null));
    world.settle();
    assert_eq!(world.pages.geometry().width, pt(260));
    assert_eq!(world.try_run(document::SET_PAGE, &Args::new()), Ok(Ran::NotApplicable));
    // Lengths that make no sheet are refused.
    for (name, value) in [
        (document::PAGE_WIDTH, length(71)),
        (document::PAGE_HEIGHT, length(5001)),
        (document::MARGIN_TOP, int(-1)),
        (document::MARGIN_END, length(2001)),
        (document::MARGIN_BOTTOM, word("wide")),
        (document::PAGE_DIRECTION, word("up")),
        (document::PAGE_DIRECTION, int(1)),
    ] {
        let bad = world.try_run(document::SET_PAGE, &Args::new().with(name, value));
        assert_eq!(bad, Err(CommandError::BadArg(Arc::from(name))), "{name}");
    }
    // Undo by undo the old sheets come back.
    for _ in 0..3 {
        world.editor.undo().unwrap();
    }
    world.settle();
    assert_eq!(world.pages.geometry(), narrow);
}

#[test]
fn a_sheet_that_makes_no_sense_is_read_as_one_with_room_on_it() {
    let mut world = World::new(sheet(260, 200));
    world.write(&[LATIN]);
    let root = world.doc().root().id();
    let mut doc = world.doc().clone();
    let mut counter = 800;
    let mut set = |name: &str, value: AttrValue| {
        counter += 1;
        let key = attr_key(&Name::new(name));
        doc = doc.apply(&Op::SetAttr { op: id(7, counter), node: root, key, value: Some(value) }).unwrap().0;
    };
    set(document::PAGE_WIDTH, int(-5));
    set(document::PAGE_HEIGHT, int(i64::MAX));
    set(document::MARGIN_START, int(i64::MAX));
    set(document::MARGIN_END, int(i64::from(pt(50).0)));
    set(document::MARGIN_TOP, int(i64::from(pt(1990).0)));
    set(document::MARGIN_BOTTOM, int(i64::MIN));
    set(document::PAGE_DIRECTION, word("sideways"));
    let found = world.registry.layouts().geometry(&doc, sheet(260, 200));
    // The smallest sheet there is across, the largest down; margins that leave half an inch for text.
    assert_eq!((found.width, found.height), (pt(72), pt(5000)));
    assert_eq!((found.start, found.end), (pt(18), pt(18)));
    assert_eq!((found.top, found.bottom, found.rtl), (pt(1990), Au::ZERO, false));
    assert_eq!(found.body().inline, pt(36));
    let mut pages = Paginator::new(Arc::clone(world.registry.layouts()), Policy::default(), sheet(260, 200));
    pages.set_resources(Resources::new().with(book()));
    pages.update(&doc);
    assert!(pages.run(usize::MAX) && !pages.gave_up());
    assert_eq!(pages.geometry(), found);
    check(&doc, pages.pages());
    // The sheet given from outside changes only what the document does not say.
    pages.set_geometry(Geometry { rtl: true, ..sheet(300, 300) });
    assert_eq!(pages.geometry(), Geometry { rtl: true, ..found });
    assert!(pages.pages().is_empty(), "a new sheet makes every page again");
    // A document that says it starts at the left does, whatever the sheet from outside says.
    let key = attr_key(&Name::new(document::PAGE_DIRECTION));
    let op = Op::SetAttr { op: id(7, 899), node: root, key, value: Some(word("ltr")) };
    let doc = doc.apply(&op).unwrap().0;
    let left = world.registry.layouts().geometry(&doc, Geometry { rtl: true, ..sheet(300, 300) });
    assert!(!left.rtl);
}

#[test]
fn a_colour_behind_text_fills_its_line_and_a_link_is_blue_and_underlined() {
    let mut world = World::new(sheet(260, 2000));
    world.write(&["plain marked plain", "go to the site now"]);
    let yellow = 0xFFEE_0080_i64;
    world.pick(0, 6, 12);
    world.run(marks::SET_HIGHLIGHT, &Args::new().with("value", int(yellow)));
    world.pick(1, 6, 14);
    world.run(marks::SET_LINK, &Args::new().with("value", word("https://example.com/terms")));
    let pages = world.settle();
    let geometry = world.pages.geometry();
    let found = pieces(&pages[0], &geometry);
    let list = paint(&pages[0]);
    // The colour is drawn before the letters of its line, from the top of the line to its bottom, and
    // as wide as the marked letters.
    let fills: Vec<(usize, ed_display::Rect, Color)> = list
        .items
        .iter()
        .enumerate()
        .filter_map(|(at, item)| match item {
            Item::Fill { rect, color } => Some((at, *rect, *color)),
            Item::Glyphs { .. } | Item::Image { .. } => None,
        })
        .collect();
    let (at, behind, color) = fills[0];
    assert_eq!((at, color), (0, Color(yellow as u32)));
    let row = &found[0].text.para.rows[0];
    assert_eq!((behind.y, behind.height), (found[0].y, row.height));
    let runs = glyph_runs(&list);
    assert_eq!(runs[..3].iter().map(|run| run.3).collect::<Vec<_>>(), [6, 6, 6], "plain, marked, plain");
    assert!(behind.x > found[0].x.plus(pt(20)) && behind.width > pt(25) && behind.width < pt(45));
    // The link's letters are blue with a line under them of the same colour; the rest stays black.
    let blue = Color(marks::LINK_COLOR);
    let second: Vec<_> = runs[3..].iter().map(|run| (run.2, run.3)).collect();
    assert_eq!(second, [(Color::BLACK, 6), (blue, 8), (Color::BLACK, 4)]);
    assert_eq!(fills[1].2, blue);
    assert!(fills[1].1.height < pt(2) && fills[1].1.y > found[1].y);
    assert_eq!(fills.len(), 2);
    // A colour of its own has the last word over the link's; taking the link away takes the line.
    world.run(marks::SET_COLOR, &Args::new().with("value", int(0xAA00_00FF)));
    let pages = world.settle();
    let runs = glyph_runs(&paint(&pages[0]));
    assert_eq!(runs[4].2, Color(0xAA00_00FF));
    world.run(marks::SET_LINK, &Args::new());
    world.run(marks::SET_COLOR, &Args::new());
    world.pick(0, 6, 12);
    world.run(marks::SET_HIGHLIGHT, &Args::new());
    let pages = world.settle();
    assert_eq!(rules(&paint(&pages[0])).len(), 0);
    assert_eq!(paint(&pages[0]).items.len(), 2, "one run of letters to a line again");
}

#[test]
fn with_the_caret_in_a_link_the_whole_link_is_changed_or_taken_away() {
    let mut world = World::new(sheet(260, 2000));
    world.write(&["go to the site now"]);
    let to = |address: &str| Args::new().with("value", word(address));
    world.pick(0, 6, 14);
    world.run(marks::SET_LINK, &to("https://example.com/a"));
    // A look on part of it cuts its text in pieces; it is one link still.
    world.pick(0, 8, 10);
    world.run(marks::TOGGLE_BOLD, &Args::new());
    let links = |world: &mut World| -> Vec<(i32, i32, String)> {
        world.settle();
        let found = world.registry.landmarks(world.doc(), &world.pages).links;
        found.iter().map(|(_, rect, address)| (rect.x.0, rect.width.0, address.to_string())).collect()
    };
    let first = links(&mut world);
    assert_eq!(first.len(), 1);
    // The caret inside it, also right after its first letter and right before its last: the whole
    // link leads elsewhere, as wide as before.
    for (at, address) in
        [(9, "https://example.com/b"), (7, "https://example.com/c"), (13, "https://example.com/d")]
    {
        world.caret(0, at);
        world.run(marks::SET_LINK, &to(address));
        assert_eq!(links(&mut world), [(first[0].0, first[0].1, address.to_owned())], "{at}");
    }
    // The caret outside it, or at one of its ends: the link is as it was — what is said there is
    // about what is typed next, so that a link being written can be ended.
    for at in [3, 16, 6, 14] {
        world.caret(0, at);
        world.run(marks::SET_LINK, &to("https://example.com/e"));
        assert_eq!(links(&mut world), [(first[0].0, first[0].1, "https://example.com/d".to_owned())], "{at}");
        world.caret(0, at);
        world.run(marks::SET_LINK, &Args::new());
    }
    assert_eq!(links(&mut world), [(first[0].0, first[0].1, "https://example.com/d".to_owned())]);
    // Two links side by side are two: the caret in one takes that one away and leaves the other.
    world.pick(0, 0, 6);
    world.run(marks::SET_LINK, &to("https://example.com/x"));
    assert_eq!(links(&mut world).len(), 2);
    world.caret(0, 2);
    world.run(marks::SET_LINK, &Args::new());
    assert_eq!(links(&mut world), [(first[0].0, first[0].1, "https://example.com/d".to_owned())]);
    world.caret(0, 10);
    world.run(marks::SET_LINK, &Args::new());
    assert_eq!(links(&mut world), []);
    // Bold stays where it was.
    assert_eq!(world.texts(), ["go to the site now"]);
    world.doc().check().unwrap();
}

#[test]
fn a_link_leads_only_where_an_address_can() {
    let mut world = World::new(sheet(260, 2000));
    world.write(&["a link"]);
    world.pick(0, 2, 6);
    let long = format!("https://example.com/{}", "a".repeat(2040));
    for address in [
        "javascript:alert(1)",
        "JAVASCRIPT:alert(1)",
        "data:text/html,x",
        "example.com",
        "/relative",
        "https://",
        "mailto:",
        "https://exa mple.com",
        "https://example.com/\n",
        "",
        long.as_str(),
    ] {
        let bad = world.try_run(marks::SET_LINK, &Args::new().with("value", word(address)));
        assert_eq!(bad, Err(CommandError::BadArg(Arc::from("value"))), "{address}");
    }
    assert!(world.try_run(marks::SET_LINK, &Args::new().with("value", int(3))).is_err());
    for address in ["http://example.com", "HTTPS://Example.com/a?b=c#d", "mailto:someone@example.com"] {
        world.run(marks::SET_LINK, &Args::new().with("value", word(address)));
    }
    let bad = world.try_run(marks::SET_HIGHLIGHT, &Args::new().with("value", int(-1)));
    assert_eq!(bad, Err(CommandError::BadArg(Arc::from("value"))));
    let bad = world.try_run(marks::SET_HIGHLIGHT, &Args::new().with("value", int(1 << 32)));
    assert_eq!(bad, Err(CommandError::BadArg(Arc::from("value"))));
    // An address that got in some other way is not treated as a link: it has no look.
    let key = ed_api::prop_key(&Name::new(marks::LINK), true);
    let elems = world.doc().ids_between(world.block(0), 0, 6).unwrap();
    let odd = Some(word("javascript:alert(1)"));
    let doc = world.doc().apply(&Op::SetPropsOn { elems, changes: vec![(key, odd)] }).unwrap().0;
    let mut pages = Paginator::new(Arc::clone(world.registry.layouts()), Policy::default(), sheet(260, 2000));
    pages.set_resources(Resources::new().with(book()));
    pages.update(&doc);
    assert!(pages.run(usize::MAX));
    let list = paint(&pages.pages()[0]);
    assert_eq!(glyph_runs(&list).iter().map(|run| run.2).collect::<Vec<_>>(), [Color::BLACK]);
    assert_eq!(rules(&list).len(), 0);
}

impl World {
    fn picture(&mut self, block: usize, offset: usize, width: i32, height: i32) {
        self.caret(block, offset);
        let args = Args::new().with("src", word("/fixtures/images/red.png"));
        let length = |points: i32| int(i64::from(pt(points).0));
        self.run(image::INSERT_IMAGE, &args.with("width", length(width)).with("height", length(height)));
    }
}

/// The pictures of a page: where each is fetched from and its box.
#[test]
fn a_picture_says_in_words_what_it_shows() {
    let mut world = World::new(sheet(260, 2000));
    world.write(&["a  b"]);
    world.picture(0, 2, 20, 10);
    let told = |world: &World| -> Vec<Option<String>> {
        let found = world.registry.ask(&Name::new(image::IMAGES), world.doc(), &Args::new()).unwrap();
        let alt = |told: &ed_api::Told| match told.said.get("alt") {
            Some(AttrValue::Str(said)) => Some(said.to_string()),
            _ => None,
        };
        found.iter().map(alt).collect()
    };
    assert_eq!(told(&world), [None]);
    // The one picture that is picked is given its words; nothing else picked is.
    let say = |words: &str| Args::new().with("value", word(words));
    world.pick(0, 2, 3);
    world.run(image::SET_IMAGE_ALT, &say("The seal of the company"));
    assert_eq!(told(&world), [Some("The seal of the company".to_owned())]);
    world.pick(0, 1, 3);
    assert_eq!(
        world.try_run(image::SET_IMAGE_ALT, &say("x")),
        Ok(Ran::NotApplicable),
        "a space is picked too"
    );
    world.pick(0, 0, 1);
    assert_eq!(
        world.try_run(image::SET_IMAGE_ALT, &say("x")),
        Ok(Ran::NotApplicable),
        "a letter is no picture"
    );
    world.caret(0, 2);
    assert_eq!(world.try_run(image::SET_IMAGE_ALT, &say("x")), Ok(Ran::NotApplicable));
    assert_eq!(told(&world), [Some("The seal of the company".to_owned())]);
    // A line of words, not too long.
    world.pick(0, 2, 3);
    let bad = Err(CommandError::BadArg(Arc::from("value")));
    assert_eq!(world.try_run(image::SET_IMAGE_ALT, &say("two\nlines")), bad);
    assert_eq!(world.try_run(image::SET_IMAGE_ALT, &say(&"w".repeat(1001))), bad);
    assert_eq!(world.try_run(image::SET_IMAGE_ALT, &Args::new().with("value", int(3))), bad);
    assert!(world.try_run(image::SET_IMAGE_ALT, &say(&"w".repeat(1000))).is_ok());
    // The words go with the picture into the document read as prose — a Word file keeps them.
    world.run(image::SET_IMAGE_ALT, &say("Seal"));
    let prose = format!("{:?}", world.registry.prose(world.doc(), world.pages.geometry()).body);
    assert!(prose.contains(r#"said: Some("Seal")"#), "{prose}");
    // No words, or an empty one, take them away.
    world.run(image::SET_IMAGE_ALT, &say(""));
    assert_eq!(told(&world), [None]);
    world.run(image::SET_IMAGE_ALT, &say("Seal"));
    world.run(image::SET_IMAGE_ALT, &Args::new());
    assert_eq!(told(&world), [None]);
    // A picture is put in with its words; text typed after it is not described.
    world.caret(0, 4);
    let sized = Args::new()
        .with("src", word("/fixtures/images/red.png"))
        .with("width", int(640))
        .with("height", int(640));
    world.run(image::INSERT_IMAGE, &sized.clone().with("alt", word("A red square")));
    world.type_text("z");
    assert_eq!(told(&world), [None, Some("A red square".to_owned())]);
    assert_eq!(
        world.try_run(image::INSERT_IMAGE, &sized.with("alt", word("a\tb"))),
        Err(CommandError::BadArg(Arc::from("alt")))
    );
    world.doc().check().unwrap();
    world.settle();
}

fn pictures(list: &List) -> Vec<(String, ed_display::Rect)> {
    let picture = |item: &Item| match item {
        Item::Image { src, rect } => Some((src.to_string(), *rect)),
        _ => None,
    };
    list.items.iter().filter_map(picture).collect()
}

#[test]
fn a_picture_is_a_character_of_its_line_and_stands_on_the_baseline() {
    let mut world = World::new(sheet(260, 2000));
    world.write(&["abcd", "below"]);
    let geometry = world.pages.geometry();
    let before = world.settle();
    let plain = pieces(&before[0], &geometry)[0].text.para.rows[0].clone();
    world.picture(0, 2, 40, 30);
    assert_eq!((world.texts()[0].as_str(), world.head()), ("ab\u{FFFC}cd", (0, 3)));
    let pages = world.settle();
    let found = pieces(&pages[0], &geometry);
    let row = &found[0].text.para.rows[0];
    // The line is as tall above its baseline as the picture, and forty points wider.
    assert_eq!(row.line.width, plain.line.width.plus(pt(40)));
    assert_eq!(row.baseline, pt(30));
    assert_eq!(row.height, pt(30).plus(plain.height.minus(plain.baseline)));
    assert_eq!(found[1].y, found[0].y.plus(row.height));
    let list = paint(&pages[0]);
    let shown = pictures(&list);
    assert_eq!(shown.len(), 1);
    let (src, rect) = &shown[0];
    assert_eq!(src, "/fixtures/images/red.png");
    assert_eq!((rect.width, rect.height, rect.y), (pt(40), pt(30), found[0].y));
    // It stands between the letters: after "ab", before "cd".
    let runs = glyph_runs(&list);
    assert_eq!(runs[..2].iter().map(|run| run.3).collect::<Vec<_>>(), [2, 2]);
    let caret = |world: &World, offset: u64, affinity| {
        let at = Hit { node: world.block(0), offset, affinity };
        world.pages.caret(at).unwrap().1.x
    };
    assert_eq!(caret(&world, 2, Affinity::After), rect.x);
    assert_eq!(caret(&world, 3, Affinity::Before), rect.x.plus(pt(40)));
    // A click on its left half goes before it, on its right half after it.
    let click = |x: Au| ed_layout::hit(&pages[0], x, rect.y.plus(pt(5))).unwrap().offset;
    assert_eq!((click(rect.x.plus(pt(5))), click(rect.x.plus(pt(35)))), (2, 3));
    // Text typed after it is text; erasing backwards takes the picture whole.
    world.type_text("x");
    assert_eq!(world.texts()[0], "ab\u{FFFC}xcd");
    assert_eq!(pictures(&paint(&world.settle()[0])).len(), 1);
    world.run(editing::DELETE_BACKWARD, &Args::new());
    world.run(editing::DELETE_BACKWARD, &Args::new());
    assert_eq!(world.texts()[0], "abcd");
    assert_eq!(pictures(&paint(&world.settle()[0])).len(), 0);
}

#[test]
fn a_picture_wider_than_its_line_is_set_as_wide_as_the_line_and_keeps_its_shape() {
    let mut world = World::new(sheet(260, 2000));
    world.write(&["a"]);
    world.picture(0, 1, 480, 100);
    world.list(0, list::DECIMAL);
    let pages = world.settle();
    let geometry = world.pages.geometry();
    let shown = pictures(&paint(&pages[0]));
    // The line has 240 points less the item's 24: the picture is set to that, at the same shape.
    assert_eq!((shown[0].1.width, shown[0].1.height), (pt(216), pt(45)));
    assert_eq!(pieces(&pages[0], &geometry)[0].text.para.rows.len(), 2, "on a line of its own");
    // Its size can be set when it alone is picked.
    world.pick(0, 1, 2);
    let length = |points: i32| int(i64::from(pt(points).0));
    world.run(image::SET_IMAGE_SIZE, &Args::new().with("width", length(20)).with("height", length(10)));
    let shown = pictures(&paint(&world.settle()[0]));
    assert_eq!((shown[0].1.width, shown[0].1.height), (pt(20), pt(10)));
    world.pick(0, 0, 2);
    let both = Args::new().with("width", length(20)).with("height", length(10));
    assert_eq!(world.try_run(image::SET_IMAGE_SIZE, &both), Ok(Ran::NotApplicable), "a letter is picked too");
    world.pick(0, 0, 1);
    assert_eq!(world.try_run(image::SET_IMAGE_SIZE, &both), Ok(Ran::NotApplicable), "a letter is no picture");
    world.caret(0, 1);
    assert_eq!(world.try_run(image::SET_IMAGE_SIZE, &both), Ok(Ran::NotApplicable));
}

#[test]
fn a_picture_is_fetched_only_from_where_one_can_be_and_has_a_size_that_makes_sense() {
    let mut world = World::new(sheet(260, 2000));
    world.write(&["a"]);
    let length = |points: i32| int(i64::from(pt(points).0));
    let sized = || Args::new().with("width", length(10)).with("height", length(10));
    let long = format!("/{}", "a".repeat(2048));
    for src in [
        "javascript:alert(1)",
        "data:image/svg+xml;base64,AAAA",
        "data:text/html;base64,AAAA",
        "data:image/png;base64,",
        "data:image/png;base64,AA AA",
        "data:image/png,AAAA",
        "fill:12345",
        "fill:GGGGGGGG",
        "//other.example/a.png",
        "a.png",
        "",
        "/",
        "https://",
        "/a b.png",
        long.as_str(),
    ] {
        let bad = world.try_run(image::INSERT_IMAGE, &sized().with("src", word(src)));
        assert_eq!(bad, Err(CommandError::BadArg(Arc::from("src"))), "{src}");
    }
    assert!(world.try_run(image::INSERT_IMAGE, &sized()).is_err());
    for (width, height, name) in
        [(0, 10, "width"), (4001, 10, "width"), (10, 0, "height"), (10, 4001, "height")]
    {
        let args = Args::new()
            .with("src", word("/a.png"))
            .with("width", length(width))
            .with("height", length(height));
        assert_eq!(world.try_run(image::INSERT_IMAGE, &args), Err(CommandError::BadArg(Arc::from(name))));
    }
    for src in ["https://example.com/a.png", "HTTP://example.com/a.png", "/media/1/a.png"] {
        world.run(image::INSERT_IMAGE, &sized().with("src", word(src)));
    }
    assert_eq!(pictures(&paint(&world.settle()[0])).len(), 3);
    // A picture written into the document itself, of a kind that is only a picture.
    let mut inside = World::new(sheet(260, 2000));
    inside.write(&["a"]);
    for src in [
        "data:image/png;base64,iVBORw0KGgo=",
        "DATA:image/jpeg;base64,/9j/4AAQ+w==",
        "data:image/webp;base64,UklGR",
        "data:image/gif;base64,R0lG",
    ] {
        inside.run(image::INSERT_IMAGE, &sized().with("src", word(src)));
    }
    assert_eq!(pictures(&paint(&inside.settle()[0])).len(), 4);
    let huge = format!("data:image/png;base64,{}", "A".repeat(4 << 20));
    let bad = inside.try_run(image::INSERT_IMAGE, &sized().with("src", word(&huge)));
    assert_eq!(bad, Err(CommandError::BadArg(Arc::from("src"))), "more than four million letters");
    // Whatever is stored, a picture has a size, and what is no address is no picture.
    let prop = |name: &str| ed_api::prop_key(&Name::new(name), false);
    let mut doc = world.doc().clone();
    let mut set = |from: u64, changes: Vec<(ed_model::PropKey, Option<AttrValue>)>| {
        let elems = doc.ids_between(world.block(0), from, from + 1).unwrap();
        doc = doc.apply(&Op::SetPropsOn { elems, changes }).unwrap().0;
    };
    set(1, vec![(prop(image::WIDTH), Some(int(-9))), (prop(image::HEIGHT), Some(int(i64::MAX)))]);
    set(2, vec![(prop(image::WIDTH), Some(word("wide"))), (prop(image::HEIGHT), None)]);
    set(3, vec![(prop(image::IMAGE), Some(word("javascript:alert(1)")))]);
    let mut pages = Paginator::new(Arc::clone(world.registry.layouts()), Policy::default(), sheet(260, 9000));
    pages.set_resources(Resources::new().with(book()));
    pages.update(&doc);
    assert!(pages.run(usize::MAX) && !pages.gave_up());
    let shown = pictures(&paint(&pages.pages()[0]));
    let found: Vec<_> = shown.iter().map(|(_, rect)| (rect.width, rect.height)).collect();
    assert_eq!(found, [(pt(1), pt(4000)), (pt(100), pt(100))]);
}

#[test]
fn an_object_of_no_size_or_any_size_is_set_at_one_that_can_be_drawn() {
    let key = ed_api::prop_key(&Name::new(RAW_OBJECT), false);
    for (width, expected) in [(0, pt(1)), (-64, pt(1)), (i64::MAX, pt(240)), (640, pt(10))] {
        let mut world = World::new(sheet(260, 200));
        world.write(&["abc"]);
        let elems = world.doc().ids_between(world.block(0), 1, 2).unwrap();
        let op = Op::SetPropsOn { elems, changes: vec![(key, Some(int(width)))] };
        let doc = world.doc().apply(&op).unwrap().0;
        let mut pages =
            Paginator::new(Arc::clone(world.registry.layouts()), Policy::default(), sheet(260, 200));
        pages.set_resources(Resources::new().with(book()));
        pages.update(&doc);
        assert!(pages.run(usize::MAX) && !pages.gave_up());
        let shown = pictures(&paint(&pages.pages()[0]));
        assert_eq!((shown[0].1.width, shown[0].1.height), (expected, pt(1)), "width {width}");
    }
}

#[test]
fn a_picture_takes_the_look_beside_it_and_two_pictures_are_not_one() {
    let mut world = World::new(sheet(260, 2000));
    world.write(&[""]);
    world.run(marks::TOGGLE_BOLD, &Args::new());
    world.type_text("ab");
    world.picture(0, 2, 10, 10);
    world.type_text("x");
    assert_eq!(world.bold(0), "BBBB", "the letter after the picture is set as the letters before it");
    world.picture(0, 3, 10, 10);
    world.pick(0, 2, 4);
    let length = |points: i32| int(i64::from(pt(points).0));
    let args = Args::new().with("width", length(20)).with("height", length(20));
    assert_eq!(
        world.try_run(image::SET_IMAGE_SIZE, &args),
        Ok(Ran::NotApplicable),
        "two pictures are picked"
    );
    assert_eq!(pictures(&paint(&world.settle()[0])).len(), 2);
}

/// The left and right edge of the letters of a row, white space not counted, from the left of its box.
fn letters(para: &ed_api::inline::Para, row: &ed_api::inline::Row) -> (Au, Au) {
    let solid = |seen: &&ed_text::Seen| {
        let cluster = &para.shaped.clusters[seen.cluster];
        !cluster.space && !cluster.tab && !cluster.hidden
    };
    let left = row.line.seen.iter().filter(solid).map(|seen| row.x.plus(seen.x)).min().unwrap();
    let right =
        row.line.seen.iter().filter(solid).map(|seen| row.x.plus(seen.x).plus(seen.width)).max().unwrap();
    (left, right)
}

#[test]
fn a_justified_block_fills_every_line_but_its_last_from_edge_to_edge() {
    for text in [LATIN, ARABIC, MIXED] {
        let mut world = World::new(sheet(260, 2000));
        world.write(&[text]);
        let geometry = world.pages.geometry();
        let plain = world.settle();
        let before = Arc::clone(&pieces(&plain[0], &geometry)[0].text.para);
        world.run(paragraph::SET_ALIGN, &Args::new().with("value", word("justify")));
        let pages = world.settle();
        let para = Arc::clone(&pieces(&pages[0], &geometry)[0].text.para);
        assert_eq!(para.rows.len(), before.rows.len(), "the same lines, set wider");
        let last = para.rows.len() - 1;
        assert!(last >= 2);
        for (at, row) in para.rows.iter().enumerate() {
            let (left, right) = letters(&para, row);
            if at < last {
                assert_eq!((left, right), (Au::ZERO, pt(240)), "line {at} of {text:?}");
            } else {
                // The last line is set as it was: at the edge its block starts from.
                assert_eq!((left, right), letters(&before, &before.rows[at]), "the last line");
            }
            // The same letters on the same lines, and only spaces grew.
            assert_eq!(
                (row.line.start, row.line.end),
                (before.rows[at].line.start, before.rows[at].line.end)
            );
            for (seen, was) in row.line.seen.iter().zip(&before.rows[at].line.seen) {
                let space = para.shaped.clusters[seen.cluster].space;
                assert_eq!(seen.cluster, was.cluster);
                assert!(seen.width == was.width || (space && seen.width > was.width));
            }
        }
        // The spaces of a line grow alike: by the same amount, or one unit more.
        let row = &para.rows[0];
        let grown: Vec<i32> = row
            .line
            .seen
            .iter()
            .zip(&before.rows[0].line.seen)
            .map(|(seen, was)| seen.width.0 - was.width.0)
            .filter(|grown| *grown > 0)
            .collect();
        let (smallest, largest) = (grown.iter().min().unwrap(), grown.iter().max().unwrap());
        assert!(largest - smallest <= 1 && grown.len() > 2, "{grown:?}");
    }
}

#[test]
fn a_line_that_ends_because_the_text_says_so_is_not_stretched() {
    let mut world = World::new(sheet(260, 2000));
    world
        .write(&["two words\nand a second line that is long enough to go on to a third line of text", "x y"]);
    world.across((0, 0), (1, 3));
    world.run(paragraph::SET_ALIGN, &Args::new().with("value", word("justify")));
    let pages = world.settle();
    let geometry = world.pages.geometry();
    let found = pieces(&pages[0], &geometry);
    let para = &found[0].text.para;
    assert_eq!(letters(para, &para.rows[0]).1, ed_text::solid(&para.shaped, 0, para.rows[0].line.end));
    assert_eq!(letters(para, &para.rows[1]), (Au::ZERO, pt(240)));
    let short = &found[1].text.para;
    assert!(letters(short, &short.rows[0]).1 < pt(30), "one line is a last line");
    // Between its indents: a line is filled to where its room ends, not to the edge of the box.
    world.caret(0, 0);
    let length = |points: i32| int(i64::from(pt(points).0));
    let indents =
        Args::new().with(paragraph::INDENT_START, length(20)).with(paragraph::INDENT_END, length(10));
    world.run(paragraph::SET_INDENT, &indents);
    let pages = world.settle();
    let para = &pieces(&pages[0], &geometry)[0].text.para;
    assert_eq!(letters(para, &para.rows[1]), (pt(20), pt(230)));
    // A tab keeps what stands before it where it is: only the spaces after it grow.
    let mut world = World::new(sheet(260, 2000));
    world.write(&["a b c\tand a line that is long enough to go on to a second line of text here"]);
    let plain = Arc::clone(&pieces(&world.settle()[0], &geometry)[0].text.para);
    world.run(paragraph::SET_ALIGN, &Args::new().with("value", word("justify")));
    let para = Arc::clone(&pieces(&world.settle()[0], &geometry)[0].text.para);
    let widths = |para: &ed_api::inline::Para| -> Vec<Au> {
        para.rows[0].line.seen.iter().map(|seen| seen.width).collect()
    };
    let (now, was) = (widths(&para), widths(&plain));
    assert_eq!(now[..6], was[..6], "up to and with the tab");
    assert!(now[6..].iter().zip(&was[6..]).any(|(now, was)| now > was));
    assert_eq!(letters(&para, &para.rows[0]).1, pt(240));
}

#[test]
fn what_is_picked_goes_wherever_it_reaches_and_whole_blocks_between_go_with_it() {
    let start = || {
        let mut world = World::new(sheet(260, 2000));
        world.write(&["before"]);
        world.table(0, 2, 2);
        world.name_cells();
        assert_eq!(world.texts(), ["before", "c1", "c2", "c3", "c4", "c5"]);
        world
    };
    let erase = |world: &mut World, from: (usize, usize), to: (usize, usize)| {
        world.across(from, to);
        world.run(editing::DELETE_BACKWARD, &Args::new());
        world.settle();
        (world.texts().join("|"), world.head())
    };
    // From a block before the table to the block after it: the table goes and the two blocks are one.
    let mut world = start();
    assert_eq!(erase(&mut world, (0, 3), (5, 1)), ("bef5".to_owned(), (0, 3)));
    world.editor.undo().unwrap();
    assert_eq!(world.texts(), ["before", "c1", "c2", "c3", "c4", "c5"], "and comes back whole");
    world.settle();
    // The other way round it is the same, and it takes four changes: two stretches of text, the table
    // by itself, the join.
    let mut world = start();
    world.across((5, 1), (0, 3));
    let Ok(Ran::Sent(txn)) = world.try_run(editing::DELETE_FORWARD, &Args::new()) else {
        panic!("the picked text is erased")
    };
    assert_eq!((txn.ops.len(), world.texts(), world.head()), (4, vec!["bef5".to_owned()], (0, 3)));
    // Everything picked: one empty block is left.
    let mut world = start();
    assert_eq!(erase(&mut world, (0, 0), (5, 2)), (String::new(), (0, 0)));
    // Inside one table what is picked is cells, from the one's to the other's as corners: each is
    // emptied whole and stays, and a cell between them in reading order that is not among them
    // keeps its text.
    let mut world = start();
    assert_eq!(erase(&mut world, (2, 1), (4, 1)), ("before|c1||c3||c5".to_owned(), (2, 0)));
    // Into a table from before it, and out of one to after it: nothing is joined, no cell goes.
    let mut world = start();
    assert_eq!(erase(&mut world, (0, 2), (2, 1)), ("be||2|c3|c4|c5".to_owned(), (0, 2)));
    let mut world = start();
    assert_eq!(erase(&mut world, (3, 1), (5, 1)), ("before|c1|c2|c||5".to_owned(), (3, 1)));
    // Typing takes the place of what was picked, wherever it reached.
    let mut world = start();
    world.across((0, 3), (5, 1));
    world.type_text("X");
    assert_eq!(world.texts(), ["befX5"]);
    let mut world = start();
    world.across((1, 1), (3, 1));
    world.type_text("X");
    assert_eq!(world.texts(), ["before", "X", "c2", "", "c4", "c5"], "the two cells of the first column");
    world.settle();
    // A cell with three blocks: picked from the first to the third, the second goes and the two are
    // one, inside the cell. Picked from before the table into the cell's second block, nothing is
    // joined: that block has a block before it, but not the one the selection started in.
    let mut world = start();
    world.caret(1, 2);
    world.run(editing::SPLIT_BLOCK, &Args::new());
    world.type_text("second");
    world.run(editing::SPLIT_BLOCK, &Args::new());
    world.type_text("third");
    assert_eq!(world.texts(), ["before", "c1", "second", "third", "c2", "c3", "c4", "c5"]);
    assert_eq!(erase(&mut world, (0, 2), (2, 3)), ("be||ond|third|c2|c3|c4|c5".to_owned(), (0, 2)));
    assert_eq!(erase(&mut world, (1, 0), (3, 2)), ("be|ird|c2|c3|c4|c5".to_owned(), (1, 0)));
    // Two tables with a paragraph between them, picked from inside the first to inside the second:
    // the paragraph goes, both tables stay.
    let mut world = World::new(sheet(260, 2000));
    world.write(&["a", "middle", "z"]);
    world.table(1, 1, 1);
    world.table(0, 1, 1);
    world.name_cells();
    assert_eq!(world.texts(), ["a", "c1", "middle", "c3", "z"]);
    assert_eq!(erase(&mut world, (1, 1), (3, 1)), ("a|c|3|z".to_owned(), (1, 1)));
}

#[test]
fn labels_kept_from_one_version_to_the_next_are_the_labels_found_afresh() {
    let mut world = World::new(sheet(400, 300));
    world.write(&["one", "two", "three", "four", "five", "six"]);
    let same = |world: &mut World, what: &str| {
        world.settle();
        let afresh = world.registry.layouts().labels(world.doc());
        assert_eq!(*world.pages.labels(), afresh, "{what}");
        afresh.len()
    };
    same(&mut world, "at first");
    // Lists, numbered titles, a clause, and a table whose cells hold a list of their own.
    for block in [1, 2] {
        world.list(block, list::DECIMAL);
    }
    world.caret(0, 0);
    world.run(heading::SET_HEADING, &Args::new().with("level", int(1)));
    world.run(heading::SET_NUMBERED, &Args::new().with("value", AttrValue::Bool(true)));
    world.clause(4, 0, "c1");
    let labelled = same(&mut world, "lists, a title and a clause");
    assert!(labelled >= 4);
    world.table(3, 2, 2);
    let cell = world.head().0;
    world.list(cell, list::BULLET);
    world.list(cell + 1, list::DECIMAL);
    assert!(same(&mut world, "a list in a table") > labelled);
    // Changes inside the table, beside it, before it and after it; taken back and done again.
    world.caret(cell + 1, 0);
    world.run(editing::SPLIT_BLOCK, &Args::new());
    same(&mut world, "an item more in a cell");
    world.caret(1, 0);
    world.run(editing::SPLIT_BLOCK, &Args::new());
    same(&mut world, "an item more before the table");
    world.run(table::ADD_ROW, &Args::new());
    world.caret(cell, 0);
    world.run(table::ADD_ROW, &Args::new());
    same(&mut world, "a row more");
    let last = world.texts().len() - 1;
    world.list(last, list::DECIMAL);
    same(&mut world, "a list after the table");
    world.caret(cell, 0);
    world.run(table::DELETE_TABLE, &Args::new());
    same(&mut world, "the table gone");
    for _ in 0..4 {
        world.editor.undo().unwrap();
        same(&mut world, "a step back");
    }
    for _ in 0..4 {
        world.editor.redo().unwrap();
        same(&mut world, "a step forward");
    }
    // The last block, an item of a list, joined to the one before it: one block fewer, the others
    // as they were — the item that went has no label left.
    let last = world.texts().len() - 1;
    world.caret(last, 0);
    world.type_text("end");
    world.caret(last, 0);
    world.run(editing::DELETE_BACKWARD, &Args::new());
    world.run(editing::DELETE_BACKWARD, &Args::new());
    assert_eq!(world.texts().len(), last);
    same(&mut world, "the last item joined to the block before it");
    // A block two plugins label — a note's paragraph made an item of a list — has the label of
    // the one that comes first, kept or found afresh.
    world.caret(0, 1);
    world.run(ed_product_clm::note::INSERT_NOTE, &Args::new().with("text", word("noted")));
    let note = world.texts().len() - 1;
    world.list(note, list::DECIMAL);
    same(&mut world, "a note's paragraph in a list");
    world.caret(1, 0);
    world.type_text("x");
    same(&mut world, "and a letter typed elsewhere");
}

#[test]
fn a_letter_typed_sets_the_heads_of_the_pages_it_changed_and_no_others() {
    let mut world = World::new(sheet(260, 20 + 6 * 16));
    let texts: Vec<String> = (0..60).map(|at| format!("{at} {LATIN}")).collect();
    let refs: Vec<&str> = texts.iter().map(String::as_str).collect();
    world.write(&refs);
    // A block at the head of every page that names the page's number and how many there are.
    world.caret(0, 0);
    world.run(document::ADD_PAGE_HEAD, &Args::new().with("text", word("page {page} of {pages}")));
    let pages = world.settle().len();
    assert!(pages > 30);
    let head = |world: &World, page: usize| -> String {
        let shown = world.pages.show(page).unwrap();
        lettered(&shown)
            .into_iter()
            .map(|run| run.3)
            .find(|text| text.starts_with("page "))
            .unwrap_or_default()
    };
    assert_eq!(head(&world, 4), format!("page 5 of {pages}"));
    // A letter in the middle that moves no line: one page is made again, and only the heads that
    // had to be are set again — not every page's.
    let middle = world.texts().len() / 2;
    world.caret(middle, 3);
    let before = world.pages.stats();
    world.type_text("x");
    assert_eq!(world.settle().len(), pages);
    let after = world.pages.stats();
    let (made, set) = (after.pages - before.pages, after.stood - before.stood);
    assert!(made <= 4, "pages made again: {made}");
    assert!(set <= made * 2, "heads set again: {set} for {made} pages made again");
    assert_eq!(head(&world, pages - 1), format!("page {pages} of {pages}"));
    // A change that makes more pages names the new number on every page, the first too.
    world.caret(middle, 0);
    for _ in 0..12 {
        world.run(editing::SPLIT_BLOCK, &Args::new());
    }
    let more = world.settle().len();
    assert!(more > pages);
    assert_eq!(head(&world, 0), format!("page 1 of {more}"));
    assert_eq!(head(&world, more - 1), format!("page {more} of {more}"));
    // What the head itself says, changed, is on every page at once.
    world.run(document::SET_PAGE_HEAD, &Args::new().with("skip-first", AttrValue::Bool(true)));
    world.settle();
    assert_eq!(head(&world, 0), "");
    assert_eq!(head(&world, 1), format!("page 2 of {more}"));
}

#[test]
fn every_page_has_its_line_at_the_head_and_the_foot_with_its_number() {
    let mut world = World::new(sheet(260, 20 + 4 * 16));
    world.write(&[LATIN, LATIN, LATIN]);
    let pages = world.settle();
    let count = pages.len();
    assert!(count >= 3);
    let plain: Vec<List> = (0..count).map(|page| world.pages.show(page).unwrap()).collect();
    for (shown, page) in plain.iter().zip(&pages) {
        assert_eq!(*shown, paint(page), "nothing but the content");
    }
    let line = |text: &str, align: &str| Args::new().with("text", word(text)).with("align", word(align));
    world.run(document::SET_HEADER, &line("Agreement", "start"));
    world.run(document::SET_FOOTER, &line("page {page} of {pages}", "end"));
    world.settle();
    let geometry = world.pages.geometry();
    let fonts = book();
    for (page, before) in plain.iter().enumerate() {
        let shown = world.pages.show(page).unwrap();
        // After the page's own content come the two lines, each one run of letters.
        let content = before.items.len();
        assert_eq!(shown.items[..content], before.items[..]);
        let runs = glyph_runs(&List { items: shown.items[content..].to_vec(), ..List::default() });
        assert_eq!(runs.iter().map(|run| (run.1, run.3)).collect::<Vec<_>>(), [(pt(10), 9), (pt(10), 11)]);
        // The first at the start margin, the second ending at the end margin; each in the middle of
        // its margin, up and down.
        let Item::Glyphs { x: head_x, y: head_y, .. } = &shown.items[content] else { panic!() };
        let Item::Glyphs { x: foot_x, y: foot_y, .. } = &shown.items[content + 1] else { panic!() };
        let look = ed_api::inline::TextStyle { size: pt(10), ..Default::default() };
        let text = format!("page {} of {count}", page + 1);
        let foot = ed_api::inline::one_line(&text, &look, ed_text::Base::Ltr, Some(&fonts));
        let row = &foot.rows[0];
        assert_eq!(*head_x, pt(10));
        assert_eq!(*foot_x, pt(250).minus(row.line.width), "page {page}");
        let middle = Au((pt(10).0 - row.height.0).div_euclid(2));
        assert_eq!(*head_y, middle.plus(row.baseline));
        assert_eq!(*foot_y, geometry.height.minus(pt(10)).plus(middle).plus(row.baseline));
    }
    // In the middle unless told, and from the right on a sheet that starts at the right.
    world.run(document::SET_HEADER, &Args::new().with("text", word("Agreement")));
    world.run(document::SET_PAGE, &Args::new().with(document::PAGE_DIRECTION, word("rtl")));
    world.pages.update(world.editor.view());
    assert!(world.pages.run(usize::MAX));
    let shown = world.pages.show(0).unwrap();
    let lines: Vec<Au> = shown.items[shown.items.len() - 2..]
        .iter()
        .map(|item| match item {
            Item::Glyphs { x, .. } => *x,
            _ => panic!("two lines"),
        })
        .collect();
    let look = ed_api::inline::TextStyle { size: pt(10), ..Default::default() };
    let head = ed_api::inline::one_line("Agreement", &look, ed_text::Base::Ltr, Some(&fonts));
    let width = head.rows[0].line.width;
    assert_eq!(lines[0], pt(10).plus(Au((pt(240).0 - width.0).div_euclid(2))));
    assert_eq!(lines[1], pt(10), "the end of a line is at the left now");
    // Taken away, the page shows its content alone again; a line that is no text is refused.
    world.run(document::SET_HEADER, &Args::new().with("align", word("end")));
    world.run(document::SET_FOOTER, &Args::new().with("text", AttrValue::Null));
    let kept = world.doc().root().attrs().filter(|(_, value, _)| value.is_some()).count();
    assert_eq!(kept, 1, "the direction of the sheet, and no place for a line that is gone");
    world.pages.update(world.editor.view());
    assert!(world.pages.run(usize::MAX));
    let page = &world.pages.pages()[0];
    assert_eq!(world.pages.show(0).unwrap(), paint(page));
    assert_eq!(world.pages.show(count + 5), None);
    let long = "x".repeat(501);
    for (text, align, name) in [
        ("", "start", "text"),
        ("a\nb", "start", "text"),
        (long.as_str(), "end", "text"),
        ("fine", "middle", "align"),
    ] {
        let bad = world.try_run(document::SET_FOOTER, &line(text, align));
        assert_eq!(bad, Err(CommandError::BadArg(Arc::from(name))), "{text:?} {align}");
    }
    assert!(world.try_run(document::SET_HEADER, &Args::new().with("text", int(3))).is_err());
}

#[test]
fn pages_are_written_as_a_pdf_file_or_the_reason_is_said() {
    let mut world = World::new(sheet(260, 20 + 6 * 16));
    world.write(&[LATIN, ARABIC, MIXED]);
    world.picture(0, 3, 30, 20);
    world.run(document::SET_FOOTER, &Args::new().with("text", word("{page} / {pages}")));
    world.settle();
    let count = world.pages.pages().len();
    let lists: Vec<List> = (0..count).map(|page| world.pages.show(page).unwrap()).collect();
    let (latin, arabic) = files();
    let bytes =
        |name: &str| std::fs::read(format!("{}/../../fixtures/{name}", env!("CARGO_MANIFEST_DIR"))).ok();
    let font = |digest: u128| {
        let name = if digest == latin.digest() {
            "fonts/CrimsonText-Regular.ttf"
        } else {
            "fonts/Amiri-Regular.ttf"
        };
        (digest == latin.digest() || digest == arabic.digest()).then(|| bytes(name)).flatten()
    };
    let picture = |src: &str| src.strip_prefix("/fixtures/").and_then(bytes);
    let sources = ed_pdf::Sources { font: &font, weight: &|_| None, styled: &|_| None, image: &picture };
    let (width, height) = (pt(260), pt(20 + 6 * 16));
    let file = ed_pdf::export(&lists, width, height, &sources).unwrap();
    assert!(file.starts_with(b"%PDF-") && file.len() > 5000, "{} bytes", file.len());
    assert_eq!(
        ed_pdf::export(&lists, width, height, &sources).unwrap(),
        file,
        "the same pages, the same file"
    );
    // More pages, a larger file; no pages, still a file.
    let fewer = ed_pdf::export(&lists[..1], width, height, &sources).unwrap();
    assert!(fewer.len() < file.len());
    assert!(ed_pdf::export(&[], width, height, &sources).unwrap().starts_with(b"%PDF-"));
    // A picture that is not at hand, or is no picture, is left out; a font that is not at hand is said.
    let none = |_: &str| None;
    let without = ed_pdf::export(
        &lists,
        width,
        height,
        &ed_pdf::Sources { font: &font, weight: &|_| None, styled: &|_| None, image: &none },
    )
    .unwrap();
    assert!(without.len() < file.len());
    let junk = |_: &str| Some(vec![1, 2, 3, 4, 5]);
    let same = ed_pdf::export(
        &lists,
        width,
        height,
        &ed_pdf::Sources { font: &font, weight: &|_| None, styled: &|_| None, image: &junk },
    )
    .unwrap();
    assert_eq!(same, without);
    let only_latin = |digest: u128| font(digest).filter(|_| digest == latin.digest());
    let missing = ed_pdf::export(
        &lists,
        width,
        height,
        &ed_pdf::Sources { font: &only_latin, weight: &|_| None, styled: &|_| None, image: &picture },
    );
    assert_eq!(missing, Err(ed_pdf::ExportError::Font(arabic.digest())));
    let broken = |_: u128| Some(vec![0u8; 16]);
    let no_font = ed_pdf::export(
        &lists,
        width,
        height,
        &ed_pdf::Sources { font: &broken, weight: &|_| None, styled: &|_| None, image: &picture },
    );
    assert!(matches!(no_font, Err(ed_pdf::ExportError::Font(_))));
    assert_eq!(ed_pdf::export(&lists, Au::ZERO, height, &sources), Err(ed_pdf::ExportError::Sheet));
    // Each run of letters carries the text it stands for, glyph by glyph.
    let run = &lists[0].texts[0];
    let Item::Glyphs { glyphs, .. } = &lists[0].items[run.item] else { panic!("a run of glyphs") };
    assert_eq!(run.ranges.len(), glyphs.len());
    assert_eq!(&run.text[run.ranges[0].0 as usize..run.ranges[0].1 as usize], "T");
    assert_eq!(lists[0].text_of(run.item), Some(run));
    let picture_item = lists[0].items.iter().position(|item| matches!(item, Item::Image { .. })).unwrap();
    assert_eq!(lists[0].text_of(picture_item), None);
}

/// A field's words are set in the looks its writer says for it by its name, with nothing picked.
#[test]
fn a_field_s_looks_are_set_by_its_name() {
    use ed_product_clm::field_looks::SET_FIELD_LOOKS;
    let mut world = World::new(sheet(260, 2000));
    world.write(&["Name: "]);
    world.field(0, 6, "who", "Who", "text");
    world.caret(0, 0);
    let looks = |world: &World| -> Vec<(String, AttrValue)> {
        let doc = world.doc();
        let (node, from, to) = field::find(doc, "who").unwrap();
        let ids = doc.ids_between(node, from, to).unwrap();
        let props = ids.iter().find_map(|range| doc.char_props(range).into_iter().next()).unwrap().1;
        [marks::BOLD, marks::COLOR, marks::SIZE, marks::FONT]
            .into_iter()
            .filter_map(|name| {
                let value = props.get(ed_api::prop_key(&Name::new(name), true))?;
                Some((name.to_owned(), value.clone()))
            })
            .collect()
    };
    let revision = |world: &World| {
        let told = world
            .registry
            .ask(&Name::new(field::FIELDS), world.doc(), &Args::new().with("revision", AttrValue::Bool(true)))
            .unwrap();
        told[0].said.str("revision").unwrap().to_owned()
    };
    let original = revision(&world);
    let who = || Args::new().with("id", word("who"));
    let red = int(0xE031_31FF);
    world.run(
        SET_FIELD_LOOKS,
        &who().with(marks::BOLD, AttrValue::Bool(true)).with(marks::COLOR, red.clone()),
    );
    world.run(SET_FIELD_LOOKS, &who().with(marks::SIZE, int(i64::from(pt(14).0))));
    let bold = (marks::BOLD.to_owned(), AttrValue::Bool(true));
    let size = (marks::SIZE.to_owned(), int(i64::from(pt(14).0)));
    assert_eq!(looks(&world), [bold, (marks::COLOR.to_owned(), red), size.clone()]);
    let styled = revision(&world);
    assert_ne!(original, styled);
    // A look said as no is taken away; what is not said stays.
    let off = who().with(marks::BOLD, AttrValue::Bool(false)).with(marks::COLOR, AttrValue::Null);
    world.run(SET_FIELD_LOOKS, &off);
    assert_eq!(looks(&world), [size]);
    // One step back gives the look again; a look that is none, and a field nobody knows, change nothing.
    world.editor.undo();
    assert_eq!(revision(&world), styled);
    assert_eq!(looks(&world).len(), 3);
    assert!(world.try_run(SET_FIELD_LOOKS, &who().with(marks::SIZE, word("large"))).is_err());
    let before = world.doc().state_hash();
    let _ = world.try_run(
        SET_FIELD_LOOKS,
        &Args::new().with("id", word("nobody")).with(marks::BOLD, AttrValue::Bool(true)),
    );
    assert_eq!(world.doc().state_hash(), before);
    world.doc().check().unwrap();
}

impl World {
    fn field(&mut self, block: usize, offset: usize, id: &str, name: &str, kind: &str) {
        self.caret(block, offset);
        let length = |points: i32| int(i64::from(pt(points).0));
        let args = Args::new().with("id", word(id)).with("name", word(name)).with("type", word(kind));
        self.run(field::INSERT_FIELD, &args.with("width", length(60)).with("height", length(20)));
    }

    fn fill(&mut self, id: &str, value: &str) {
        self.run(field::SET_FIELD, &Args::new().with("id", word(id)).with("value", word(value)));
    }
}

/// The boxes of fields on a page: each one's colour and box.
fn boxes(list: &List) -> Vec<(Color, ed_display::Rect)> {
    let filled = |item: &Item| match item {
        Item::Fill { rect, color } if [field::EMPTY, field::FILLED, field::WAITED_FOR].contains(color) => {
            Some((*color, *rect))
        }
        _ => None,
    };
    list.items.iter().filter_map(filled).collect()
}

/// A field with a colour of its own (`tint`) is filled with it, waiting or filled; without one
/// it has the usual colours again. The colour is told, carried on a copy, and checked.
#[test]
fn a_field_s_own_colour_fills_its_box_until_it_is_taken_away() {
    let mut world = World::new(sheet(260, 2000));
    world.write(&["abcd"]);
    world.field(0, 2, "f1", "Name", "text");
    let fills = |world: &mut World| -> Vec<Color> {
        let list = paint(&world.settle()[0]);
        let fill = |item: &Item| match item {
            Item::Fill { color, .. } => Some(*color),
            _ => None,
        };
        list.items.iter().filter_map(fill).collect()
    };
    let tint = |world: &World| {
        let told = world.registry.ask(&Name::new(field::FIELDS), world.doc(), &Args::new()).unwrap();
        told.iter()
            .find(|field| field.said.str("id") == Ok("f1"))
            .and_then(|field| field.said.get("tint").cloned())
    };
    assert_eq!((fills(&mut world), tint(&world)), (vec![field::EMPTY], None));
    let own = Color(0xA5D8_FF80);
    let set = |value: AttrValue| Args::new().with("id", word("f1")).with("tint", value);
    world.run(field::SET_FIELD, &set(int(i64::from(own.0))));
    assert_eq!((fills(&mut world), tint(&world)), (vec![own], Some(int(i64::from(own.0)))));
    assert_eq!(field::colours(world.doc()), [field::EMPTY, field::FILLED, field::WAITED_FOR, own]);
    // Filled, and waited for, it keeps its colour.
    world.fill("f1", "Saad");
    assert_eq!(fills(&mut world), [own]);
    world.fill("f1", "");
    world.run(field::SET_FIELD, &Args::new().with("id", word("f1")).with("required", AttrValue::Bool(true)));
    assert_eq!(fills(&mut world), [own]);
    // What is no colour is refused, and changes nothing.
    for bad in [word("blue"), int(-1), int(0x1_0000_0000), AttrValue::Bool(true)] {
        let refused = world.try_run(field::SET_FIELD, &set(bad.clone()));
        assert_eq!(refused, Err(CommandError::BadArg(Arc::from("tint"))), "{bad:?}");
    }
    assert_eq!(tint(&world), Some(int(i64::from(own.0))));
    // Nothing for it takes it away: the usual colours again.
    world.run(field::SET_FIELD, &set(AttrValue::Null));
    assert_eq!((fills(&mut world), tint(&world)), (vec![field::WAITED_FOR], None));
    assert_eq!(field::colours(world.doc()).len(), 3);
    // A field is put in with its colour.
    world.caret(0, 0);
    let args = Args::new().with("id", word("f2")).with("name", word("Other")).with("type", word("text"));
    world.run(field::INSERT_FIELD, &args.with("tint", int(0x00FF_00FF)));
    assert_eq!(fills(&mut world), [Color(0x00FF_00FF), field::WAITED_FOR]);
}

/// The name of a field that waits is written in the field's own ink (`ink`) where it has one, and
/// what it was filled with in the text's colour; the name of an empty signature is plain words,
/// neither bold nor larger than the application wrote it.
#[test]
fn the_name_of_a_waiting_field_is_written_in_its_own_ink() {
    let mut world = World::new(sheet(400, 2000));
    world.write(&["abcd"]);
    world.field(0, 2, "f1", "Name", "text");
    let colours = |world: &mut World| -> Vec<Color> {
        let mut seen: Vec<Color> = glyph_runs(&world.drawn()[0]).iter().map(|run| run.2).collect();
        seen.dedup();
        seen
    };
    assert_eq!(colours(&mut world), [Color::BLACK]);
    let plain = glyph_runs(&world.drawn()[0])[0].0;
    let ink = Color(0x4B55_63FF);
    let set = |name: &str, value: AttrValue| Args::new().with("id", word("f1")).with(name, value);
    world.run(field::SET_FIELD, &set("ink", int(i64::from(ink.0))));
    let told = world.registry.ask(&Name::new(field::FIELDS), world.doc(), &Args::new()).unwrap();
    assert_eq!(told[0].said.get("ink"), Some(&int(i64::from(ink.0))));
    assert!(colours(&mut world).contains(&ink), "{:?}", colours(&mut world));
    // Filled, its words are the text's.
    world.fill("f1", "Saad");
    assert_eq!(colours(&mut world), [Color::BLACK]);
    world.fill("f1", "");
    for bad in [word("grey"), int(-1), AttrValue::Bool(true)] {
        assert_eq!(
            world.try_run(field::SET_FIELD, &set("ink", bad)),
            Err(CommandError::BadArg(Arc::from("ink")))
        );
    }
    world.run(field::SET_FIELD, &set("ink", AttrValue::Null));
    assert_eq!(colours(&mut world), [Color::BLACK]);
    // In bold words, a signature's name is not bold and no larger than the application wrote it.
    world.pick(0, 0, 5);
    world.run(marks::TOGGLE_BOLD, &Args::new());
    world.caret(0, 4);
    let sig = Args::new().with("id", word("s1")).with("type", word("signature")).with("name", word("Sign"));
    world.run(field::INSERT_FIELD, &sig);
    let runs = glyph_runs(&world.drawn()[0]);
    let named: Vec<_> = runs.iter().filter(|run| run.1 == Au(672)).map(|run| run.0).collect();
    assert!(!named.is_empty() && named.iter().all(|font| *font == plain), "{runs:?}");
    assert!(
        runs.iter().any(|run| run.1 == pt(12) && run.0 != plain),
        "the words around it are bold: {runs:?}"
    );
}

/// A field in a table's cell is told where it is drawn: its box is where its colour is painted,
/// in a line from the left and from the right.
#[test]
fn a_field_in_a_cell_is_told_where_it_is_drawn() {
    for (words, rtl, typed) in
        [("before", false, true), ("قبل", false, true), ("قبل", true, false), ("before", true, false)]
    {
        let mut world = World::new(Geometry { rtl, ..sheet(400, 2000) });
        world.write(&[words]);
        world.table(0, 2, 2);
        let cell =
            (0..text_blocks(world.doc()).len()).find(|block| world.texts()[*block].is_empty()).unwrap();
        world.caret(cell, 0);
        if typed {
            world.type_text(words);
        }
        world.caret(cell, 0);
        let args = Args::new().with("id", word("f")).with("name", word("Name")).with("type", word("text"));
        world.run(field::INSERT_FIELD, &args.with("width", int(9600)).with("height", int(960)));
        // On a sheet read from the right the checks of `settle` do not hold: the pages are made by hand.
        world.pages.update(world.editor.view());
        while !world.pages.run(2) {}
        let pages = world.pages.pages().to_vec();
        let drawn = boxes(&paint(&pages[0]));
        let node = world.block(cell);
        let told = world.pages.object(node, 0).map(|(_, rect)| rect);
        assert_eq!(drawn.len(), 1, "{words}");
        assert_eq!(told, Some(drawn[0].1), "{words}");
    }
}

/// What is drawn into a box — a signature, initials, a stamp — is centred on its line, where a small
/// letter's middle is, and the line makes room for it above and below; a box of words stands on the
/// baseline as before.
#[test]
fn a_signature_s_box_is_centred_on_its_line() {
    let mut world = World::new(sheet(400, 2000));
    world.write(&["abcd"]);
    world.caret(0, 2);
    let args = Args::new().with("id", word("s")).with("name", word("Sign")).with("type", word("signature"));
    world.run(field::INSERT_FIELD, &args);
    let geometry = world.pages.geometry();
    let pages = world.settle();
    let found = pieces(&pages[0], &geometry);
    let row = &found[0].text.para.rows[0];
    let baseline = found[0].y.plus(row.top).plus(row.baseline);
    let shown = boxes(&paint(&pages[0]));
    let rect = shown[0].1;
    // Its middle is a quarter of its name's size (ten and a half points) above the baseline, and
    // the line holds all of it.
    assert_eq!(rect.y.plus(Au(rect.height.0 / 2)), baseline.minus(Au(672 / 4)));
    assert!(
        rect.y >= found[0].y.plus(row.top)
            && rect.y.plus(rect.height) <= found[0].y.plus(row.top).plus(row.height)
    );
    assert_eq!(world.pages.object(world.block(0), 2).map(|(_, rect)| rect), Some(rect));
    // A box of words stands as it did: its bottom under the baseline by no more than its text's.
    world.run(field::REMOVE_FIELD, &Args::new().with("id", word("s")));
    world.field(0, 2, "t", "Name", "text");
    let pages = world.settle();
    let found = pieces(&pages[0], &geometry);
    let row = &found[0].text.para.rows[0];
    let rect = boxes(&paint(&pages[0]))[0].1;
    assert!(rect.y.plus(rect.height) < found[0].y.plus(row.top).plus(row.baseline).plus(pt(6)), "{rect:?}");
}

/// So in a table inside a cell, and in a cell whose row goes on over two pages.
#[test]
fn a_field_in_a_nested_or_split_cell_is_told_where_it_is_drawn() {
    for height in [2000, 100] {
        let mut world = with_a_table_in_a_cell(sheet(260, height));
        world.name_cells();
        for block in [3, 4] {
            world.caret(block, 1);
            let id = format!("f{block}");
            let args = Args::new().with("id", word(&id)).with("name", word("N")).with("type", word("text"));
            world.run(field::INSERT_FIELD, &args.with("width", int(2400)).with("height", int(960)));
        }
        let pages = world.settle();
        let drawn: Vec<(usize, ed_display::Rect)> = pages
            .iter()
            .enumerate()
            .flat_map(|(number, page)| boxes(&paint(page)).into_iter().map(move |(_, rect)| (number, rect)))
            .collect();
        for block in [3, 4] {
            let told = world.pages.object(world.block(block), 1);
            assert!(told.is_some_and(|told| drawn.contains(&told)), "{height} {block}: {told:?} {drawn:?}");
        }
    }
}

/// A field is picked whole by its name, in its line or floating: what a command on the picked
/// field is about next.
#[test]
fn a_field_is_picked_whole_by_its_name() {
    let mut world = World::new(sheet(400, 2000));
    world.write(&["abcd"]);
    world.field(0, 2, "in-line", "Name", "text");
    world.field(0, 4, "floats", "Sign", "signature");
    world.run(
        field::SET_FIELD,
        &Args::new().with("id", word("floats")).with("x", int(640)).with("y", int(640)),
    );
    let name = |world: &World, id: &str| {
        let told = world.registry.ask(&Name::new(field::FIELDS), world.doc(), &Args::new()).unwrap();
        told.iter()
            .find(|field| field.said.str("id") == Ok(id))
            .and_then(|field| field.said.get("name").cloned())
    };
    for id in ["in-line", "floats"] {
        world.caret(0, 0);
        world.run(field::PICK_FIELD, &Args::new().with("id", word(id)));
        world.run(field::SET_FIELD, &Args::new().with("name", word("Picked")));
        assert_eq!(name(&world, id), Some(word("Picked")), "{id}");
    }
    let refused = world.try_run(field::PICK_FIELD, &Args::new().with("id", word("none")));
    assert!(matches!(refused, Ok(Ran::NotApplicable)), "{refused:?}");
}

#[test]
fn the_name_in_an_empty_signature_fits_its_box_whatever_the_text_around_it() {
    let mut world = World::new(sheet(400, 2000));
    world.write(&["Title"]);
    world.run(heading::SET_HEADING, &Args::new().with("level", int(1)));
    let titled = glyph_runs(&world.drawn()[0]).iter().map(|run| run.1).max().unwrap();
    assert!(titled > pt(12), "a title is larger than text usually is: {titled:?}");
    // The box of each empty field on the page, and the sizes its page's letters are written in.
    let seen = |world: &mut World| {
        let list = world.drawn().remove(0);
        let filled = |item: &Item| match item {
            Item::Fill { rect, color } if *color == field::WAITED_FOR => Some((rect.width, rect.height)),
            _ => None,
        };
        let boxes: Vec<(Au, Au)> = list.items.iter().filter_map(filled).collect();
        let sizes: Vec<Au> = glyph_runs(&list).iter().map(|run| run.1).collect();
        (boxes, sizes)
    };
    // In a title, the name of a signature to come is no larger than text usually is, and its box
    // is the one a signature has.
    let field = |id: &str, kind: &str, name: &str| {
        Args::new().with("id", word(id)).with("type", word(kind)).with("name", word(name))
    };
    world.run(field::INSERT_FIELD, &field("sig", "signature", "Signature"));
    let (boxes, sizes) = seen(&mut world);
    let usual = field::usual(Some("signature"));
    assert_eq!(boxes, [(Au(i32::try_from(usual.0).unwrap()), Au(i32::try_from(usual.1).unwrap()))]);
    assert_eq!(sizes.iter().filter(|size| **size == titled).count(), 1, "{sizes:?}");
    assert!(sizes.iter().all(|size| *size == titled || *size == Au(672)), "{sizes:?}");
    // A name longer than its box at that size is written smaller, on one line, and the box stays
    // as wide as it says.
    world.run(field::REMOVE_FIELD, &Args::new().with("id", word("sig")));
    world.run(field::INSERT_FIELD, &field("ini", "initials", "Initials of the first party"));
    let (boxes, sizes) = seen(&mut world);
    let usual = field::usual(Some("initials"));
    assert_eq!(boxes, [(Au(i32::try_from(usual.0).unwrap()), Au(i32::try_from(usual.1).unwrap()))]);
    let named: Vec<Au> = sizes.iter().copied().filter(|size| *size != titled).collect();
    assert!(matches!(named[..], [size] if size < pt(12) && size >= pt(6)), "{named:?}");
    // A field of words is a line of the text it stands in: its name is written as that text is.
    world.run(field::REMOVE_FIELD, &Args::new().with("id", word("ini")));
    world.run(field::INSERT_FIELD, &field("txt", "text", "Name").with("required", AttrValue::Bool(true)));
    let (_, sizes) = seen(&mut world);
    assert!(sizes.iter().all(|size| *size == titled), "{sizes:?}");
}

/// The runs of letters of a page: where each starts, its baseline, how many glyphs, and its text.
fn lettered(list: &List) -> Vec<(Au, Au, usize, String)> {
    let mut found = Vec::new();
    for (at, item) in list.items.iter().enumerate() {
        if let Item::Glyphs { x, y, glyphs, .. } = item {
            let first = glyphs.first().map_or(Au::ZERO, |glyph| glyph.x);
            let text = list.text_of(at).map_or_else(String::new, |run| run.text.to_string());
            found.push((x.plus(first), *y, glyphs.len(), text));
        }
    }
    found
}

#[test]
fn a_field_is_a_box_in_its_line_that_shows_its_name_until_it_is_filled() {
    let mut world = World::new(sheet(260, 2000));
    world.write(&["abcd", "Name", "Saad", "A much longer value"]);
    let geometry = world.pages.geometry();
    let before = world.settle();
    let rows: Vec<_> =
        pieces(&before[0], &geometry).iter().map(|piece| piece.text.para.rows[0].clone()).collect();
    let (plain, under) = (&rows[0], rows[0].height.minus(rows[0].baseline));
    world.field(0, 2, "f1", "Name", "text");
    assert_eq!((world.texts()[0].as_str(), world.head()), ("ab\u{FFFC}cd", (0, 3)));
    let pages = world.settle();
    let found = pieces(&pages[0], &geometry);
    let row = &found[0].text.para.rows[0];
    // The line is sixty points wider and as tall above its baseline as the box, which is as tall as
    // a line of its text, twenty to fourteen of its size.
    assert_eq!(row.line.width, plain.line.width.plus(pt(60)));
    assert_eq!(row.baseline, Au(1097));
    let list = paint(&pages[0]);
    let shown = boxes(&list);
    assert_eq!(shown.len(), 1);
    let (color, rect) = shown[0];
    assert_eq!((color, rect.width, rect.height), (field::EMPTY, pt(60), Au(1097)));
    // The box reaches as far under the baseline as letters do.
    let baseline = found[0].y.plus(row.baseline);
    assert_eq!(rect.y.plus(rect.height), baseline.plus(under));
    // Its name stands in the middle of it, after "ab" and before "cd".
    let letters = lettered(&list);
    let inside: Vec<_> = letters.iter().filter(|run| run.3 == "Name" && run.0 >= rect.x).collect();
    let half = |length: Au| Au(length.0.div_euclid(2));
    let (x, y, count, _) = inside[0];
    assert_eq!((inside.len(), *count), (1, 4));
    assert_eq!(*x, rect.x.plus(half(pt(60).minus(rows[1].line.width))));
    assert_eq!(*y, rect.y.plus(half(rect.height.minus(plain.height))).plus(plain.baseline));
    // A caret stands on each side of it.
    let caret = |world: &World, offset: u64, affinity| {
        let at = Hit { node: world.block(0), offset, affinity };
        world.pages.caret(at).unwrap().1.x
    };
    assert_eq!(caret(&world, 2, Affinity::After), rect.x);
    assert_eq!(caret(&world, 3, Affinity::Before), rect.x.plus(pt(60)));
    // Filled by a party, it shows what it was filled with, in another colour.
    world.pick(0, 2, 3);
    world.run(field::SET_FIELD, &Args::new().with("value", word("Saad")).with("party", word("p")));
    let list = paint(&world.settle()[0]);
    assert_eq!(boxes(&list), [(field::FILLED, rect)]);
    let inside: Vec<_> =
        lettered(&list).into_iter().filter(|run| run.3 == "Saad" && run.0 >= rect.x).collect();
    assert_eq!(inside[0].0, rect.x.plus(half(pt(60).minus(rows[2].line.width))));
    // Emptied again by its name, wherever the caret is, it shows its name again.
    world.caret(1, 0);
    world.fill("f1", "");
    assert_eq!(boxes(&paint(&world.settle()[0])), [(field::EMPTY, rect)]);
    // A box grows to hold its text, with four points on each side.
    world.fill("f1", "A much longer value");
    let wide = boxes(&paint(&world.settle()[0]))[0].1;
    assert_eq!(wide.width, rows[3].line.width.plus(pt(8)));
    assert_eq!((wide.x, wide.height), (rect.x, rect.height));
    // Text typed after it is text; erasing backwards takes the field whole.
    world.caret(0, 3);
    world.type_text("x");
    assert_eq!(world.texts()[0], "ab\u{FFFC}xcd");
    assert_eq!(field::fields(world.doc()), [Arc::from("f1")]);
    world.run(editing::DELETE_BACKWARD, &Args::new());
    world.run(editing::DELETE_BACKWARD, &Args::new());
    assert_eq!(world.texts()[0], "abcd");
    assert_eq!(boxes(&paint(&world.settle()[0])).len(), 0);
}

#[test]
fn a_field_too_long_for_its_line_goes_on_over_lines_in_its_box_and_a_signature_is_a_picture() {
    let mut world = World::new(sheet(260, 2000));
    world.write(&["a", "b"]);
    world.field(0, 1, "long", "Name", "text");
    world.field(1, 1, "sign", "Signature", "signature");
    let geometry = world.pages.geometry();
    // A field a party fills is a box, whatever it is filled with.
    world.run(field::SET_FIELD, &Args::new().with("id", word("long")).with("party", word("p")));
    world.fill("long", "one line");
    let one = boxes(&paint(&world.settle()[0]))[0].1;
    world.fill("long", &LATIN.repeat(2));
    let pages = world.settle();
    let list = paint(&pages[0]);
    // Nothing of it is cut: every word is on the page, on as many lines as it needs, in a box no
    // wider than a line and as tall as its lines.
    let shown = boxes(&list);
    let read: String = lettered(&list).into_iter().map(|run| run.3).collect::<Vec<_>>().concat();
    let words = |text: &str| text.split_whitespace().collect::<Vec<_>>().concat();
    assert!(words(&read).contains(&words(&LATIN.repeat(2))), "{read}");
    assert!(!read.contains('\u{2026}'));
    let long = shown[0].1;
    assert!(long.width <= pt(240) && long.width > pt(200), "{long:?}");
    assert!(long.height >= one.height.times(3), "{long:?} {one:?}");
    // Its lines stand inside it, one under another.
    let inside: Vec<_> = lettered(&list)
        .into_iter()
        .filter(|run| run.0 >= long.x && run.1 > long.y && run.1 < long.y.plus(long.height))
        .collect();
    let mut tops: Vec<Au> = inside.iter().map(|run| run.1).collect();
    tops.dedup();
    assert!(tops.len() >= 3 && tops.windows(2).all(|pair| pair[0] < pair[1]), "{tops:?}");
    assert_eq!(pieces(&pages[0], &geometry)[0].text.para.rows.len(), 2, "on a line of its own");
    // Words that would need more than a dozen lines are cut after a dozen, with the sign of a cut:
    // a box is set whole on a page, and one taller than its page would hide its end.
    world.fill("long", &LATIN.repeat(40)[..3500]);
    let pages = world.settle();
    let list = paint(&pages[0]);
    let tall = boxes(&list)[0].1;
    let lines: Vec<_> = lettered(&list)
        .into_iter()
        .filter(|run| run.1 > tall.y && run.1 < tall.y.plus(tall.height))
        .collect();
    let mut tops: Vec<Au> = lines.iter().map(|run| run.1).collect();
    tops.dedup();
    assert_eq!(tops.len(), 12, "{tops:?}");
    assert!(lines.last().unwrap().3.ends_with('\u{2026}'), "{:?}", lines.last().unwrap().3);
    assert!(tall.height < pt(400));
    world.fill("long", &LATIN.repeat(2));
    // A box asked wider than its line is as wide as the line.
    let wide = Args::new().with("id", word("long")).with("value", word("x"));
    world.run(field::SET_FIELD, &wide.with("width", int(i64::from(pt(480).0))));
    assert_eq!(boxes(&paint(&world.settle()[0]))[0].1.width, pt(240));
    world.fill("long", &LATIN.repeat(2));
    // A signature waits as a box with its name; signed, it is the picture it was signed with.
    assert_eq!((shown.len(), shown[1].0), (2, field::WAITED_FOR), "a signature is waited for");
    assert_eq!(pictures(&list).len(), 0);
    world.fill("sign", "/signatures/1.png");
    let list = paint(&world.settle()[0]);
    let signed = pictures(&list);
    assert_eq!(signed.len(), 1);
    assert_eq!(
        (signed[0].0.as_str(), signed[0].1.width, signed[0].1.height),
        ("/signatures/1.png", pt(60), pt(20))
    );
    assert_eq!(boxes(&list).len(), 1);
    // What is no address of a picture is shown as text, and so is an address in a field of text.
    world.fill("sign", "signed by hand");
    world.fill("long", "/signatures/1.png");
    let list = paint(&world.settle()[0]);
    assert_eq!(pictures(&list).len(), 0);
    assert_eq!(boxes(&list).iter().map(|shown| shown.0).collect::<Vec<_>>(), [field::FILLED, field::FILLED]);
}

#[test]
fn commands_about_fields_refuse_what_makes_no_sense() {
    let mut world = World::new(sheet(260, 2000));
    world.write(&["one two", "three"]);
    world.field(1, 5, "b", "Second", "date");
    world.pick(0, 0, 3);
    world.run(marks::TOGGLE_BOLD, &Args::new());
    world.field(0, 3, "a", "First", "text");
    // A field takes the look of the text it is put beside.
    let bold = ed_api::prop_key(&Name::new(marks::BOLD), true);
    let ids = world.doc().ids_between(world.block(0), 3, 4).unwrap();
    assert_eq!(
        world.doc().char_props(ids.iter().next().unwrap())[0].1.get(bold),
        Some(&AttrValue::Bool(true))
    );
    assert_eq!(field::fields(world.doc()), [Arc::from("a"), Arc::from("b")]);
    assert_eq!(field::find(world.doc(), "b"), Some((world.block(1), 5, 6)));
    assert_eq!(field::find(world.doc(), "a"), Some((world.block(0), 3, 4)));
    assert_eq!(field::find(world.doc(), "c"), None);
    let bad = |name: &str| Err(CommandError::BadArg(Arc::from(name)));
    let new = || Args::new().with("id", word("c")).with("type", word("text"));
    world.caret(0, 0);
    // A name taken, no name, no kind or a kind nobody knows.
    assert_eq!(world.try_run(field::INSERT_FIELD, &new().with("id", word("a"))), bad("id"));
    assert_eq!(world.try_run(field::INSERT_FIELD, &new().with("id", word(""))), bad("id"));
    assert_eq!(world.try_run(field::INSERT_FIELD, &new().with("id", word("a\nb"))), bad("id"));
    assert_eq!(world.try_run(field::INSERT_FIELD, &new().with("id", word(&"i".repeat(129)))), bad("id"));
    assert_eq!(world.try_run(field::INSERT_FIELD, &Args::new().with("type", word("text"))), bad("id"));
    assert_eq!(world.try_run(field::INSERT_FIELD, &Args::new().with("id", word("c"))), bad("type"));
    assert_eq!(world.try_run(field::INSERT_FIELD, &new().with("type", word("number"))), bad("type"));
    assert_eq!(world.try_run(field::INSERT_FIELD, &new().with("type", int(1))), bad("type"));
    // Words that are no words, sides that are no sides.
    for (arg, value) in [
        ("name", word("a\u{0}b")),
        ("name", word(&"n".repeat(257))),
        ("name", int(1)),
        ("value", word(&"v".repeat(4097))),
        ("party", word(&"p".repeat(129))),
        ("data", word(&"d".repeat(16385))),
        ("data", int(1)),
        ("width", int(63)),
        ("width", int(4000 * 64 + 1)),
        ("height", int(0)),
        ("height", word("tall")),
    ] {
        assert_eq!(world.try_run(field::INSERT_FIELD, &new().with(arg, value.clone())), bad(arg), "{arg}");
        let set = Args::new().with("id", word("a")).with(arg, value);
        assert_eq!(world.try_run(field::SET_FIELD, &set), bad(arg), "{arg}");
    }
    assert_eq!(field::fields(world.doc()).len(), 2);
    // The longest words and the largest sides are taken.
    let most = new()
        .with("name", word(&"n".repeat(256)))
        .with("value", word(&"v".repeat(4096)))
        .with("party", word(&"p".repeat(128)))
        .with("data", word(&"d".repeat(16384)))
        .with("width", int(4000 * 64))
        .with("height", int(64));
    world.run(field::INSERT_FIELD, &most);
    assert!(matches!(
        world.try_run(field::REMOVE_FIELD, &Args::new().with("id", word("c"))),
        Ok(Ran::Sent(_))
    ));
    assert_eq!(world.texts(), ["one\u{FFFC} two", "three\u{FFFC}"]);
    // Nothing to change, nobody to change.
    let nobody = Args::new().with("id", word("c")).with("value", word("x"));
    assert_eq!(world.try_run(field::SET_FIELD, &nobody), Ok(Ran::NotApplicable));
    assert_eq!(world.try_run(field::SET_FIELD, &Args::new().with("id", word("a"))), Ok(Ran::NotApplicable));
    assert_eq!(
        world.try_run(field::REMOVE_FIELD, &Args::new().with("id", word("c"))),
        Ok(Ran::NotApplicable)
    );
    assert_eq!(world.try_run(field::REMOVE_FIELD, &Args::new()), bad("id"));
    assert_eq!(
        world.try_run(field::SET_FIELD, &Args::new().with("id", int(1)).with("value", word("x"))),
        bad("id")
    );
    let value = Args::new().with("value", word("x"));
    world.caret(0, 3);
    assert_eq!(world.try_run(field::SET_FIELD, &value), Ok(Ran::NotApplicable), "nothing is picked");
    world.pick(0, 2, 4);
    assert_eq!(world.try_run(field::SET_FIELD, &value), Ok(Ran::NotApplicable), "a letter is picked too");
    world.pick(0, 2, 3);
    assert_eq!(world.try_run(field::SET_FIELD, &value), Ok(Ran::NotApplicable), "a letter is no field");
    world.field(0, 4, "d", "Next", "text");
    world.pick(0, 3, 5);
    assert_eq!(world.try_run(field::SET_FIELD, &value), Ok(Ran::NotApplicable), "two fields are picked");
    world.run(field::REMOVE_FIELD, &Args::new().with("id", word("d")));
    world.pick(0, 3, 4);
    assert!(matches!(world.try_run(field::SET_FIELD, &value), Ok(Ran::Sent(_))));
    // Every part of a field can be changed, and what is taken away is gone.
    let all = Args::new()
        .with("id", word("b"))
        .with("name", word("Day"))
        .with("type", word("single"))
        .with("party", word("p-1"))
        .with("data", word(r#"{"required":true}"#))
        .with("value", AttrValue::Null)
        .with("width", int(i64::from(pt(90).0)))
        .with("height", int(i64::from(pt(30).0)));
    world.run(field::SET_FIELD, &all);
    let said = |world: &World, name: &str| {
        let ids = world.doc().ids_between(world.block(1), 5, 6).unwrap();
        let props = world.doc().char_props(ids.iter().next().unwrap());
        props[0].1.get(ed_api::prop_key(&Name::new(name), false)).cloned()
    };
    assert_eq!(said(&world, field::NAME), Some(word("Day")));
    assert_eq!(said(&world, field::KIND), Some(word("single")));
    assert_eq!(said(&world, field::PARTY), Some(word("p-1")));
    assert_eq!(said(&world, field::VALUE), None);
    assert_eq!(said(&world, field::DATA), Some(word(r#"{"required":true}"#)));
    world.run(field::SET_FIELD, &Args::new().with("id", word("b")).with("party", word("")));
    assert_eq!(said(&world, field::PARTY), None);
    let shown = boxes(&paint(&world.settle()[0]));
    // Thirty points is still one line of words: the box is as tall as its text's line.
    assert_eq!((shown[1].1.width, shown[1].1.height), (pt(90), Au(1097)));
    assert_eq!(shown[0].0, field::FILLED);
}

#[test]
fn a_field_with_nothing_sensible_stored_still_has_a_box() {
    let mut world = World::new(sheet(260, 2000));
    world.write(&["ab"]);
    let key = |name: &str| ed_api::prop_key(&Name::new(name), false);
    let changes = vec![
        (key(field::FIELD), Some(word("odd"))),
        (key(field::NAME), Some(int(7))),
        (key(field::WIDTH), Some(word("wide"))),
        (key(field::HEIGHT), Some(int(i64::MIN))),
        (key(field::KIND), Some(word("signature"))),
        (key(field::VALUE), Some(word("javascript:alert(1)"))),
    ];
    let node = world.block(0);
    let elems = world.doc().ids_between(node, 0, 1).unwrap();
    let doc = world.doc().apply(&Op::SetPropsOn { elems, changes }).unwrap().0;
    // A word stored empty is as if not stored: no field without a name of its own, no value.
    let elems = doc.ids_between(node, 1, 2).unwrap();
    let nameless = vec![(key(field::FIELD), Some(word(""))), (key(field::NAME), Some(word("n")))];
    let unnamed = doc.apply(&Op::SetPropsOn { elems: elems.clone(), changes: nameless }).unwrap().0;
    assert_eq!(field::fields(&unnamed), [Arc::from("odd")]);
    let changes = vec![(key(field::FIELD), Some(word("bare"))), (key(field::VALUE), Some(word("")))];
    let doc = doc.apply(&Op::SetPropsOn { elems, changes }).unwrap().0;
    let mut pages = Paginator::new(Arc::clone(world.registry.layouts()), Policy::default(), sheet(260, 2000));
    pages.set_resources(Resources::new().with(book()));
    pages.update(&doc);
    assert!(pages.run(usize::MAX));
    let list = paint(&pages.pages()[0]);
    // No picture is fetched from what is no address; the box has the width nobody said and is no
    // shorter than its text.
    assert_eq!(pictures(&list).len(), 0);
    let shown = boxes(&list);
    assert_eq!(shown.len(), 2);
    // Each is as wide as its kind usually is: a signature, and a field of no kind.
    assert_eq!((shown[0].0, shown[0].1.width.0), (field::FILLED, 12_000));
    assert!(shown[0].1.height > pt(10) && shown[0].1.height < pt(20));
    assert_eq!((shown[1].0, shown[1].1.width), (field::EMPTY, pt(150)));
    assert_eq!(field::find(&doc, "odd"), Some((node, 0, 1)));
}

impl World {
    fn kinds(&self) -> Vec<&'static str> {
        let title = kind_id(&Name::new(clause::TITLE));
        let kind =
            |block: &NodeId| if self.doc().node(*block).unwrap().kind() == title { "title" } else { "-" };
        text_blocks(self.doc()).iter().map(kind).collect()
    }

    fn clause_of(&self) -> Vec<String> {
        let name = |block: usize| match self.attr(block, clause::CLAUSE) {
            Some(AttrValue::Str(name)) => name.to_string(),
            _ => String::new(),
        };
        (0..text_blocks(self.doc()).len()).map(name).collect()
    }

    fn clause(&mut self, block: usize, offset: usize, id: &str) {
        self.caret(block, offset);
        self.run(clause::INSERT_CLAUSE, &Args::new().with("id", word(id)));
    }
}

#[test]
fn clause_title_spacing_defaults_to_one_point_and_respects_overrides() {
    let mut world = World::new(sheet(260, 2000));
    world.write(&[""]);
    world.clause(0, 0, "c1");
    world.type_text("Hello");
    world.caret(1, 0);
    world.type_text("World");
    world.caret(0, 0);
    let geometry = world.pages.geometry();
    let check = |world: &mut World, gap| {
        let pages = world.settle();
        let found = pieces(&pages[0], &geometry);
        assert_eq!(found[1].y, found[0].y.plus(found[0].text.para.rows[0].height).plus(pt(gap)));
    };
    check(&mut world, 1);
    for (value, gap) in [(int(0), 0), (int(768), 12), (AttrValue::Null, 1)] {
        world.run(paragraph::SET_SPACING, &Args::new().with(paragraph::SPACE_AFTER, value));
        check(&mut world, gap);
        assert_eq!(world.attr(1, paragraph::SPACE_BEFORE), None);
    }
}

#[test]
fn a_clause_is_a_numbered_title_and_the_blocks_that_say_they_belong_to_it() {
    let mut world = World::new(sheet(260, 2000));
    world.write(&["intro", ""]);
    // In an empty paragraph the paragraph becomes the title; a first block of the clause follows it.
    world.clause(1, 0, "c1");
    assert_eq!(
        (world.texts(), world.head()),
        (vec!["intro".to_owned(), String::new(), String::new()], (1, 0))
    );
    assert_eq!(
        (world.kinds(), world.clause_of()),
        (vec!["-", "title", "-"], vec![String::new(), "c1".into(), "c1".into()])
    );
    world.type_text("Payment");
    // A new block asked for inside the title does not cut the title: it starts a block after it.
    world.caret(1, 3);
    world.run(editing::SPLIT_BLOCK, &Args::new());
    assert_eq!(world.texts(), ["intro", "Payment", "", ""]);
    assert_eq!((world.kinds(), world.head()), (vec!["-", "title", "-", "-"], (2, 0)));
    assert_eq!(world.clause_of(), ["", "c1", "c1", "c1"]);
    world.type_text("Body");
    world.run(editing::SPLIT_BLOCK, &Args::new());
    world.type_text("More");
    assert_eq!(world.clause_of(), ["", "c1", "c1", "c1", "c1"], "a block split off stays in the clause");
    // Beside a block with text the title goes after that block.
    world.clause(0, 2, "c2");
    assert_eq!(world.texts(), ["intro", "", "", "Payment", "Body", "More", ""]);
    assert_eq!(world.kinds(), ["-", "title", "-", "title", "-", "-", "-"]);
    assert_eq!(world.clause_of(), ["", "c2", "c2", "c1", "c1", "c1", "c1"]);
    assert_eq!(world.head(), (1, 0));
    world.type_text("Term");
    // Titles are counted in the order they stand in; the number is nowhere stored.
    assert_eq!(world.labels(), ["", "1.", "", "2.", "", "", ""]);
    assert_eq!(clause::clauses(world.doc()), [Arc::from("c2"), Arc::from("c1")]);
    let ids = |nodes: Vec<Arc<ed_model::Node>>| nodes.iter().map(|node| node.id()).collect::<Vec<_>>();
    assert_eq!(ids(clause::members(world.doc(), "c1")), text_blocks(world.doc())[3..]);
    assert_eq!(world.attr(1, "order"), None);
    // The title is bold and larger, and its text starts after the room of its number.
    let geometry = world.pages.geometry();
    let pages = world.settle();
    let found = pieces(&pages[0], &geometry);
    let x = |piece: &Piece<'_>| piece.x.plus(piece.text.para.rows[0].x);
    assert_eq!(x(&found[1]), x(&found[0]).plus(clause::NUMBER_ROOM));
    assert_eq!(x(&found[2]), x(&found[0]));
    assert!(found[1].text.para.rows[0].height > found[0].text.para.rows[0].height);
    // A clause that is not numbered is not counted, and its title starts where text does.
    world.run(clause::SET_CLAUSE, &Args::new().with("numbered", AttrValue::Bool(false)));
    assert_eq!(world.labels(), ["", "", "", "1.", "", "", ""]);
    let pages = world.settle();
    let found = pieces(&pages[0], &geometry);
    assert_eq!(x(&found[1]), x(&found[0]));
    world.run(clause::SET_CLAUSE, &Args::new().with("numbered", AttrValue::Bool(true)));
    assert_eq!((world.labels()[1].as_str(), world.attr(1, clause::NUMBERED)), ("1.", None));
    // A clause that may be left is counted until it is left; then its title is struck out in grey.
    let named = || Args::new().with("id", word("c2"));
    world.caret(0, 0);
    world.run(clause::SET_CLAUSE, &named().with("optional", AttrValue::Bool(true)));
    assert_eq!(world.labels()[1], "1.");
    world.run(clause::SET_CLAUSE, &named().with("accepted", AttrValue::Bool(true)));
    assert_eq!(world.labels()[1], "1.");
    world.run(clause::SET_CLAUSE, &named().with("accepted", AttrValue::Bool(false)));
    assert_eq!(world.labels(), ["", "", "", "1.", "", "", ""]);
    let list = paint(&world.settle()[0]);
    let grey: Vec<_> = list
        .items
        .iter()
        .filter(|item| matches!(item, Item::Fill { color, .. } if *color == clause::LEFT))
        .collect();
    assert_eq!(grey.len(), 1, "struck out");
    assert!(glyph_runs(&list).iter().any(|run| run.2 == clause::LEFT));
    // So are the blocks of the clause, as long as it is left: text written in them, a block split
    // off one of them, and a new wording.
    world.caret(2, 0);
    world.type_text("Body");
    world.run(editing::SPLIT_BLOCK, &Args::new());
    world.type_text("More");
    let struck = |world: &mut World| -> (usize, usize) {
        let list = paint(&world.settle()[0]);
        let lines = list
            .items
            .iter()
            .filter(|item| matches!(item, Item::Fill { color, .. } if *color == clause::LEFT));
        (lines.count(), glyph_runs(&list).iter().filter(|run| run.2 == clause::LEFT).count())
    };
    assert_eq!(struck(&mut world), (3, 3), "the title and the two blocks");
    assert_eq!(
        [2, 3, 4].map(|block| world.attr(block, clause::LEFT_OUT)),
        [Some(AttrValue::Bool(true)), Some(AttrValue::Bool(true)), None]
    );
    world.run(clause::SET_CLAUSE_WORDING, &named().with("text", word("One\nTwo\nThree")));
    assert_eq!(struck(&mut world), (4, 4));
    // Taken after all, nothing of it is struck out; left again and made plain blocks, neither.
    world.run(clause::SET_CLAUSE, &named().with("accepted", AttrValue::Bool(true)));
    assert_eq!(struck(&mut world), (0, 0));
    assert_eq!(world.attr(2, clause::LEFT_OUT), None);
    world.run(clause::SET_CLAUSE, &named().with("accepted", AttrValue::Bool(false)));
    assert_eq!(struck(&mut world), (4, 4));
    world.run(clause::UNWRAP_CLAUSE, &named());
    assert_eq!((struck(&mut world), world.attr(2, clause::LEFT_OUT)), ((0, 0), None));
    world.editor.undo().unwrap();
    world.run(clause::SET_CLAUSE_WORDING, &named().with("text", word("")));
    world.caret(0, 0);
    // Left but not one that may be left: counted all the same.
    world.run(clause::SET_CLAUSE, &named().with("optional", AttrValue::Null));
    assert_eq!(world.labels()[1], "1.");
    assert_eq!(world.attr(1, clause::OPTIONAL), None);
    // What the application keeps about a clause stays on its title.
    let kept = named().with("group", word("g-1")).with("variant", word("v-2")).with("data", word("{}"));
    world.run(clause::SET_CLAUSE, &kept);
    assert_eq!(
        (world.attr(1, clause::GROUP), world.attr(1, clause::VARIANT), world.attr(1, clause::DATA)),
        (Some(word("g-1")), Some(word("v-2")), Some(word("{}")))
    );
    world.caret(1, 4);
    world.run(editing::SPLIT_BLOCK, &Args::new());
    assert_eq!((world.attr(2, clause::GROUP), world.attr(2, clause::ACCEPTED)), (None, None));
    assert_eq!(world.attr(2, clause::CLAUSE), Some(word("c2")));
    world.run(clause::SET_CLAUSE, &named().with("group", word("")).with("variant", AttrValue::Null));
    assert_eq!((world.attr(1, clause::GROUP), world.attr(1, clause::VARIANT)), (None, None));
    // Unwrapped, the caret's clause is plain blocks again with nothing of the clause left on them.
    world.caret(2, 0);
    world.run(clause::UNWRAP_CLAUSE, &Args::new());
    assert_eq!(world.kinds(), ["-", "-", "-", "-", "title", "-", "-", "-"]);
    assert_eq!(world.clause_of(), ["", "", "", "", "c1", "c1", "c1", "c1"]);
    assert_eq!((world.attr(1, clause::DATA), world.attr(1, clause::ACCEPTED)), (None, None));
    assert_eq!(world.texts()[1], "Term");
    // Removed, a clause is gone with everything in it.
    world.run(clause::REMOVE_CLAUSE, &Args::new().with("id", word("c1")));
    assert_eq!(world.texts(), ["intro", "Term", "", ""]);
    assert_eq!(clause::clauses(world.doc()), Vec::<Arc<str>>::new());
    world.settle();
}

#[test]
fn a_clause_is_shown_without_its_title_and_says_what_explains_it() {
    let mut world = World::new(sheet(260, 2000));
    world.write(&["intro", ""]);
    world.clause(1, 0, "c1");
    world.type_text("Payment");
    world.caret(2, 0);
    world.type_text("Body");
    world.clause(2, 4, "c2");
    world.type_text("Term");
    assert_eq!(world.texts(), ["intro", "Payment", "Body", "Term", ""]);
    assert_eq!(world.labels(), ["", "1.", "", "2.", ""]);
    let told = |world: &World, id: &str, key: &str| {
        let asked = Args::new().with("id", word(id));
        let found = world.registry.ask(&Name::new(clause::CLAUSES), world.doc(), &asked).unwrap();
        assert_eq!(found.len(), 1);
        found[0].said.get(key).cloned()
    };
    assert_eq!(told(&world, "c1", "hidden"), None);
    // Hidden, the title is seen no longer; the caret that stood in it goes to the clause's body.
    world.caret(1, 3);
    world.run(clause::SET_CLAUSE, &Args::new().with("hidden", AttrValue::Bool(true)));
    assert_eq!(
        (world.texts(), world.head()),
        (vec!["intro".into(), "Body".into(), "Term".into(), String::new()], (1, 0))
    );
    // The clause is there as before, with its title's words, and is counted: the next is the second.
    assert_eq!(clause::clauses(world.doc()), [Arc::from("c1"), Arc::from("c2")]);
    assert_eq!(clause::members(world.doc(), "c1").len(), 2);
    assert_eq!(world.labels(), ["", "", "2.", ""]);
    assert_eq!(told(&world, "c1", "hidden"), Some(AttrValue::Bool(true)));
    assert_eq!(told(&world, "c1", "title"), Some(word("Payment")));
    assert_eq!(told(&world, "c2", "hidden"), None);
    world.settle();
    let shown = lettered(&world.pages.show(0).unwrap());
    assert!(
        shown.iter().any(|run| run.3.contains("Body")),
        "{:?}",
        shown.iter().map(|run| &run.3).collect::<Vec<_>>()
    );
    assert!(!shown.iter().any(|run| run.3.contains("Payment")), "the title is on no page");
    // Nor is it in the document read as prose — a Word file — or among the titles of an outline.
    let prose = format!("{:?}", world.registry.prose(world.doc(), world.pages.geometry()).body);
    assert!(prose.contains("Body") && prose.contains("Term") && !prose.contains("Payment"), "{prose}");
    let titles = world.registry.landmarks(world.doc(), &world.pages).titles;
    assert_eq!(titles.iter().map(|title| &*title.1).collect::<Vec<_>>(), ["Term"]);
    world.doc().check().unwrap();
    // Asked for again, nothing changes; a caret elsewhere stays where it is.
    let hide = |id: &str, on: bool| Args::new().with("id", word(id)).with("hidden", AttrValue::Bool(on));
    assert_eq!(world.try_run(clause::SET_CLAUSE, &hide("c1", true)), Ok(Ran::NotApplicable));
    assert_eq!(world.try_run(clause::SET_CLAUSE, &hide("c2", false)), Ok(Ran::NotApplicable));
    world.caret(0, 2);
    world.run(clause::SET_CLAUSE, &hide("c2", true));
    assert_eq!((world.texts(), world.head()), (vec!["intro".into(), "Body".into(), String::new()], (0, 2)));
    // Shown again, the title is where it was.
    world.run(clause::SET_CLAUSE, &hide("c1", false));
    world.run(clause::SET_CLAUSE, &hide("c2", false));
    assert_eq!(world.texts(), ["intro", "Payment", "Body", "Term", ""]);
    assert_eq!(told(&world, "c1", "hidden"), None);
    // What is said must be yes or no.
    let bad = Err(CommandError::BadArg(Arc::from("hidden")));
    assert_eq!(
        world.try_run(clause::SET_CLAUSE, &Args::new().with("id", word("c1")).with("hidden", word("yes"))),
        bad
    );
    // Made plain blocks again while its title is hidden, a clause's title is a paragraph that is seen.
    world.run(clause::SET_CLAUSE, &hide("c1", true));
    world.run(clause::UNWRAP_CLAUSE, &Args::new().with("id", word("c1")));
    assert_eq!(world.texts(), ["intro", "Payment", "Body", "Term", ""]);
    assert_eq!(world.kinds(), ["-", "-", "-", "title", "-"]);
    // Taken out while its title is hidden, a clause goes with its title.
    world.run(clause::SET_CLAUSE, &hide("c2", true));
    world.run(clause::REMOVE_CLAUSE, &Args::new().with("id", word("c2")));
    assert_eq!(clause::clauses(world.doc()), Vec::<Arc<str>>::new());
    assert_eq!(world.texts(), ["intro", "Payment", "Body"]);
    // What explains a clause is kept on it and told; an empty word takes it away.
    world.clause(2, 4, "c3");
    let explain = |text: &str| Args::new().with("id", word("c3")).with("explanation", word(text));
    world.run(clause::SET_CLAUSE, &explain("Why this is here."));
    assert_eq!(told(&world, "c3", "explanation"), Some(word("Why this is here.")));
    let long = "e".repeat(20_001);
    assert_eq!(
        world.try_run(clause::SET_CLAUSE, &explain(&long)),
        Err(CommandError::BadArg(Arc::from("explanation")))
    );
    world.run(clause::SET_CLAUSE, &explain(""));
    assert_eq!(told(&world, "c3", "explanation"), None);
    // A clause that is only its title keeps it shown: there would be nothing of it to see.
    let last = world.texts().len() - 1;
    world.caret(last, 0);
    world.run(paragraph::SET_REF, &Args::new().with("value", word("body")));
    world.run(paragraph::REMOVE_BLOCK, &Args::new().with("ref", word("body")));
    assert_eq!(clause::members(world.doc(), "c3").len(), 1);
    assert_eq!(world.try_run(clause::SET_CLAUSE, &hide("c3", true)), Ok(Ran::NotApplicable));
    world.doc().check().unwrap();
    world.settle();
}

#[test]
fn commands_about_clauses_refuse_what_makes_no_sense() {
    let mut world = World::new(sheet(260, 2000));
    world.write(&["one", "two"]);
    world.clause(1, 3, "a");
    let bad = |name: &str| Err(CommandError::BadArg(Arc::from(name)));
    let new = || Args::new().with("id", word("b"));
    world.caret(0, 0);
    assert_eq!(world.try_run(clause::INSERT_CLAUSE, &Args::new().with("id", word("a"))), bad("id"));
    assert_eq!(world.try_run(clause::INSERT_CLAUSE, &Args::new().with("id", word(""))), bad("id"));
    assert_eq!(world.try_run(clause::INSERT_CLAUSE, &Args::new().with("id", word("a\tb"))), bad("id"));
    assert_eq!(
        world.try_run(clause::INSERT_CLAUSE, &Args::new().with("id", word(&"i".repeat(129)))),
        bad("id")
    );
    assert_eq!(world.try_run(clause::INSERT_CLAUSE, &Args::new()), bad("id"));
    for (arg, value) in [
        ("numbered", int(1)),
        ("optional", word("yes")),
        ("accepted", int(0)),
        ("group", word(&"g".repeat(129))),
        ("group", int(1)),
        ("variant", word("a\nb")),
        ("data", word(&"d".repeat((1 << 20) + 1))),
    ] {
        assert_eq!(world.try_run(clause::INSERT_CLAUSE, &new().with(arg, value.clone())), bad(arg), "{arg}");
        let set = Args::new().with("id", word("a")).with(arg, value);
        assert_eq!(world.try_run(clause::SET_CLAUSE, &set), bad(arg), "{arg}");
    }
    assert_eq!(clause::clauses(world.doc()), [Arc::from("a")]);
    // What a new clause is given is on its title from the start.
    let most = new()
        .with("numbered", AttrValue::Bool(false))
        .with("optional", AttrValue::Bool(true))
        .with("group", word(&"g".repeat(128)))
        .with("data", word(&"d".repeat(1 << 20)));
    world.run(clause::INSERT_CLAUSE, &most);
    assert_eq!(world.kinds(), ["-", "title", "-", "-", "title", "-"]);
    assert_eq!(
        (world.attr(1, clause::NUMBERED), world.attr(1, clause::OPTIONAL)),
        (Some(AttrValue::Bool(false)), Some(AttrValue::Bool(true)))
    );
    assert_eq!(world.labels(), ["", "", "", "", "1.", ""]);
    // Nobody to change, nothing to change.
    let nobody = Args::new().with("id", word("z"));
    for command in [clause::UNWRAP_CLAUSE, clause::REMOVE_CLAUSE] {
        assert_eq!(world.try_run(command, &nobody), Ok(Ran::NotApplicable), "{command}");
        assert_eq!(world.try_run(command, &Args::new().with("id", int(1))), bad("id"), "{command}");
    }
    let change = nobody.clone().with("optional", AttrValue::Bool(true));
    assert_eq!(world.try_run(clause::SET_CLAUSE, &change), Ok(Ran::NotApplicable));
    assert_eq!(world.try_run(clause::SET_CLAUSE, &Args::new().with("id", word("a"))), Ok(Ran::NotApplicable));
    // The caret's block is in no clause.
    world.caret(0, 1);
    let on = Args::new().with("optional", AttrValue::Bool(true));
    for command in [clause::SET_CLAUSE, clause::UNWRAP_CLAUSE, clause::REMOVE_CLAUSE] {
        assert_eq!(world.try_run(command, &on), Ok(Ran::NotApplicable), "{command}");
    }
    // In a clause the caret's clause is meant, from any of its blocks.
    world.caret(5, 0);
    world.run(clause::SET_CLAUSE, &on);
    assert_eq!(world.attr(4, clause::OPTIONAL), Some(AttrValue::Bool(true)));
    // A name stored empty is no name: such a block is in no clause.
    let key = attr_key(&Name::new(clause::CLAUSE));
    let unnamed = Op::SetAttr { op: id(9, 1), node: world.block(0), key, value: Some(word("")) };
    assert!(clause::members(&world.doc().apply(&unnamed).unwrap().0, "").is_empty());
    // A clause whose title is gone has nothing to set, and can still be unwrapped.
    world.caret(4, 0);
    world.type_text("t");
    world.caret(4, 0);
    world.run(editing::DELETE_BACKWARD, &Args::new());
    assert_eq!(
        (world.kinds(), world.clause_of()),
        (
            vec!["-", "title", "-", "-", "-"],
            vec![String::new(), "b".into(), "b".into(), String::new(), "a".into()]
        )
    );
    let lost = Args::new().with("id", word("a"));
    assert_eq!(
        world.try_run(clause::SET_CLAUSE, &lost.clone().with("optional", AttrValue::Bool(true))),
        Ok(Ran::NotApplicable)
    );
    world.run(clause::UNWRAP_CLAUSE, &lost);
    assert_eq!(world.clause_of(), ["", "b", "b", "", ""]);
    world.settle();
}

/// The lines drawn across a page in the colour of a rule.
fn ruled(list: &List) -> Vec<ed_display::Rect> {
    let rule = |item: &Item| match item {
        Item::Fill { rect, color } if *color == rule::COLOR => Some(*rect),
        _ => None,
    };
    list.items.iter().filter_map(rule).collect()
}

#[test]
fn a_rule_is_an_empty_paragraph_with_a_line_across_it() {
    let mut world = World::new(sheet(260, 2000));
    world.write(&["above", "below"]);
    let geometry = world.pages.geometry();
    // After a block with text: the rule, then a new paragraph with the caret in it.
    world.caret(0, 2);
    world.run(rule::INSERT_RULE, &Args::new());
    assert_eq!(
        (world.texts(), world.head()),
        (vec!["above".to_owned(), String::new(), String::new(), "below".into()], (2, 0))
    );
    let is_rule = |world: &World, block: usize| world.attr(block, rule::RULE) == Some(AttrValue::Bool(true));
    assert!(is_rule(&world, 1) && !is_rule(&world, 0) && !is_rule(&world, 2));
    let pages = world.settle();
    let found = pieces(&pages[0], &geometry);
    let lines = ruled(&paint(&pages[0]));
    assert_eq!(lines.len(), 1);
    // The line goes across the whole text area, through the middle of the rule's one line.
    let row = &found[1].text.para.rows[0];
    assert_eq!((lines[0].x, lines[0].width), (found[0].x, pt(240)));
    assert_eq!(lines[0].height, ed_api::inline::RULE);
    assert_eq!(lines[0].y, found[1].y.plus(Au((row.height.0 - lines[0].height.0).div_euclid(2))));
    // In an empty paragraph the paragraph becomes the rule.
    world.run(rule::INSERT_RULE, &Args::new());
    assert_eq!(world.texts(), ["above", "", "", "", "below"]);
    assert!(is_rule(&world, 2) && !is_rule(&world, 3));
    assert_eq!(world.head(), (3, 0));
    assert_eq!(ruled(&paint(&world.settle()[0])).len(), 2);
    // A new block asked for on a rule is a paragraph, not a second rule.
    world.caret(1, 0);
    world.run(editing::SPLIT_BLOCK, &Args::new());
    assert_eq!(world.texts(), ["above", "", "", "", "", "below"]);
    assert!(is_rule(&world, 1) && !is_rule(&world, 2) && is_rule(&world, 3));
    // Written into, a rule is a paragraph again; a rule is erased as an empty paragraph is.
    world.caret(1, 0);
    world.type_text("x");
    assert!(!is_rule(&world, 1));
    world.caret(4, 0);
    world.run(editing::DELETE_BACKWARD, &Args::new());
    assert_eq!(world.texts(), ["above", "x", "", "", "below"]);
    assert!(is_rule(&world, 3), "the empty paragraph after the rule went first");
    world.run(editing::DELETE_BACKWARD, &Args::new());
    assert_eq!(world.texts(), ["above", "x", "", "below"]);
    assert!(!is_rule(&world, 2), "then the rule");
    assert_eq!(ruled(&paint(&world.settle()[0])).len(), 0);
    // An empty title is not made a rule of: the rule goes after it.
    world.caret(2, 0);
    world.run(heading::SET_HEADING, &Args::new().with("level", int(1)));
    world.run(rule::INSERT_RULE, &Args::new());
    assert_eq!(world.texts(), ["above", "x", "", "", "", "below"]);
    assert!(is_rule(&world, 3) && world.attr(2, rule::RULE).is_none());
    assert_eq!(world.head(), (4, 0));
    world.settle();
    // A paragraph that says it is no rule is none.
    let key = attr_key(&Name::new(rule::RULE));
    let unruled =
        Op::SetAttr { op: id(9, 1), node: world.block(4), key, value: Some(AttrValue::Bool(false)) };
    let doc = world.doc().apply(&unruled).unwrap().0;
    assert!(!rule::is_rule(&doc.node(world.block(4)).unwrap()));
    assert!(rule::is_rule(&doc.node(world.block(3)).unwrap()));
}

/// The lines a table is drawn with: those across, then those down.
fn ruled_both(list: &List) -> (Vec<ed_display::Rect>, Vec<ed_display::Rect>) {
    let lines = rules(list);
    let across = lines.iter().filter(|rule| rule.height == table::RULE).copied().collect();
    let down = lines.iter().filter(|rule| rule.width == table::RULE).copied().collect();
    (across, down)
}

#[test]
fn cells_of_a_row_are_made_one_cell_and_cells_again() {
    let mut world = World::new(sheet(260, 2000));
    world.write(&["before"]);
    world.table(0, 2, 4);
    world.name_cells();
    let all = ["before", "c1", "c2", "c3", "c4", "c5", "c6", "c7", "c8", "c9"];
    assert_eq!(world.texts(), all);
    let geometry = world.pages.geometry();
    let before = world.settle();
    let plain = pieces(&before[0], &geometry);
    let (column, line) = (pt(60), plain[0].fragment.size.block);
    // The second and third cell of the first row: one cell over two columns, holding what both held.
    world.across((3, 1), (2, 1));
    world.run(table::MERGE_CELLS, &Args::new());
    assert_eq!((world.texts(), world.head()), (all.map(String::from).to_vec(), (2, 0)));
    let pages = world.settle();
    let found = pieces(&pages[0], &geometry);
    assert_eq!(found[2].fragment.size.inline, column.times(2).minus(table::PAD.times(2)));
    assert_eq!((found[3].x, found[3].y), (found[2].x, found[2].y.plus(line)), "under what the cell held");
    assert_eq!(found[4].x, plain[4].x, "the last cell stays where it was");
    assert_eq!(found[5].y, found[2].y.plus(line.times(2)).plus(table::PAD_V.times(2)), "a taller row");
    // No line goes down through the cell: the line between the two columns starts at the second row.
    let (across, down) = ruled_both(&paint(&pages[0]));
    assert_eq!((across.len(), down.len()), (3, 5));
    let top = across[0].y;
    let starts: Vec<_> = down.iter().map(|rule| (rule.x, rule.y)).collect();
    let x = |c: u32| pt(10).plus(column.times(c));
    assert!(starts.contains(&(x(2), across[1].y)) && !starts.contains(&(x(2), top)));
    for c in [0, 1, 3, 4] {
        assert!(starts.contains(&(x(c), top)), "column {c}");
    }
    let short = down.iter().find(|rule| rule.x == x(2)).unwrap();
    assert_eq!(short.height, across[2].y.minus(across[1].y).plus(table::RULE));
    // The tab key passes over the cell that is not shown, both ways.
    world.caret(3, 1);
    world.run(editing::TAB, &Args::new());
    assert_eq!(world.kept(), (4, 0));
    world.run(editing::BACK_TAB, &Args::new());
    assert_eq!(world.kept(), (2, 0));
    // And so do the arrow keys: after the last letter of the cell comes the next cell that is shown.
    let mut view = View::new(world.editor, world.pages);
    view.layout(usize::MAX);
    let at = |view: &View| {
        let head = view.head().unwrap();
        (text_blocks(view.editor().view()).iter().position(|block| *block == head.node).unwrap(), head.offset)
    };
    view.run(&Name::new(CARET), &Args::new().with("block", int(3)).with("offset", int(2))).unwrap();
    assert!(key(&mut view, Go::Right));
    assert_eq!(at(&view), (4, 0));
    assert!(key(&mut view, Go::Left));
    assert_eq!(at(&view), (3, 2));
}

#[test]
fn merging_reaches_whole_cells_and_refuses_what_is_no_row_of_cells() {
    let mut world = World::new(sheet(260, 2000));
    world.write(&["before"]);
    world.table(0, 2, 4);
    world.name_cells();
    // Nothing picked, one cell, a cell and the text outside.
    world.caret(2, 1);
    assert_eq!(world.try_run(table::MERGE_CELLS, &Args::new()), Ok(Ran::NotApplicable));
    world.pick(2, 0, 2);
    assert_eq!(world.try_run(table::MERGE_CELLS, &Args::new()), Ok(Ran::NotApplicable));
    world.across((0, 0), (1, 1));
    assert_eq!(world.try_run(table::MERGE_CELLS, &Args::new()), Ok(Ran::NotApplicable));
    world.caret(0, 0);
    assert_eq!(world.try_run(table::SPLIT_CELL, &Args::new()), Ok(Ran::NotApplicable));
    world.caret(2, 0);
    assert_eq!(world.try_run(table::SPLIT_CELL, &Args::new()), Ok(Ran::NotApplicable), "one column already");
    // A cell with two blocks and a look pours both, with the look.
    world.caret(3, 2);
    world.run(editing::SPLIT_BLOCK, &Args::new());
    world.type_text("more");
    world.pick(4, 0, 4);
    world.run(marks::TOGGLE_BOLD, &Args::new());
    world.run(paragraph::SET_ALIGN, &Args::new().with("value", word("center")));
    world.across((2, 0), (3, 1));
    world.run(table::MERGE_CELLS, &Args::new());
    assert_eq!(world.texts()[1..6], ["c1", "c2", "c3", "more", "c4"]);
    assert_eq!(world.attr(4, paragraph::ALIGN), Some(word("center")));
    let bold = ed_api::prop_key(&Name::new(marks::BOLD), true);
    let ids = world.doc().ids_between(world.block(4), 0, 4).unwrap();
    assert_eq!(
        world.doc().char_props(ids.iter().next().unwrap())[0].1.get(bold),
        Some(&AttrValue::Bool(true))
    );
    // Picked from inside the merged cell to the last, the whole row is one cell.
    world.across((3, 1), (5, 1));
    world.run(table::MERGE_CELLS, &Args::new());
    world.across((1, 0), (2, 0));
    world.run(table::MERGE_CELLS, &Args::new());
    assert_eq!(world.texts(), ["before", "c1", "c2", "c3", "more", "c4", "c5", "c6", "c7", "c8", "c9"]);
    let geometry = world.pages.geometry();
    let pages = world.settle();
    let found = pieces(&pages[0], &geometry);
    assert!(found[1..6].iter().all(|piece| piece.x == found[1].x));
    assert_eq!(found[1].fragment.size.inline, pt(240).minus(table::PAD.times(2)));
    let (_, down) = ruled_both(&paint(&pages[0]));
    assert_eq!(down.len(), 5, "two lines at the sides, three more in the second row");
    // Made cells again: the first keeps everything, the others come back empty.
    world.caret(3, 0);
    world.run(table::SPLIT_CELL, &Args::new());
    let texts = world.texts();
    assert_eq!(texts[1..9], ["c1", "c2", "c3", "more", "c4", "", "", ""]);
    assert_eq!(texts.len(), 14);
    let pages = world.settle();
    let (_, down) = ruled_both(&paint(&pages[0]));
    assert_eq!(down.len(), 5, "five lines down the whole table");
    assert!(down.iter().all(|rule| rule.y == down[0].y));
}

#[test]
fn a_column_is_as_wide_as_it_says_and_the_others_share_what_is_left() {
    let mut world = World::new(sheet(260, 2000));
    world.write(&["before"]);
    world.table(0, 2, 3);
    world.name_cells();
    let geometry = world.pages.geometry();
    let width = |points: i32| Args::new().with("width", int(i64::from(pt(points).0)));
    // Where each cell of the first row starts, and how wide the table is drawn.
    let starts = |world: &mut World| {
        let pages = world.settle();
        let found = pieces(&pages[0], &geometry);
        let (across, _) = ruled_both(&paint(&pages[0]));
        let x = |at: usize| found[at].x.minus(pt(10)).minus(table::PAD);
        ([x(1), x(2), x(3)], across[0].width.minus(table::RULE))
    };
    assert_eq!(starts(&mut world), ([pt(0), pt(80), pt(160)], pt(240)));
    world.caret(4, 0);
    world.run(table::SET_COLUMN_WIDTH, &width(40));
    assert_eq!(starts(&mut world), ([pt(0), pt(40), pt(140)], pt(240)), "said from any row");
    world.caret(3, 0);
    world.run(table::SET_COLUMN_WIDTH, &width(60));
    assert_eq!(starts(&mut world), ([pt(0), pt(40), pt(180)], pt(240)));
    // Every column says a width that leaves room: the table is narrower than the text.
    world.caret(2, 0);
    world.run(table::SET_COLUMN_WIDTH, &width(50));
    assert_eq!(starts(&mut world), ([pt(0), pt(40), pt(90)], pt(150)));
    // More than there is room for: all are made narrower together, and fill the room.
    world.run(table::SET_COLUMN_WIDTH, &width(400));
    let share = |points: i32| {
        Au(i32::try_from(i64::from(pt(points).0) * i64::from(pt(240).0) / i64::from(pt(500).0)).unwrap())
    };
    assert_eq!(
        starts(&mut world),
        ([pt(0), share(40), share(40).plus(share(400))], share(40).plus(share(400)).plus(share(60)))
    );
    // Columns that say nothing keep at least ten points each when the others say too much.
    world.caret(1, 0);
    world.run(table::SET_COLUMN_WIDTH, &Args::new());
    world.caret(3, 0);
    world.run(table::SET_COLUMN_WIDTH, &Args::new().with("width", AttrValue::Null));
    assert_eq!(starts(&mut world), ([pt(0), pt(10), pt(230)], pt(240)));
    // The width stays with the column when its first row goes.
    world.caret(2, 0);
    world.run(table::SET_COLUMN_WIDTH, &width(100));
    world.run(table::DELETE_ROW, &Args::new());
    assert_eq!(starts(&mut world), ([pt(0), pt(70), pt(170)], pt(240)));
    // What is no width, and where there is no column.
    let bad = Err(CommandError::BadArg(Arc::from("width")));
    assert_eq!(world.try_run(table::SET_COLUMN_WIDTH, &width(9)), bad);
    assert_eq!(world.try_run(table::SET_COLUMN_WIDTH, &width(2001)), bad);
    assert_eq!(world.try_run(table::SET_COLUMN_WIDTH, &Args::new().with("width", word("wide"))), bad);
    assert_eq!(world.try_run(table::SET_COLUMN_WIDTH, &width(100)), Ok(Ran::NotApplicable), "said already");
    world.run(table::SET_COLUMN_WIDTH, &width(10));
    world.run(table::SET_COLUMN_WIDTH, &width(2000));
    world.caret(0, 0);
    assert_eq!(world.try_run(table::SET_COLUMN_WIDTH, &width(100)), Ok(Ran::NotApplicable));
}

#[test]
fn a_cell_over_several_columns_keeps_its_place_when_columns_come_and_go() {
    let mut world = World::new(sheet(260, 2000));
    world.write(&["before"]);
    world.table(0, 2, 4);
    world.name_cells();
    world.across((2, 0), (3, 0));
    world.run(table::MERGE_CELLS, &Args::new());
    let geometry = world.pages.geometry();
    // How many columns the merged cell lies over, by its width over a column's, and how many there are.
    let over = |world: &mut World| {
        let pages = world.settle();
        let found = pieces(&pages[0], &geometry);
        let merged = world.texts().iter().position(|text| text == "c2").unwrap();
        let (_, down) = ruled_both(&paint(&pages[0]));
        let mut stands: Vec<Au> = down.iter().map(|rule| rule.x).collect();
        stands.sort();
        stands.dedup();
        let columns = stands.len() - 1;
        let column = pt(240).0 / i32::try_from(columns).unwrap();
        ((found[merged].fragment.size.inline.0 + table::PAD.0 * 2 + column / 2) / column, columns)
    };
    assert_eq!(over(&mut world), (2, 4));
    // A column added inside the cell is under it; one added beside it is not.
    world.caret(2, 0);
    world.run(table::ADD_COLUMN, &Args::new());
    assert_eq!(over(&mut world), (3, 5));
    assert_eq!(world.texts()[1..5], ["c1", "c2", "c3", "c4"], "no new cell is shown in the first row");
    world.caret(4, 0);
    world.run(table::ADD_COLUMN, &Args::new());
    world.caret(1, 0);
    world.run(table::ADD_COLUMN, &Args::new().with("before", AttrValue::Bool(true)));
    assert_eq!(over(&mut world), (3, 7));
    assert_eq!(world.texts()[1..7], ["", "c1", "c2", "c3", "c4", ""], "a new cell at each side");
    // The cell's last column is under it too: a column added after that one is beside the cell.
    let place = |world: &World, text: &str| world.texts().iter().position(|found| found == text).unwrap();
    world.caret(place(&world, "c7"), 0);
    world.run(table::ADD_COLUMN, &Args::new());
    assert_eq!(over(&mut world), (3, 8));
    assert_eq!(world.texts()[4..7], ["c3", "", "c4"]);
    // A column taken away from under the cell: one fewer; down to one column the cell says nothing.
    world.caret(place(&world, "c7"), 0);
    world.run(table::DELETE_COLUMN, &Args::new());
    assert_eq!(over(&mut world), (2, 7));
    world.caret(place(&world, "c6") + 1, 0);
    world.run(table::DELETE_COLUMN, &Args::new());
    assert_eq!(over(&mut world), (1, 6));
    world.caret(place(&world, "c2"), 0);
    assert_eq!(world.try_run(table::SPLIT_CELL, &Args::new()), Ok(Ran::NotApplicable));
    // The column the cell starts in taken away: the cell goes, what it lay over is shown again.
    world.across((place(&world, "c2"), 0), (place(&world, "c4"), 0));
    world.run(table::MERGE_CELLS, &Args::new());
    assert_eq!(over(&mut world).0, 3);
    world.caret(place(&world, "c6"), 0);
    world.run(table::DELETE_COLUMN, &Args::new());
    let texts = world.texts();
    assert!(!texts.contains(&"c2".to_owned()) && !texts.contains(&"c4".to_owned()));
    // What it held went with its first column; it still lies over the columns that are left.
    let pages = world.settle();
    let (_, down) = ruled_both(&paint(&pages[0]));
    assert_eq!(down.len(), 6, "five columns");
    assert_eq!(
        down.iter().filter(|rule| rule.y != down[0].y).count(),
        1,
        "one line starts at the second row"
    );
}

#[test]
fn cells_are_merged_down_and_across_and_rows_under_one_cell_stay_on_one_page() {
    let mut world = World::new(sheet(260, 2000));
    world.write(&["before"]);
    world.table(0, 3, 3);
    world.name_cells();
    let geometry = world.pages.geometry();
    let before = world.settle();
    let plain = pieces(&before[0], &geometry);
    let line = plain[0].fragment.size.block;
    let row = line.plus(table::PAD_V.times(2));
    // The middle cells of the first two rows: one cell over two rows.
    world.across((2, 0), (5, 1));
    world.run(table::MERGE_CELLS, &Args::new());
    assert_eq!(world.texts()[1..10], ["c1", "c2", "c5", "c3", "c4", "c6", "c7", "c8", "c9"]);
    assert_eq!(world.head(), (2, 0));
    let pages = world.settle();
    let found = pieces(&pages[0], &geometry);
    assert_eq!((found[3].x, found[3].y), (found[2].x, found[2].y.plus(line)));
    assert_eq!((found[5].y, found[7].y), (plain[4].y, plain[7].y), "the rows are as tall as they were");
    // The line between the two rows stops at the cell; every line down is whole.
    let (across, down) = ruled_both(&paint(&pages[0]));
    assert_eq!((across.len(), down.len()), (5, 4));
    let second: Vec<_> = across.iter().filter(|rule| rule.y == across[0].y.plus(row)).collect();
    assert_eq!(second.len(), 2);
    assert_eq!((second[0].x, second[0].width), (pt(10), pt(80).plus(table::RULE)));
    assert_eq!((second[1].x, second[1].width), (pt(170), pt(80).plus(table::RULE)));
    // The tab key goes through the cells that are shown: after the fourth cell comes the sixth.
    world.caret(1, 0);
    let mut seen = Vec::new();
    for _ in 0..5 {
        world.run(editing::TAB, &Args::new());
        seen.push(world.texts()[world.kept().0].clone());
    }
    assert_eq!(seen, ["c2", "c3", "c4", "c6", "c7"]);
    // A cell taller than its rows makes the last of them taller, not the first.
    world.caret(3, 2);
    world.type_text(&format!(" {LATIN} {LATIN}"));
    let pages = world.settle();
    let found = pieces(&pages[0], &geometry);
    assert_eq!(found[5].y, plain[4].y, "the second row starts where it did");
    let bottom = found[3].y.plus(found[3].fragment.size.block).plus(table::PAD_V);
    assert_eq!(found[7].y, bottom.plus(table::PAD_V), "the third row starts under the merged cell");
    // Picked from the fourth cell to the sixth: the merged cell is in the way, so all six become one.
    world.across((5, 0), (6, 1));
    world.run(table::MERGE_CELLS, &Args::new());
    let texts = world.texts();
    assert_eq!(texts[1], "c1");
    assert_eq!(
        (texts[2].as_str(), &texts[4..10]),
        ("c2", &["c3", "c4", "c6", "c7", "c8", "c9"].map(String::from)[..])
    );
    let pages = world.settle();
    let found = pieces(&pages[0], &geometry);
    assert!(found[1..7].iter().all(|piece| piece.x == found[1].x), "one cell holds them all");
    let (across, down) = ruled_both(&paint(&pages[0]));
    assert_eq!((across.len(), down.len()), (3, 4), "no line across or down goes through it");
    // Made cells again: six cells, the first holding everything.
    world.caret(3, 0);
    world.run(table::SPLIT_CELL, &Args::new());
    let texts = world.texts();
    assert_eq!(texts[7..12], ["", "", "", "", ""]);
    assert_eq!(texts.len(), 16);
    let (across, down) = ruled_both(&paint(&world.settle()[0]));
    assert_eq!((across.len(), down.len()), (4, 4));
}

#[test]
fn rows_a_cell_lies_over_start_a_page_together() {
    // A sheet on which the third row of four ends the first page.
    let page_of = |world: &mut World, text: &str| {
        let block = world.block(world.texts().iter().position(|found| found == text).unwrap());
        let geometry = world.pages.geometry();
        let pages = world.settle();
        pages.iter().position(|page| pieces(page, &geometry).iter().any(|piece| piece.node == block)).unwrap()
    };
    let made = |height: i32| {
        let mut world = World::new(sheet(260, height));
        world.write(&["before"]);
        world.table(0, 4, 2);
        world.name_cells();
        world
    };
    let height = (60..200).find(|height| {
        let mut world = made(*height);
        (page_of(&mut world, "c5"), page_of(&mut world, "c7")) == (0, 1)
    });
    let mut world = made(height.unwrap());
    // The first cells of the third and fourth row made one: the third row goes to the next page too.
    world.across((5, 0), (7, 0));
    world.run(table::MERGE_CELLS, &Args::new());
    assert_eq!((page_of(&mut world, "c5"), page_of(&mut world, "c6"), page_of(&mut world, "c8")), (1, 1, 1));
    assert_eq!(page_of(&mut world, "c4"), 0, "the rows before stay");
    // Split again, the third row is back on the first page.
    world.caret(5, 0);
    world.run(table::SPLIT_CELL, &Args::new());
    assert_eq!((page_of(&mut world, "c5"), page_of(&mut world, "c8")), (0, 1));
    // Rows under one cell that fit where they are stay there, though the table goes on to the next page.
    let mut world = made(height.unwrap());
    world.across((1, 0), (3, 0));
    world.run(table::MERGE_CELLS, &Args::new());
    assert_eq!((page_of(&mut world, "c1"), page_of(&mut world, "c4"), page_of(&mut world, "c7")), (0, 0, 1));
    // The same on a page the table itself starts: the last row of the second page, made one cell with
    // the first row of the third, goes to the third page with it.
    let mut world = World::new(sheet(260, height.unwrap()));
    world.write(&["before"]);
    world.table(0, 12, 2);
    world.name_cells();
    let first_of = |row: usize| format!("c{}", row * 2 + 1);
    let last = (1..11).find(|row| {
        (page_of(&mut world, &first_of(*row)), page_of(&mut world, &first_of(row + 1))) == (1, 2)
    });
    let last = last.unwrap();
    assert_eq!(page_of(&mut world, &first_of(last - 1)), 1, "not the first row of its page");
    let (upper, lower) = (first_of(last), first_of(last + 1));
    let at = |world: &World, text: &str| world.texts().iter().position(|found| found == text).unwrap();
    let ends = ((at(&world, &upper), 0), (at(&world, &lower), 0));
    world.across(ends.0, ends.1);
    world.run(table::MERGE_CELLS, &Args::new());
    let beside = format!("c{}", last * 2 + 2);
    assert_eq!((page_of(&mut world, &upper), page_of(&mut world, &beside)), (2, 2));
    assert_eq!(page_of(&mut world, &first_of(last - 1)), 1);
    // All four rows under one cell fit on a page of their own: the table starts the next page.
    let mut world = made(height.unwrap());
    world.across((1, 0), (7, 0));
    world.run(table::MERGE_CELLS, &Args::new());
    assert_eq!(
        (page_of(&mut world, "before"), page_of(&mut world, "c1"), page_of(&mut world, "c8")),
        (0, 1, 1)
    );
    // Rows that no page holds together are set as they come, and the cell over them goes on from
    // page to page with what it holds.
    let mut world = World::new(sheet(260, height.unwrap()));
    world.write(&["before"]);
    world.table(0, 9, 2);
    world.name_cells();
    world.across((1, 0), (17, 0));
    world.run(table::MERGE_CELLS, &Args::new());
    let (first, second) = (page_of(&mut world, "c1"), page_of(&mut world, "c2"));
    assert_eq!((first, second), (0, 0));
    let (inside, last) = (page_of(&mut world, "c17"), page_of(&mut world, "c18"));
    assert!(inside > 0 && last >= inside, "{inside} {last}");
    // Rows in which no cell starts, under a cell taller than a page: one column, the last two rows
    // one cell, and more text in it than a page holds. The random test found this one.
    let mut world = World::new(sheet(120, 80));
    world.write(&["before"]);
    world.table(0, 3, 1);
    world.across((2, 0), (3, 0));
    world.run(table::MERGE_CELLS, &Args::new());
    world.caret(2, 0);
    world.type_text(&LATIN.repeat(2));
    let pages = world.settle();
    assert!(pages.len() > 3);
    assert_eq!(world.texts().len(), 4);
    // On no page does a line of the table reach below the page's end.
    let geometry = world.pages.geometry();
    let bottom = geometry.top.plus(geometry.body().block);
    for (number, page) in pages.iter().enumerate() {
        let lowest = rules(&paint(page)).iter().map(|rule| rule.y.plus(rule.height)).max();
        assert!(lowest.is_none_or(|lowest| lowest <= bottom.plus(table::RULE)), "page {number}: {lowest:?}");
    }
}

#[test]
fn a_table_is_drawn_with_all_its_lines_or_those_between_its_columns_or_none() {
    let mut world = World::new(sheet(260, 2000));
    world.write(&["before"]);
    world.table(0, 2, 3);
    world.name_cells();
    let geometry = world.pages.geometry();
    let count = |world: &mut World| {
        let (across, down) = ruled_both(&paint(&world.settle()[0]));
        (across.len(), down.len())
    };
    let cells = |world: &mut World| {
        let pages = world.settle();
        pieces(&pages[0], &geometry).iter().map(|piece| (piece.x, piece.y)).collect::<Vec<_>>()
    };
    let (ruled, places) = (count(&mut world), cells(&mut world));
    assert_eq!(ruled, (3, 4));
    let lines = |value: &str| Args::new().with("value", word(value));
    world.caret(3, 0);
    world.run(table::SET_TABLE_LINES, &lines(table::LINES_BETWEEN));
    assert_eq!(count(&mut world), (0, 2), "the two lines between three columns");
    let (_, down) = ruled_both(&paint(&world.settle()[0]));
    assert_eq!([down[0].x, down[1].x], [pt(90), pt(170)]);
    world.run(table::SET_TABLE_LINES, &lines(table::NO_LINES));
    assert_eq!(count(&mut world), (0, 0));
    assert_eq!(cells(&mut world), places, "the cells stand where they stood");
    assert_eq!(
        world.try_run(table::SET_TABLE_LINES, &lines(table::NO_LINES)),
        Ok(Ran::NotApplicable),
        "said already"
    );
    world.run(table::SET_TABLE_LINES, &Args::new());
    assert_eq!(count(&mut world), ruled);
    assert_eq!(world.try_run(table::SET_TABLE_LINES, &Args::new()), Ok(Ran::NotApplicable));
    // What is no way of drawing lines, and where there is no table.
    let bad = Err(CommandError::BadArg(Arc::from("value")));
    assert_eq!(world.try_run(table::SET_TABLE_LINES, &lines("dotted")), bad);
    assert_eq!(world.try_run(table::SET_TABLE_LINES, &Args::new().with("value", int(1))), bad);
    world.caret(0, 0);
    assert_eq!(world.try_run(table::SET_TABLE_LINES, &lines(table::NO_LINES)), Ok(Ran::NotApplicable));
    // Whatever else is stored, a table has all its lines.
    let key = attr_key(&Name::new(table::LINES));
    let table = world.doc().parent_of(world.doc().parent_of(world.block(1)).unwrap()).unwrap();
    let odd = Op::SetAttr { op: id(9, 1), node: table, key, value: Some(word("dotted")) };
    let doc = world.doc().apply(&odd).unwrap().0;
    let mut pages = Paginator::new(Arc::clone(world.registry.layouts()), Policy::default(), sheet(260, 2000));
    pages.set_resources(Resources::new().with(book()));
    pages.update(&doc);
    assert!(pages.run(usize::MAX));
    let (across, down) = ruled_both(&paint(&pages.pages()[0]));
    assert_eq!((across.len(), down.len()), ruled);
}

#[test]
fn lines_down_stand_where_cells_start_and_cells_are_as_wide_as_their_columns() {
    let mut world = World::new(sheet(260, 2000));
    world.write(&["before"]);
    world.table(0, 3, 3);
    world.name_cells();
    let geometry = world.pages.geometry();
    // A narrow first column; the first two cells of the middle row one cell, the last two of the last.
    world.caret(1, 0);
    world.run(table::SET_COLUMN_WIDTH, &Args::new().with("width", int(i64::from(pt(40).0))));
    world.across((4, 0), (5, 0));
    world.run(table::MERGE_CELLS, &Args::new());
    world.across((8, 0), (9, 0));
    world.run(table::MERGE_CELLS, &Args::new());
    let pages = world.settle();
    let found = pieces(&pages[0], &geometry);
    let place = |world: &World, text: &str| world.texts().iter().position(|found| found == text).unwrap();
    assert_eq!(found[place(&world, "c4")].fragment.size.inline, pt(140).minus(table::PAD.times(2)));
    assert_eq!(found[place(&world, "c8")].fragment.size.inline, pt(200).minus(table::PAD.times(2)));
    assert_eq!(found[place(&world, "c8")].x, pt(50).plus(table::PAD));
    // The line after the first column stands in the first row, stops for the middle one, and stands
    // again in the last: two lines there, not one from top to bottom.
    let (across, down) = ruled_both(&paint(&pages[0]));
    let tops: Vec<Au> = across.iter().map(|rule| rule.y).collect();
    let at = |x: i32| -> Vec<(Au, Au)> {
        down.iter()
            .filter(|rule| rule.x == pt(x))
            .map(|rule| (rule.y, rule.height.minus(table::RULE)))
            .collect()
    };
    assert_eq!(at(50), [(tops[0], tops[1].minus(tops[0])), (tops[2], tops[3].minus(tops[2]))]);
    assert_eq!(
        at(150),
        [(tops[0], tops[2].minus(tops[0]))],
        "it ends where the last row's cell lies over it"
    );
    assert_eq!(at(10), [(tops[0], tops[3].minus(tops[0]))]);
    // A cell over two columns is measured as wide as both: its row is as tall as its text there.
    let merged = place(&world, "c4");
    world.caret(merged, 0);
    world.type_text(LATIN);
    let pages = world.settle();
    let found = pieces(&pages[0], &geometry);
    // The cell holds two blocks: its own, and under it the one poured in.
    let (wide, last) = (&found[merged], &found[merged + 1]);
    assert!(wide.fragment.size.block > last.fragment.size.block.times(2), "several lines");
    assert_eq!(last.y, wide.y.plus(wide.fragment.size.block));
    let under = last.y.plus(last.fragment.size.block).plus(table::PAD_V.times(2));
    assert_eq!(found[place(&world, "c7")].y, under);
    // Text in a cell that is not shown takes no room: the rows are as tall as they were.
    let rows = |pages: &[Page]| ruled_both(&paint(&pages[0])).0.iter().map(|rule| rule.y).collect::<Vec<_>>();
    let before = rows(&pages);
    let hidden = ed_model::cell_child_id(
        world.doc().parent_of(world.doc().parent_of(world.block(1)).unwrap()).unwrap(),
        lines_of(world.doc(), world.block(1)).0[1],
        lines_of(world.doc(), world.block(1)).1[1],
    );
    let text = Op::InsertText {
        id0: id(9, 1),
        at: ed_model::Anchor::Start(hidden),
        text: Arc::from(LATIN.repeat(3)),
        props: ed_model::TextProps::Inherit,
    };
    let doc = world.doc().apply(&text).unwrap().0;
    let mut other = Paginator::new(Arc::clone(world.registry.layouts()), Policy::default(), sheet(260, 2000));
    other.set_resources(Resources::new().with(book()));
    other.update(&doc);
    assert!(other.run(usize::MAX));
    assert_eq!(rows(other.pages()), before);
}

/// The ids of the rows and of the columns of the table a block of text is in.
fn lines_of(doc: &Document, block: NodeId) -> (Vec<ed_model::LineId>, Vec<ed_model::LineId>) {
    let table = doc.node(doc.parent_of(doc.parent_of(block).unwrap()).unwrap()).unwrap();
    let ed_model::Body::Grid(grid) = table.body() else { panic!("a table") };
    (grid.rows().map(ed_model::Line::id).collect(), grid.cols().map(ed_model::Line::id).collect())
}

#[test]
fn widths_stored_by_hand_still_give_a_table_that_fits() {
    let mut world = World::new(sheet(260, 2000));
    world.write(&["before"]);
    world.table(0, 2, 3);
    world.name_cells();
    let (rows, cols) = lines_of(world.doc(), world.block(1));
    let table = world.doc().parent_of(world.doc().parent_of(world.block(1)).unwrap()).unwrap();
    let key = attr_key(&Name::new(table::WIDTH));
    let said = |doc: &Document, row: usize, col: usize, width: AttrValue, counter: u64| {
        let node = ed_model::cell_id(table, rows[row], cols[col]);
        doc.apply(&Op::SetAttr { op: id(9, counter), node, key, value: Some(width) }).unwrap().0
    };
    let starts = |doc: &Document| {
        let mut pages =
            Paginator::new(Arc::clone(world.registry.layouts()), Policy::default(), sheet(260, 2000));
        pages.set_resources(Resources::new().with(book()));
        pages.update(doc);
        assert!(pages.run(usize::MAX));
        let found = pieces(&pages.pages()[0], &sheet(260, 2000));
        [found[1].x, found[2].x, found[3].x].map(|x| x.minus(pt(10)).minus(table::PAD))
    };
    // The first cell of a column that says a width speaks for it, whatever the cells below say.
    let doc = said(world.doc(), 0, 0, int(i64::from(pt(40).0)), 1);
    let doc = said(&doc, 1, 0, int(i64::from(pt(90).0)), 2);
    assert_eq!(starts(&doc), [pt(0), pt(40), pt(140)]);
    // A width out of range is brought into it: no narrower than ten points, and what is no number is
    // not said.
    let doc = said(world.doc(), 0, 0, int(1), 1);
    let doc = said(&doc, 0, 1, word("wide"), 2);
    assert_eq!(starts(&doc), [pt(0), pt(10), pt(125)]);
    let doc = said(world.doc(), 0, 0, int(i64::MAX), 1);
    assert_eq!(starts(&doc), [pt(0), pt(220), pt(230)], "as wide as leaves the others ten points each");
    // A table with less room than ten points a column still fits in it.
    let mut narrow = World::new(sheet(40, 2000));
    narrow.write(&["x"]);
    narrow.table(0, 1, 4);
    let geometry = narrow.pages.geometry();
    let pages = narrow.settle();
    let (across, _) = ruled_both(&paint(&pages[0]));
    let found = pieces(&pages[0], &geometry);
    let column = found[2].x.minus(found[1].x);
    assert!(column < pt(10), "narrower than ten points, since there is no more room");
    assert_eq!(across[0].width, column.times(4).plus(table::RULE));
    assert_eq!(found[4].x.minus(found[3].x), column);
}

#[test]
fn a_part_of_a_table_on_a_new_page_has_its_top_line_whole_and_a_split_row_keeps_cells_wide() {
    // One row of two columns made one cell, with more text than a page holds: on every page the part
    // of the cell is as wide as both columns.
    let mut world = World::new(sheet(260, 100));
    world.write(&["before"]);
    world.table(0, 1, 2);
    world.across((1, 0), (2, 0));
    world.run(table::MERGE_CELLS, &Args::new());
    world.caret(1, 0);
    world.type_text(&LATIN.repeat(3));
    let geometry = world.pages.geometry();
    let pages = world.settle();
    assert!(pages.len() > 1);
    for page in &pages[..2] {
        let cell = pieces(page, &geometry).into_iter().find(|piece| piece.node == world.block(1)).unwrap();
        assert_eq!(cell.fragment.size.inline, pt(240).minus(table::PAD.times(2)));
    }
    // Three rows of two columns; the first cells of the last two rows one cell; the last row's own cell
    // taller than a page. On some sheet the last row starts a page: the line above it there is whole,
    // though on a page with the row before it would stop at the cell that comes down.
    let made = |height: i32| {
        let mut world = World::new(sheet(260, height));
        world.write(&["before"]);
        world.table(0, 3, 2);
        world.name_cells();
        world.across((3, 0), (5, 0));
        world.run(table::MERGE_CELLS, &Args::new());
        let last = world.texts().iter().position(|text| text == "c6").unwrap();
        world.caret(last, 0);
        world.type_text(&LATIN.repeat(3));
        world
    };
    let starts_a_page = |world: &mut World| {
        let geometry = world.pages.geometry();
        let last = world.block(world.texts().len() - 2);
        let pages = world.settle();
        pages.iter().position(|page| {
            let found = pieces(page, &geometry);
            found.first().is_some_and(|first| first.node == last && first.text.rows.start == 0)
        })
    };
    let (height, page) = (70..220)
        .find_map(|height| {
            starts_a_page(&mut made(height)).filter(|page| *page > 0).map(|page| (height, page))
        })
        .unwrap();
    let mut world = made(height);
    let pages = world.settle();
    let (across, _) = ruled_both(&paint(&pages[page]));
    let top = across.iter().map(|rule| rule.y).min().unwrap();
    let first: Vec<_> = across.iter().filter(|rule| rule.y == top).collect();
    assert_eq!(first.len(), 1);
    assert_eq!((first[0].x, first[0].width), (pt(10), pt(240).plus(table::RULE)));
}

#[test]
fn merging_widens_until_no_cell_lies_half_inside_and_splitting_takes_the_caret_s_cell() {
    let mut world = World::new(sheet(260, 2000));
    world.write(&["before"]);
    world.table(0, 2, 5);
    world.name_cells();
    let geometry = world.pages.geometry();
    let at = |world: &World, text: &str| world.texts().iter().position(|found| found == text).unwrap();
    let merge = |world: &mut World, from: &str, to: &str| {
        let ends = ((at(world, from), 0), (at(world, to), 0));
        world.across(ends.0, ends.1);
        world.run(table::MERGE_CELLS, &Args::new());
    };
    // The last two cells of the first row are one cell; the third and fourth of the second row another.
    merge(&mut world, "c4", "c5");
    merge(&mut world, "c8", "c9");
    let downs = |world: &mut World| ruled_both(&paint(&world.settle()[0])).1.len();
    assert_eq!(downs(&mut world), 6, "six lines, two of them in one row only");
    let wide = |world: &mut World, text: &str| {
        let pages = world.settle();
        pieces(&pages[0], &geometry)[at(world, text)].fragment.size.inline.plus(table::PAD.times(2))
    };
    assert_eq!((wide(&mut world, "c4"), wide(&mut world, "c8")), (pt(96), pt(96)));
    // Split with the caret in the second: the first stays merged.
    world.caret(at(&world, "c8"), 0);
    world.run(table::SPLIT_CELL, &Args::new());
    assert_eq!((wide(&mut world, "c4"), wide(&mut world, "c8")), (pt(96), pt(48)));
    // Merged again: what the cell held stayed in it, so the other end is the empty cell after it.
    let ends = ((at(&world, "c8"), 0), (at(&world, "c9") + 1, 0));
    world.across(ends.0, ends.1);
    world.run(table::MERGE_CELLS, &Args::new());
    assert_eq!(wide(&mut world, "c8"), pt(96));
    // From the second cell of the first row to the merged cell of the second: that cell reaches under
    // the merged cell of the first row, which so comes inside too. All but the first column is one cell.
    merge(&mut world, "c2", "c8");
    let pages = world.settle();
    let found = pieces(&pages[0], &geometry);
    assert_eq!(found[at(&world, "c2")].fragment.size.inline, pt(192).minus(table::PAD.times(2)));
    assert_eq!(downs(&mut world), 3, "the two sides and the line after the first column");
    let texts = world.texts();
    assert_eq!(texts[1..11], ["c1", "c2", "c3", "c4", "c5", "c7", "c8", "c9", "c10", "c6"]);
    // Cells of two tables are not made one.
    world.caret(at(&world, "before"), 0);
    world.table(0, 1, 2);
    let first = at(&world, "before") + 1;
    world.across((first, 0), (at(&world, "c2"), 0));
    assert_eq!(world.try_run(table::MERGE_CELLS, &Args::new()), Ok(Ran::NotApplicable));
}

/// The coloured boxes of a page that are not black: each one's colour and box, in drawing order.
fn shades(list: &List, color: Color) -> Vec<ed_display::Rect> {
    let shade = |item: &Item| match item {
        Item::Fill { rect, color: found } if *found == color => Some(*rect),
        _ => None,
    };
    list.items.iter().filter_map(shade).collect()
}

#[test]
fn the_erase_keys_take_a_whole_word_where_that_is_asked() {
    let mut world = World::new(sheet(400, 2000));
    world.write(&["one two,  three", "العَقْد الأول"]);
    let whole = || Args::new().with("word", AttrValue::Bool(true));
    // Back: the spaces before the caret and the word before them; a sign that is no letter alone.
    world.caret(0, 15);
    world.run(editing::DELETE_BACKWARD, &whole());
    assert_eq!(world.texts()[0], "one two,  ");
    world.run(editing::DELETE_BACKWARD, &whole());
    assert_eq!(world.texts()[0], "one two");
    world.run(editing::DELETE_BACKWARD, &whole());
    assert_eq!(world.texts()[0], "one ");
    // Inside a word: from the caret to the word's start, and no further.
    world.caret(0, 2);
    world.run(editing::DELETE_BACKWARD, &whole());
    assert_eq!(world.texts()[0], "e ");
    // On: the word and the spaces after it. A word written with its short vowels is one word.
    world.caret(1, 0);
    world.run(editing::DELETE_FORWARD, &whole());
    assert_eq!(world.texts()[1], "الأول");
    world.run(editing::DELETE_FORWARD, &whole());
    assert_eq!(world.texts()[1], "");
    // At a block's start the blocks are joined, as without the word key.
    world.run(editing::DELETE_BACKWARD, &whole());
    assert_eq!(world.texts(), ["e "]);
    let wrong = Args::new().with("word", int(1));
    assert_eq!(world.try_run(editing::DELETE_BACKWARD, &wrong), Err(CommandError::BadArg(Arc::from("word"))));
    world.doc().check().unwrap();
}

#[test]
fn text_is_given_all_its_looks_at_once_and_made_plain_again() {
    let mut world = World::new(sheet(400, 2000));
    world.write(&["plain bold link"]);
    let said = |world: &World, at: u64, name: &str| -> Option<AttrValue> {
        let doc = world.doc();
        let ids = doc.ids_between(world.block(0), at, at + 1).unwrap();
        let props = doc.char_props(ids.iter().next().unwrap());
        props[0].1.get(marks::key(name)).cloned()
    };
    world.pick(0, 6, 10);
    world.run(marks::TOGGLE_BOLD, &Args::new());
    world.run(marks::SET_COLOR, &Args::new().with("value", int(0xFF00_00FF)));
    world.pick(0, 11, 15);
    world.run(marks::SET_LINK, &Args::new().with("value", word("https://example.com/")));
    world.run(marks::TOGGLE_ITALIC, &Args::new());
    // The looks of other text, all of them: what is named is so, what is not named goes.
    let looks = Args::new().with("italic", AttrValue::Bool(true)).with("size", int(i64::from(pt(20).0)));
    world.pick(0, 0, 10);
    world.run(marks::SET_LOOKS, &looks);
    for at in [0, 7] {
        assert_eq!(said(&world, at, marks::ITALIC), Some(AttrValue::Bool(true)));
        assert_eq!(said(&world, at, marks::SIZE), Some(int(i64::from(pt(20).0))));
        assert_eq!((said(&world, at, marks::BOLD), said(&world, at, marks::COLOR)), (None, None));
    }
    // Plain again: nothing named. Where the text leads stays.
    world.pick(0, 0, 15);
    world.run(marks::SET_LOOKS, &Args::new());
    for at in [0, 7, 12] {
        for name in marks::LOOKS {
            assert_eq!(said(&world, at, name), None, "{name} at {at}");
        }
    }
    assert_eq!(said(&world, 12, marks::LINK), Some(word("https://example.com/")));
    // A look that makes no sense is refused, and nothing changes.
    let wrong = Args::new().with("bold", AttrValue::Bool(true)).with("size", word("large"));
    assert_eq!(world.try_run(marks::SET_LOOKS, &wrong), Err(CommandError::BadArg(Arc::from("size"))));
    assert_eq!(said(&world, 0, marks::BOLD), None);
    // With nothing picked the text typed next looks so, and only so.
    world.caret(0, 5);
    world.run(marks::TOGGLE_BOLD, &Args::new());
    world.run(marks::SET_LOOKS, &Args::new().with("underline", AttrValue::Bool(true)));
    world.type_text("x");
    assert_eq!(
        (said(&world, 5, marks::UNDERLINE), said(&world, 5, marks::BOLD)),
        (Some(AttrValue::Bool(true)), None)
    );
    world.doc().check().unwrap();
}

#[test]
fn the_first_row_and_the_first_column_of_a_table_are_made_cells_of_titles_and_plain_again() {
    let mut world = World::new(sheet(260, 2000));
    world.write(&["before"]);
    world.table(0, 2, 3);
    world.name_cells();
    // Blocks 1 to 6 are the cells, row by row: c1 c2 c3 / c4 c5 c6.
    let fills = |world: &World| -> Vec<bool> {
        let cells = world.registry.ask(&Name::new(table::CELLS), world.doc(), &Args::new()).unwrap();
        cells.iter().map(|cell| cell.said.get("fill") == Some(&int(table::TITLES_FILL))).collect()
    };
    let bolds =
        |world: &World| -> Vec<bool> { (1..=6).map(|block| world.bold(block).contains('B')).collect() };
    let yes = |name: &str, on: bool| Args::new().with(name, AttrValue::Bool(on));
    world.caret(5, 0);
    // A colour of its own behind the corner's neighbour stays whatever is said of titles.
    world.caret(2, 0);
    world.run(table::SET_CELL_FILL, &Args::new().with("value", int(0xE2EF_DAFF)));
    world.run(table::SET_TABLE_TITLES, &yes("row", true));
    assert_eq!(fills(&world), [true, false, true, false, false, false]);
    assert_eq!(bolds(&world), [true, true, true, false, false, false]);
    assert_eq!(world.bold(2), "BB", "all of a cell's words");
    world.run(table::SET_TABLE_TITLES, &yes("column", true));
    assert_eq!(fills(&world), [true, false, true, true, false, false]);
    assert_eq!(bolds(&world), [true, true, true, true, false, false]);
    assert_eq!(world.try_run(table::SET_TABLE_TITLES, &Args::new()), Ok(Ran::NotApplicable), "nothing said");
    // The row plain again: the corner goes with the row, the rest of the column stays.
    world.run(table::SET_TABLE_TITLES, &yes("row", false));
    assert_eq!(fills(&world), [false, false, false, true, false, false]);
    assert_eq!(bolds(&world), [false, false, false, true, false, false]);
    let own = world.registry.ask(&Name::new(table::CELLS), world.doc(), &Args::new()).unwrap();
    assert_eq!(own[1].said.get("fill"), Some(&int(0xE2EF_DAFF)), "its own colour is kept");
    // Both at once; one step back takes both away again.
    world.run(table::SET_TABLE_TITLES, &yes("row", true).with("column", AttrValue::Bool(false)));
    assert_eq!(fills(&world), [true, false, true, false, false, false]);
    world.editor.undo().unwrap();
    assert_eq!(fills(&world), [false, false, false, true, false, false]);
    let wrong = Args::new().with("row", int(1));
    assert_eq!(world.try_run(table::SET_TABLE_TITLES, &wrong), Err(CommandError::BadArg(Arc::from("row"))));
    // Outside a table there are no titles to make; a table that is kept as it is keeps its cells.
    world.caret(0, 0);
    assert_eq!(world.try_run(table::SET_TABLE_TITLES, &yes("row", true)), Ok(Ran::NotApplicable));
    world.caret(5, 0);
    world.run(table::SET_TABLE_LOCK, &Args::new().with("value", AttrValue::Bool(true)));
    assert_eq!(world.try_run(table::SET_TABLE_TITLES, &yes("row", true)), Ok(Ran::NotApplicable));
    world.doc().check().unwrap();
}

#[test]
fn a_cell_has_a_colour_behind_it_and_its_content_stands_where_it_says() {
    let mut world = World::new(sheet(260, 2000));
    world.write(&["before"]);
    world.table(0, 2, 2);
    world.name_cells();
    world.caret(2, 2);
    world.type_text(&format!(" {LATIN}"));
    let geometry = world.pages.geometry();
    let (green, grey) = (Color(0xE2EF_DAFF), Color(0xF9FA_FBFF));
    let fill = |color: Color| Args::new().with("value", int(i64::from(color.0)));
    let tops = |world: &mut World| -> Vec<Au> {
        ruled_both(&paint(&world.settle()[0])).0.iter().map(|rule| rule.y).collect()
    };
    let rows = tops(&mut world);
    // The first cell, with a colour: behind the whole cell, as tall as its row, drawn before its text.
    world.caret(1, 0);
    world.run(table::SET_CELL_FILL, &fill(green));
    let list = paint(&world.settle()[0]);
    let behind = shades(&list, green);
    assert_eq!(behind.len(), 1);
    assert_eq!((behind[0].x, behind[0].y), (pt(10), rows[0]));
    assert_eq!((behind[0].width, behind[0].height), (pt(120), rows[1].minus(rows[0])));
    let at = |wanted: &dyn Fn(&Item) -> bool| list.items.iter().position(wanted).unwrap();
    let shade = at(&|item| matches!(item, Item::Fill { color, .. } if *color == green));
    let letters = at(&|item| matches!(item, Item::Glyphs { y, .. } if *y > rows[0]));
    assert!(shade < letters, "the colour is under the letters");
    assert_eq!(world.try_run(table::SET_CELL_FILL, &fill(green)), Ok(Ran::NotApplicable), "said already");
    // Every cell that what is picked reaches into; a merged cell has its colour behind all of it.
    world.across((3, 0), (4, 1));
    world.run(table::SET_CELL_FILL, &fill(grey));
    assert_eq!(shades(&paint(&world.settle()[0]), grey).len(), 2);
    world.run(table::MERGE_CELLS, &Args::new());
    let wide = shades(&paint(&world.settle()[0]), grey);
    assert_eq!((wide.len(), wide[0].width, wide[0].y), (1, pt(240), rows[1]));
    world.run(table::SET_CELL_FILL, &Args::new());
    assert_eq!(shades(&paint(&world.settle()[0]), grey).len(), 0);
    assert_eq!(shades(&paint(&world.settle()[0]), green).len(), 1, "the other cell keeps its own");
    // The merged cell holds two blocks now: the second row is taller than it was.
    let rows = tops(&mut world);
    // What is no colour.
    let bad = |name: &str| Err(CommandError::BadArg(Arc::from(name)));
    for value in [int(-1), int(1 << 32), word("green")] {
        assert_eq!(world.try_run(table::SET_CELL_FILL, &Args::new().with("value", value)), bad("value"));
    }
    // The first cell's one line in a row of several: at the top, in the middle, at the bottom.
    let line = |world: &mut World| {
        let pages = world.settle();
        let found = pieces(&pages[0], &geometry);
        (found[1].y, found[1].fragment.size.block)
    };
    let (top, tall) = line(&mut world);
    let room = rows[1].minus(rows[0]).minus(table::PAD_V.times(2));
    assert_eq!(top, rows[0].plus(table::PAD_V));
    world.caret(1, 0);
    let stand = |value: &str| Args::new().with("value", word(value));
    world.run(table::SET_CELL_ALIGN, &stand(table::MIDDLE));
    assert_eq!(line(&mut world).0, top.plus(Au(room.minus(tall).0.div_euclid(2))));
    world.run(table::SET_CELL_ALIGN, &stand(table::BOTTOM));
    assert_eq!(line(&mut world).0, top.plus(room.minus(tall)));
    assert_eq!(world.try_run(table::SET_CELL_ALIGN, &stand(table::BOTTOM)), Ok(Ran::NotApplicable));
    world.run(table::SET_CELL_ALIGN, &Args::new());
    assert_eq!(line(&mut world).0, top);
    assert_eq!(world.try_run(table::SET_CELL_ALIGN, &stand("sideways")), bad("value"));
    assert_eq!(world.try_run(table::SET_CELL_ALIGN, &Args::new().with("value", int(1))), bad("value"));
    assert_eq!(tops(&mut world), rows, "the rows are as tall as they were");
    // A row is no shorter than it says, and as tall as its cells when it says less.
    let height = |points: i32| Args::new().with("height", int(i64::from(pt(points).0)));
    world.caret(3, 0);
    world.run(table::SET_ROW_HEIGHT, &height(60));
    let after = tops(&mut world);
    assert_eq!((after[1], after[2].minus(after[1])), (rows[1], pt(60)));
    assert_eq!(world.try_run(table::SET_ROW_HEIGHT, &height(60)), Ok(Ran::NotApplicable), "said already");
    world.run(table::SET_ROW_HEIGHT, &height(2));
    assert_eq!(tops(&mut world), rows);
    world.run(table::SET_ROW_HEIGHT, &height(2000));
    world.run(table::SET_ROW_HEIGHT, &Args::new());
    assert_eq!(tops(&mut world), rows);
    for value in [int(63), int(2000 * 64 + 1), word("tall")] {
        assert_eq!(world.try_run(table::SET_ROW_HEIGHT, &Args::new().with("height", value)), bad("height"));
    }
    // The height stays with the row when the column it was said in goes.
    world.caret(3, 0);
    world.run(table::SPLIT_CELL, &Args::new());
    world.run(table::SET_ROW_HEIGHT, &height(60));
    world.run(table::DELETE_COLUMN, &Args::new());
    let after = tops(&mut world);
    assert_eq!(after[2].minus(after[1]), pt(60));
    // Outside a table there is no cell and no row.
    world.caret(0, 0);
    for (name, args) in [
        (table::SET_CELL_FILL, fill(green)),
        (table::SET_CELL_ALIGN, stand(table::MIDDLE)),
        (table::SET_ROW_HEIGHT, height(60)),
    ] {
        assert_eq!(world.try_run(name, &args), Ok(Ran::NotApplicable), "{name}");
    }
}

#[test]
fn what_cells_say_by_hand_still_gives_a_table_and_a_cell_over_pages_keeps_its_colour() {
    let mut world = World::new(sheet(260, 2000));
    world.write(&["before"]);
    world.table(0, 1, 2);
    world.name_cells();
    let (rows, cols) = lines_of(world.doc(), world.block(1));
    let table = world.doc().parent_of(world.doc().parent_of(world.block(1)).unwrap()).unwrap();
    let said = |doc: &Document, col: usize, name: &str, value: AttrValue, counter: u64| {
        let node = ed_model::cell_id(table, rows[0], cols[col]);
        let key = attr_key(&Name::new(name));
        doc.apply(&Op::SetAttr { op: id(9, counter), node, key, value: Some(value) }).unwrap().0
    };
    let laid = |doc: &Document| {
        let mut pages =
            Paginator::new(Arc::clone(world.registry.layouts()), Policy::default(), sheet(260, 3000));
        pages.set_resources(Resources::new().with(book()));
        pages.update(doc);
        assert!(pages.run(usize::MAX));
        let list = paint(&pages.pages()[0]);
        let found = pieces(&pages.pages()[0], &sheet(260, 3000));
        let across = ruled_both(&list).0;
        (list.items.len(), found[1].y, across[1].y.minus(across[0].y))
    };
    let plain = laid(world.doc());
    // A colour that is none, a way of standing nobody knows: as if not said.
    let doc = said(world.doc(), 0, table::FILL, int(-7), 1);
    let doc = said(&doc, 0, table::ALIGN, word("sideways"), 2);
    let doc = said(&doc, 1, table::FILL, word("green"), 3);
    assert_eq!(laid(&doc), plain);
    // A height out of range is brought into it; the tallest a cell of the row says counts.
    let doc = said(world.doc(), 0, table::HEIGHT, int(i64::MAX), 1);
    let doc = said(&doc, 1, table::HEIGHT, int(i64::from(pt(40).0)), 2);
    assert_eq!(laid(&doc).2, pt(2000));
    let doc = said(world.doc(), 0, table::HEIGHT, int(-3), 1);
    assert_eq!(laid(&doc).2, plain.2);
    let doc = said(&doc, 1, table::HEIGHT, int(i64::from(pt(40).0)), 2);
    assert_eq!(laid(&doc).2, pt(40));
    // A cell that goes over pages has its colour behind each part, and none of it below a page.
    let mut world = World::new(sheet(260, 100));
    world.write(&["before"]);
    world.table(0, 1, 1);
    world.caret(1, 0);
    world.type_text(&LATIN.repeat(3));
    let pink = Color(0xFFDD_DDFF);
    world.run(table::SET_CELL_FILL, &Args::new().with("value", int(i64::from(pink.0))));
    let geometry = world.pages.geometry();
    let bottom = geometry.top.plus(geometry.body().block);
    let pages = world.settle();
    assert!(pages.len() > 2);
    for (number, page) in pages.iter().enumerate() {
        let list = paint(page);
        let behind = shades(&list, pink);
        let cell = pieces(page, &geometry).into_iter().find(|piece| piece.node == world.block(1));
        assert_eq!(behind.len(), usize::from(cell.is_some()), "page {number}");
        if let (Some(shade), Some(cell)) = (behind.first(), cell) {
            assert!(shade.y.plus(shade.height) <= bottom, "page {number}");
            let part = cell.fragment.size.block.plus(table::PAD_V.times(2));
            assert_eq!((shade.y, shade.height), (cell.y.minus(table::PAD_V), part), "page {number}");
        }
    }
}

#[test]
fn the_name_a_block_is_known_by_stays_with_its_first_half() {
    let mut world = World::new(sheet(260, 2000));
    world.write(&["first half", "other"]);
    let name = |value: &str| Args::new().with("value", word(value));
    let first = world.block(0);
    world.caret(0, 0);
    world.run(paragraph::SET_REF, &name("a"));
    world.caret(1, 0);
    world.run(paragraph::SET_REF, &name("b"));
    assert_eq!(paragraph::find(world.doc(), "a"), Some(first));
    assert_eq!(paragraph::find(world.doc(), "b"), Some(world.block(1)));
    assert_eq!((paragraph::find(world.doc(), "c"), paragraph::find(world.doc(), "")), (None, None));
    // A name is one block's: what another block has is refused, and so is what is no name.
    let bad = Err(CommandError::BadArg(Arc::from("value")));
    assert_eq!(world.try_run(paragraph::SET_REF, &name("a")), bad);
    assert_eq!(world.try_run(paragraph::SET_REF, &name("")), bad);
    assert_eq!(world.try_run(paragraph::SET_REF, &name("a\nb")), bad);
    assert_eq!(world.try_run(paragraph::SET_REF, &name(&"n".repeat(129))), bad);
    assert_eq!(world.try_run(paragraph::SET_REF, &Args::new().with("value", int(1))), bad);
    assert_eq!(world.try_run(paragraph::SET_REF, &name("b")), Ok(Ran::NotApplicable), "its own name already");
    world.run(paragraph::SET_REF, &name(&"n".repeat(128)));
    world.run(paragraph::SET_REF, &Args::new());
    assert_eq!(world.attr(1, paragraph::REF), None);
    assert_eq!(world.try_run(paragraph::SET_REF, &Args::new()), Ok(Ran::NotApplicable));
    // A block split in two keeps its name on the first half only.
    world.caret(0, 5);
    world.run(editing::SPLIT_BLOCK, &Args::new());
    assert_eq!(world.texts()[..2], ["first", " half"]);
    assert_eq!((world.attr(0, paragraph::REF), world.attr(1, paragraph::REF)), (Some(word("a")), None));
    assert_eq!(paragraph::find(world.doc(), "a"), Some(first));
    // Two blocks that got one name some other way: the first in reading order is meant.
    let key = attr_key(&Name::new(paragraph::REF));
    let twice = Op::SetAttr { op: id(9, 1), node: world.block(2), key, value: Some(word("a")) };
    assert_eq!(paragraph::find(&world.doc().apply(&twice).unwrap().0, "a"), Some(first));
}

#[test]
fn a_field_that_floats_takes_no_room_and_is_drawn_over_the_page_from_its_block_s_corner() {
    let mut world = World::new(sheet(260, 2000));
    world.write(&["abcd", "below", LATIN]);
    let geometry = world.pages.geometry();
    let before = world.settle();
    let plain: Vec<_> = pieces(&before[0], &geometry)
        .iter()
        .map(|piece| (piece.y, piece.text.para.rows[0].clone()))
        .collect();
    let far = |points: i32| int(i64::from(pt(points).0));
    let new = Args::new().with("id", word("sign")).with("name", word("Sign")).with("type", word("signature"));
    world.caret(0, 2);
    world.run(
        field::INSERT_FIELD,
        &new.with("width", far(60)).with("height", far(20)).with("x", far(100)).with("y", far(30)),
    );
    assert_eq!((world.texts()[0].as_str(), world.head()), ("ab\u{FFFC}cd", (0, 3)));
    let pages = world.settle();
    let found = pieces(&pages[0], &geometry);
    // It takes no room: the line is as wide and as tall as it was, and what follows stands where it stood.
    let row = &found[0].text.para.rows[0];
    assert_eq!(
        (row.line.width, row.height, row.baseline),
        (plain[0].1.line.width, plain[0].1.height, plain[0].1.baseline)
    );
    assert_eq!((found[1].y, found[2].y), (plain[1].0, plain[2].0));
    // Its box stands a hundred points across and thirty down from the corner of its block.
    let list = paint(&pages[0]);
    let shown = boxes(&list);
    assert_eq!(shown.len(), 1);
    let rect = shown[0].1;
    assert_eq!((rect.x, rect.y), (found[0].x.plus(pt(100)), found[0].y.plus(pt(30))));
    assert_eq!((rect.width, rect.height), (pt(60), pt(20)));
    // It is drawn after the text of every block, with its name in it: it lies over the third block.
    let at = |wanted: &dyn Fn(&Item) -> bool| list.items.iter().rposition(wanted).unwrap();
    let last_plain = at(&|item| matches!(item, Item::Glyphs { glyphs, .. } if glyphs.len() > 10));
    let its_box = at(
        &|item| matches!(item, Item::Fill { color, .. } if [field::EMPTY, field::WAITED_FOR].contains(color)),
    );
    assert!(rect.y.plus(rect.height) > found[2].y && its_box > last_plain);
    assert_eq!(lettered(&list).last().unwrap().3, "Sign");
    // A caret stands at one place before and after it.
    let caret = |world: &World, offset: u64, affinity| {
        let at = Hit { node: world.block(0), offset, affinity };
        world.pages.caret(at).unwrap().1.x
    };
    assert_eq!(caret(&world, 2, Affinity::After), caret(&world, 3, Affinity::Before));
    // In a block that starts at the right, across is from the right.
    world.caret(0, 0);
    world.run(paragraph::SET_DIRECTION, &Args::new().with("value", word("rtl")));
    let rtl = boxes(&paint(&world.settle()[0]))[0].1;
    assert_eq!((rtl.x, rtl.y), (pt(10 + 240 - 100 - 60), rect.y));
    world.run(paragraph::SET_DIRECTION, &Args::new());
    // Moved by its name; a field floats only if it says both how far across and how far down.
    let named = || Args::new().with("id", word("sign"));
    world.run(field::SET_FIELD, &named().with("x", far(-5)).with("y", far(0)));
    let moved = boxes(&paint(&world.settle()[0]))[0].1;
    assert_eq!((moved.x, moved.y), (found[0].x.minus(pt(5)), found[0].y));
    // Signed, it is the picture it was signed with, where it floats.
    world.run(field::SET_FIELD, &named().with("value", word("/signatures/1.png")));
    let pages = world.settle();
    let signed = pictures(&paint(&pages[0]));
    assert_eq!((signed.len(), signed[0].1.x, signed[0].1.y), (1, moved.x, moved.y));
    assert_eq!(pieces(&pages[0], &geometry)[0].text.para.rows[0].line.width, plain[0].1.line.width);
    world.run(field::SET_FIELD, &named().with("value", word("")));
    // How far across alone, or how far down alone, is not enough to float.
    for (gone, kept) in [("x", "y"), ("y", "x")] {
        world.run(field::SET_FIELD, &named().with(gone, AttrValue::Null).with(kept, far(7)));
        let pages = world.settle();
        let inline = pieces(&pages[0], &geometry);
        let wide = inline[0].text.para.rows[0].line.width;
        assert_eq!(wide, plain[0].1.line.width.plus(pt(60)), "back in its line without {gone}");
    }
    // How far is no further than four thousand points either way.
    for (arg, value) in [
        ("x", int(4000 * 64 + 1)),
        ("y", int(-4000 * 64 - 1)),
        ("x", word("far")),
        ("y", AttrValue::Bool(true)),
    ] {
        let bad = Err(CommandError::BadArg(Arc::from(arg)));
        assert_eq!(world.try_run(field::SET_FIELD, &named().with(arg, value)), bad, "{arg}");
    }
    world.run(field::SET_FIELD, &named().with("x", int(4000 * 64)).with("y", int(-4000 * 64)));
}

#[test]
fn a_field_floats_once_from_a_block_on_two_pages_and_stored_by_hand_stays_near() {
    // A long block with a field that floats, over two pages: the field is drawn with the block's first
    // line, not again with the rest.
    let mut world = World::new(sheet(260, 120));
    world.write(&["before", &LATIN.repeat(3)]);
    let far = |points: i32| int(i64::from(pt(points).0));
    let new = Args::new().with("id", word("f")).with("name", word("N")).with("type", word("text"));
    world.caret(1, 5);
    world.run(field::INSERT_FIELD, &new.with("x", far(10)).with("y", far(5)));
    let geometry = world.pages.geometry();
    let pages = world.settle();
    assert!(pages.len() > 1);
    let counts: Vec<usize> = pages.iter().map(|page| boxes(&paint(page)).len()).collect();
    assert_eq!(counts.iter().sum::<usize>(), 1);
    assert_eq!(counts[0], 1);
    // Stored further than a field may float: brought back to as far as it may.
    let key = |name: &str| ed_api::prop_key(&Name::new(name), false);
    let elems = world.doc().ids_between(world.block(1), 5, 6).unwrap();
    let changes = vec![(key(field::X), Some(int(i64::MAX))), (key(field::Y), Some(int(i64::MIN)))];
    let doc = world.doc().apply(&Op::SetPropsOn { elems: elems.clone(), changes }).unwrap().0;
    let mut other = Paginator::new(Arc::clone(world.registry.layouts()), Policy::default(), sheet(260, 120));
    other.set_resources(Resources::new().with(book()));
    other.update(&doc);
    assert!(other.run(usize::MAX));
    let block =
        pieces(&other.pages()[0], &geometry).into_iter().find(|piece| piece.node == world.block(1)).unwrap();
    let rect = boxes(&paint(&other.pages()[0]))[0].1;
    assert_eq!((rect.x, rect.y), (block.x.plus(pt(4000)), Au(block.y.0 - pt(4000).0)));
    // What is no number is not said: the field is in its line.
    let changes = vec![(key(field::X), Some(word("far")))];
    let doc = world.doc().apply(&Op::SetPropsOn { elems, changes }).unwrap().0;
    let mut other = Paginator::new(Arc::clone(world.registry.layouts()), Policy::default(), sheet(260, 2000));
    other.set_resources(Resources::new().with(book()));
    other.update(&doc);
    assert!(other.run(usize::MAX));
    let list = paint(&other.pages()[0]);
    let found = pieces(&other.pages()[0], &sheet(260, 2000));
    let rect = boxes(&list)[0].1;
    assert!(
        rect.x > found[1].x.plus(pt(10)) && rect.y >= found[1].y,
        "in the first line, after five letters"
    );
}

/// A world whose document has blocks for the head and the foot of every page, on a sheet with margins
/// tall enough for them.
fn with_stories(rtl: bool) -> World {
    let kind = |name: &str| kind_id(&Name::new(name));
    let hidden = attr_key(&Name::new(ed_api::HIDDEN));
    let node = |at: u64, name: &str, shape: Shape, pos: NodePos| Op::InsertNode {
        id: id(1, at),
        kind: kind(name),
        shape,
        pos,
    };
    let text = |at: u64, block: u64, text: &str| Op::InsertText {
        id0: id(1, at),
        at: ed_model::Anchor::Start(id(1, block)),
        text: Arc::from(text),
        props: ed_model::TextProps::Inherit,
    };
    let said = |at: u64, block: u64| Op::SetAttr {
        op: id(1, at),
        node: id(1, block),
        key: hidden,
        value: Some(AttrValue::Bool(true)),
    };
    let ops = [
        node(10, document::PAGE_HEAD, Shape::Blocks, NodePos::FirstIn(id(1, 1))),
        node(11, paragraph::NODE, Shape::Inline, NodePos::FirstIn(id(1, 10))),
        text(20, 11, "HEAD LINE"),
        node(12, paragraph::NODE, Shape::Inline, NodePos::After(id(1, 11))),
        text(40, 12, "second head line"),
        said(60, 10),
        node(13, document::PAGE_FOOT, Shape::Blocks, NodePos::After(id(1, 2))),
        node(14, paragraph::NODE, Shape::Inline, NodePos::FirstIn(id(1, 13))),
        text(70, 14, "FOOT"),
        said(80, 13),
    ];
    let doc = ops.iter().fold(blank(), |doc, op| doc.apply(op).unwrap().0);
    let registry = registry();
    let replica = Replica::new(ActorId::new(10), doc, 0, Arc::new(AllowAll));
    let editor = Editor::new(Arc::clone(&registry), replica, 1);
    let geometry = Geometry {
        width: pt(260),
        height: pt(300),
        top: pt(80),
        bottom: pt(80),
        start: pt(10),
        end: pt(30),
        rtl,
    };
    let mut pages = Paginator::new(Arc::clone(registry.layouts()), Policy::default(), geometry);
    pages.set_resources(Resources::new().with(book()));
    World { registry, editor, pages }
}

#[test]
fn a_change_at_the_foot_shows_on_the_pages_that_are_kept() {
    // The foot's blocks come last in the document: a change in them drops no page of the text.
    let mut world = with_stories(false);
    world.write(&[LATIN; 12]);
    let pages = world.settle();
    assert!(pages.len() >= 2);
    let write = Op::InsertText {
        id0: id(9, 1),
        at: ed_model::Anchor::Start(id(1, 14)),
        text: Arc::from("NEW "),
        props: ed_model::TextProps::Inherit,
    };
    let changed = world.doc().apply(&write).unwrap().0;
    world.pages.update(&changed);
    // Before any page is made again, each one kept shows the new words at its foot.
    let kept = world.pages.pages().len();
    assert!(kept >= pages.len() - 1, "all but the last page of the text are kept: {kept}");
    for number in 0..kept {
        let runs = lettered(&world.pages.show(number).unwrap());
        assert!(runs.iter().any(|run| run.3.starts_with("NEW FOOT")), "page {number}: {:?}", runs.last());
    }
}

#[test]
fn blocks_at_the_head_and_the_foot_of_every_page_are_no_part_of_the_text() {
    let mut world = with_stories(false);
    // The document's text is its one block: what stands at the head and the foot is not walked.
    assert_eq!(world.texts(), [""]);
    world.write(&[LATIN; 6]);
    assert_eq!(world.texts().len(), 6);
    let pages = world.settle();
    assert!(pages.len() >= 3);
    let geometry = world.pages.geometry();
    let line = pieces(&pages[0], &geometry)[0].text.para.rows[0].height;
    for (number, page) in pages.iter().enumerate() {
        // The page's own content first, as without them; then the head, then the foot.
        let mut bare = page.clone();
        bare.stood.clear();
        let content = paint(&bare);
        assert_eq!(paint(page).items, world.pages.show(number).unwrap().items, "they are of the page");
        let shown = world.pages.show(number).unwrap();
        assert_eq!(shown.items[..content.items.len()], content.items[..], "page {number}");
        let extra = List {
            items: shown.items[content.items.len()..].to_vec(),
            texts: shown.texts.clone(),
            ..List::default()
        };
        let runs = lettered(&shown);
        let runs = &runs[runs.len() - 3..];
        assert_eq!(extra.items.len(), 3, "page {number}");
        assert_eq!(
            runs.iter().map(|run| run.3.as_str()).collect::<Vec<_>>(),
            ["HEAD LINE", "second head line", "FOOT"]
        );
        // The head starts thirty-six points from the top, at the edge of the text; its lines follow
        // one another; the foot's last line ends thirty-six points from the bottom.
        assert_eq!(runs[0].0, pt(10), "page {number}");
        assert!(runs[0].1 > pt(36) && runs[0].1 < pt(36).plus(line));
        assert_eq!(runs[1].1, runs[0].1.plus(line));
        assert!(runs[2].1 < pt(300 - 36) && runs[2].1 > Au(pt(300 - 36).0 - line.0));
    }
    // A caret never goes into them: from the start of the text, left stays; from its end, right stays.
    let mut view = View::new(world.editor, world.pages);
    view.layout(usize::MAX);
    assert!(view.press(Motion::DocStart, false) || view.head().is_some());
    let start = view.head().unwrap();
    assert!(!key(&mut view, Go::Left));
    assert_eq!(view.head().unwrap(), start);
    view.press(Motion::DocEnd, false);
    let end = view.head().unwrap();
    assert!(!key(&mut view, Go::Right));
    assert_eq!(view.head().unwrap(), end);
    assert_eq!(text_blocks(view.editor().view()).last(), Some(&end.node));
}

#[test]
fn the_blocks_at_the_head_of_pages_are_taken_away_and_say_they_are_not_shown() {
    // On a sheet that starts at the right they are set from the left edge of the text there, which is
    // the margin where lines end.
    let mut right = with_stories(true);
    right.pages.update(right.editor.view());
    assert!(right.pages.run(usize::MAX));
    let runs = lettered(&right.pages.show(0).unwrap());
    assert_eq!((runs.len(), runs[0].3.as_str(), runs[0].0), (3, "HEAD LINE", pt(30)));
    let mut world = with_stories(false);
    world.write(&["text"]);
    world.settle();
    let mut bare = world.pages.pages()[0].clone();
    bare.stood.clear();
    let content = lettered(&paint(&bare)).len();
    assert_eq!(lettered(&world.pages.show(0).unwrap()).len(), content + 3);
    assert!(document::story(world.doc(), true).is_some() && document::story(world.doc(), false).is_some());
    // Taken away one at a time; twice is nothing to do.
    world.run(document::REMOVE_PAGE_HEAD, &Args::new());
    world.settle();
    let runs = lettered(&world.pages.show(0).unwrap());
    assert_eq!(runs.iter().map(|run| run.3.as_str()).collect::<Vec<_>>()[content..], ["FOOT"]);
    assert_eq!(world.try_run(document::REMOVE_PAGE_HEAD, &Args::new()), Ok(Ran::NotApplicable));
    assert!(document::story(world.doc(), true).is_none());
    // One that does not say it is not shown would have its text walked as the document's.
    let foot = document::story(world.doc(), false).unwrap().id();
    let hidden = attr_key(&Name::new(ed_api::HIDDEN));
    let loose = Op::SetAttr { op: id(9, 1), node: foot, key: hidden, value: None };
    let doc = world.doc().apply(&loose).unwrap().0;
    assert_eq!(text_blocks(&doc).len(), 2);
    world.run(document::REMOVE_PAGE_FOOT, &Args::new());
    world.settle();
    assert_eq!(lettered(&world.pages.show(0).unwrap()).len(), content);
    assert_eq!(world.try_run(document::REMOVE_PAGE_FOOT, &Args::new()), Ok(Ran::NotApplicable));
    assert_eq!(world.texts(), ["text"]);
    // Made anew: one paragraph with the text given, not shown from the start, and only one of a kind.
    world.run(document::ADD_PAGE_HEAD, &Args::new().with("text", word("New head")));
    world.run(document::ADD_PAGE_FOOT, &Args::new());
    assert_eq!(world.try_run(document::ADD_PAGE_HEAD, &Args::new()), Ok(Ran::NotApplicable));
    assert_eq!(world.texts(), ["text"], "not part of the text");
    world.settle();
    let runs = lettered(&world.pages.show(0).unwrap());
    assert_eq!(runs.iter().map(|run| run.3.as_str()).collect::<Vec<_>>()[content..], ["New head"]);
    let head = document::story(world.doc(), true).unwrap();
    assert!(ed_api::is_hidden(&head) && ed_api::is_hidden(&document::story(world.doc(), false).unwrap()));
    world.run(document::REMOVE_PAGE_HEAD, &Args::new());
    let bad = Err(CommandError::BadArg(Arc::from("text")));
    assert_eq!(world.try_run(document::ADD_PAGE_HEAD, &Args::new().with("text", word("a\nb"))), bad);
    assert_eq!(world.try_run(document::ADD_PAGE_HEAD, &Args::new().with("text", int(1))), bad);
    assert_eq!(
        world.try_run(document::ADD_PAGE_HEAD, &Args::new().with("text", word(&"x".repeat(501)))),
        bad
    );
    world.run(document::ADD_PAGE_HEAD, &Args::new().with("text", word(&"x".repeat(500))));
    assert_eq!(world.texts(), ["text"], "still no part of the text");
}

#[test]
fn a_letterhead_brought_into_the_head_lies_behind_the_text_from_the_sheet_s_corner() {
    let mut world = World::new(sheet(260, 400));
    world.write(&["words over the letterhead"]);
    let far = |points: i32| int(i64::from(pt(points).0));
    let yes = AttrValue::Bool(true);
    let picture = |src: &str, behind: bool| {
        brought(&[
            ("into", word("head")),
            ("n", int(1)),
            ("0.n", int(1)),
            ("0.0.image", word(src)),
            ("0.0.width", far(260)),
            ("0.0.height", far(400)),
            ("0.0.x", far(0)),
            ("0.0.y", far(0)),
            ("0.0.page", yes.clone()),
            ("0.0.behind", AttrValue::Bool(behind)),
        ])
    };
    world.run(paste::PASTE, &picture("/letterhead.png", true));
    let list = paint(&world.settle()[0]);
    let first_words = list.items.iter().position(|item| matches!(item, Item::Glyphs { .. }));
    let drawn = list.items.iter().position(|item| matches!(item, Item::Image { .. }));
    assert!(first_words.is_some() && drawn < first_words, "{drawn:?} {first_words:?}");
    assert_eq!(
        pictures(&list),
        [(
            "/letterhead.png".to_owned(),
            ed_display::Rect { x: Au::ZERO, y: Au::ZERO, width: pt(260), height: pt(400) }
        )]
    );
    // One that is not behind lies over the words.
    world.run(paste::PASTE, &picture("/stamp.png", false));
    let list = paint(&world.settle()[0]);
    let last_words = list.items.iter().rposition(|item| matches!(item, Item::Glyphs { .. }));
    let drawn =
        list.items.iter().position(|item| matches!(item, Item::Image { src, .. } if &**src == "/stamp.png"));
    assert!(drawn > last_words, "{drawn:?} {last_words:?}");
    // In the text, it is told as one that floats from the sheet's corner behind the words.
    let mut body = picture("/letterhead.png", true);
    body = body.without("into").0;
    world.run(paste::PASTE, &body);
    let told = world.registry.ask(&Name::new(image::IMAGES), world.doc(), &Args::new()).unwrap();
    assert_eq!((told[0].said.get("page"), told[0].said.get("behind")), (Some(&yes), Some(&yes)));
    let bad = picture("/x.png", true).with("0.0.page", word("yes"));
    assert_eq!(world.try_run(paste::PASTE, &bad), Err(CommandError::BadArg(Arc::from("0.0.image"))));
}

#[test]
fn a_picture_may_float_and_may_be_one_colour() {
    let mut world = World::new(sheet(260, 2000));
    world.write(&["abcd", "below"]);
    let geometry = world.pages.geometry();
    let before = world.settle();
    let plain = pieces(&before[0], &geometry)[0].text.para.rows[0].clone();
    let far = |points: i32| int(i64::from(pt(points).0));
    let sized = || Args::new().with("width", far(40)).with("height", far(30));
    // A picture that floats: no room in its line, its corner where it says from its block's corner.
    world.caret(0, 2);
    world.run(
        image::INSERT_IMAGE,
        &sized().with("src", word("/logo.png")).with("x", far(150)).with("y", far(-20)),
    );
    let pages = world.settle();
    let found = pieces(&pages[0], &geometry);
    assert_eq!(found[0].text.para.rows[0].line.width, plain.line.width);
    let shown = pictures(&paint(&pages[0]));
    assert_eq!(shown.len(), 1);
    assert_eq!((shown[0].1.x, shown[0].1.y), (found[0].x.plus(pt(150)), Au(found[0].y.0 - pt(20).0)));
    assert_eq!((shown[0].1.width, shown[0].1.height), (pt(40), pt(30)));
    // Asked for, it is told with how far from its block's corner it stands; told to stand
    // elsewhere it does, and with nowhere said it stands in its line again.
    let told = |world: &World| -> Vec<(bool, Option<AttrValue>, Option<AttrValue>)> {
        let found = world.registry.ask(&Name::new(image::IMAGES), world.doc(), &Args::new()).unwrap();
        let line = |told: &ed_api::Told| {
            let floats = told.said.get("floats") == Some(&AttrValue::Bool(true));
            (floats, told.said.get("across").cloned(), told.said.get("down").cloned())
        };
        found.iter().map(line).collect()
    };
    assert_eq!(told(&world), [(true, Some(far(150)), Some(far(-20)))]);
    let place = |index: i64| Args::new().with("index", int(index));
    world.run(image::SET_IMAGE_PLACE, &place(0).with("x", far(10)).with("y", far(40)));
    let moved = pictures(&paint(&world.settle()[0]));
    assert_eq!((moved[0].1.x, moved[0].1.y), (found[0].x.plus(pt(10)), found[0].y.plus(pt(40))));
    assert_eq!(told(&world), [(true, Some(far(10)), Some(far(40)))]);
    let same = world.try_run(image::SET_IMAGE_PLACE, &place(0).with("x", far(10)).with("y", far(40)));
    assert_eq!(same, Ok(Ran::NotApplicable));
    world.run(image::SET_IMAGE_PLACE, &place(0));
    assert_eq!(told(&world), [(false, None, None)]);
    let pages = world.settle();
    assert_eq!(pieces(&pages[0], &geometry)[0].text.para.rows[0].line.width, plain.line.width.plus(pt(40)));
    world.run(image::SET_IMAGE_PLACE, &place(0).with("x", far(150)).with("y", far(-20)));
    // Named by its number it is given another size too: one that floats cannot be picked.
    let sized_as = place(0).with("width", far(50)).with("height", far(20));
    world.run(image::SET_IMAGE_SIZE, &sized_as);
    let larger = pictures(&paint(&world.settle()[0]));
    assert_eq!((larger[0].1.width, larger[0].1.height), (pt(50), pt(20)));
    assert_eq!(
        world.try_run(image::SET_IMAGE_SIZE, &place(3).with("width", far(50)).with("height", far(20))),
        Err(CommandError::BadArg(Arc::from("index")))
    );
    world.run(image::SET_IMAGE_SIZE, &place(0).with("width", far(40)).with("height", far(30)));
    // There must be such a picture, and a place is two lengths or none.
    let bad = |name: &str| Err(CommandError::BadArg(Arc::from(name)));
    assert_eq!(world.try_run(image::SET_IMAGE_PLACE, &place(1)), bad("index"));
    assert_eq!(world.try_run(image::SET_IMAGE_PLACE, &place(-1)), bad("index"));
    assert_eq!(world.try_run(image::SET_IMAGE_PLACE, &Args::new()), bad("index"));
    assert_eq!(world.try_run(image::SET_IMAGE_PLACE, &place(0).with("x", far(5))), bad("y"));
    assert_eq!(
        world.try_run(image::SET_IMAGE_PLACE, &place(0).with("x", far(5000)).with("y", far(0))),
        bad("x")
    );
    assert_eq!(
        world.try_run(image::SET_IMAGE_PLACE, &place(0).with("x", far(0)).with("y", word("0"))),
        bad("y")
    );
    // A picture that floats is as large as it says, however narrow its line is.
    world.run(
        image::INSERT_IMAGE,
        &Args::new()
            .with("src", word("/wide.png"))
            .with("width", far(600))
            .with("height", far(300))
            .with("x", far(-100))
            .with("y", far(0)),
    );
    let wide = pictures(&paint(&world.settle()[0]));
    let wide = wide.iter().find(|shown| shown.0 == "/wide.png").unwrap();
    assert_eq!((wide.1.width, wide.1.height), (pt(600), pt(300)));
    world.run(editing::DELETE_BACKWARD, &Args::new());
    // One that says only how far across is in its line.
    world.run(image::INSERT_IMAGE, &sized().with("src", word("/b.png")).with("x", far(5)));
    let pages = world.settle();
    assert_eq!(pieces(&pages[0], &geometry)[0].text.para.rows[0].line.width, plain.line.width.plus(pt(40)));
    // A picture that is one colour is a box of that colour: nothing is fetched for it.
    let green = Color(0x007A_51FF);
    world.caret(1, 0);
    world.run(
        image::INSERT_IMAGE,
        &sized().with("src", word("fill:007A51FF")).with("x", far(0)).with("y", far(0)),
    );
    let pages = world.settle();
    let found = pieces(&pages[0], &geometry);
    let list = paint(&pages[0]);
    assert_eq!(pictures(&list).len(), 2, "no third picture to fetch");
    let boxes = shades(&list, green);
    assert_eq!(boxes.len(), 1);
    assert_eq!(
        (boxes[0].x, boxes[0].y, boxes[0].width, boxes[0].height),
        (found[1].x, found[1].y, pt(40), pt(30))
    );
    // A bar of colour may be thinner than a line of text: it is as tall as it says.
    let thin = Args::new().with("width", far(100)).with("height", far(2)).with("src", word("fill:007A51FF"));
    world.run(image::INSERT_IMAGE, &thin.with("x", far(0)).with("y", far(40)));
    let bars = shades(&paint(&world.settle()[0]), green);
    assert!(bars.iter().any(|bar| (bar.width, bar.height) == (pt(100), pt(2))), "{bars:?}");
    // How far is no further than four thousand points; what is no number is refused.
    for (arg, value) in [("x", int(4000 * 64 + 1)), ("y", word("down"))] {
        let args = sized().with("src", word("/c.png")).with("x", far(1)).with("y", far(1)).with(arg, value);
        assert_eq!(world.try_run(image::INSERT_IMAGE, &args), Err(CommandError::BadArg(Arc::from(arg))));
    }
    // Stored further than that: brought back to as far as a picture may float.
    let key = |name: &str| ed_api::prop_key(&Name::new(name), false);
    let elems = world.doc().ids_between(world.block(1), 0, 1).unwrap();
    let changes = vec![(key(image::X), Some(int(i64::MAX))), (key(image::Y), Some(int(i64::MIN)))];
    let doc = world.doc().apply(&Op::SetPropsOn { elems, changes }).unwrap().0;
    let mut other = Paginator::new(Arc::clone(world.registry.layouts()), Policy::default(), sheet(260, 2000));
    other.set_resources(Resources::new().with(book()));
    other.update(&doc);
    assert!(other.run(usize::MAX));
    let far_boxes = shades(&paint(&other.pages()[0]), green);
    let corner = (found[1].x.plus(pt(4000)), Au(found[1].y.0 - pt(4000).0));
    assert!(far_boxes.iter().any(|far_box| (far_box.x, far_box.y) == corner), "{far_boxes:?}");
}

#[test]
fn on_a_sheet_that_starts_at_the_right_a_table_s_lines_stand_where_its_cells_do() {
    // One row of two columns, the first forty points wide, on a sheet that starts at the right.
    let geometry = Geometry {
        width: pt(260),
        height: pt(2000),
        top: pt(10),
        bottom: pt(10),
        start: pt(10),
        end: pt(10),
        rtl: true,
    };
    let mut world = World::new(sheet(260, 2000));
    world.write(&["before"]);
    world.table(0, 1, 2);
    world.name_cells();
    world.caret(1, 0);
    world.run(table::SET_COLUMN_WIDTH, &Args::new().with("width", int(i64::from(pt(40).0))));
    let green = Color(0xE2EF_DAFF);
    world.run(table::SET_CELL_FILL, &Args::new().with("value", int(i64::from(green.0))));
    let mut pages = Paginator::new(Arc::clone(world.registry.layouts()), Policy::default(), geometry);
    pages.set_resources(Resources::new().with(book()));
    pages.update(world.doc());
    assert!(pages.run(usize::MAX));
    let list = paint(&pages.pages()[0]);
    // The first column is at the right: its two lines stand forty points apart from the right edge of
    // the text, and the colour behind its cell lies between them.
    let (_, down) = ruled_both(&list);
    let mut stands: Vec<Au> = down.iter().map(|rule| rule.x.plus(rule.width)).collect();
    stands.sort();
    assert_eq!(stands, [pt(10), pt(210), pt(250)]);
    let behind = shades(&list, green);
    assert_eq!((behind[0].x, behind[0].width), (pt(210), pt(40)));
    // The first cell's text is set in that column.
    let first = lettered(&list).into_iter().find(|run| run.3 == "c1").unwrap();
    assert!(first.0 > pt(210) && first.0 < pt(250), "{:?}", first.0);
}

#[test]
fn the_text_of_a_page_starts_under_a_tall_head_and_the_foot_says_the_page_s_number() {
    // Margins of ten points: the head, thirty-six points from the top, would lie over the text.
    let mut world = World::new(sheet(260, 400));
    world.write(&[LATIN; 12]);
    let geometry = world.pages.geometry();
    let plain = world.settle();
    let first = pieces(&plain[0], &geometry)[0].y;
    assert_eq!(first, pt(10));
    world.run(document::ADD_PAGE_HEAD, &Args::new().with("text", word("Head of {pages} pages")));
    world.run(document::ADD_PAGE_FOOT, &Args::new().with("text", word("page {page} of {pages}")));
    // The sheet the pages are made on has room for both: the text starts six points under the head
    // and ends six points above the foot.
    let pages = world.settle();
    let made = world.pages.geometry();
    let line = pieces(&pages[0], &made)[0].text.para.rows[0].height;
    assert_eq!((made.top, made.bottom), (pt(36).plus(line).plus(pt(6)), pt(36).plus(line).plus(pt(6))));
    assert_eq!(pieces(&pages[0], &made)[0].y, made.top);
    assert!(pages.len() > plain.len(), "less room for text on each page");
    // Every page's foot says its own number and how many pages there are.
    let count = pages.len();
    for number in 0..count {
        let shown = world.pages.show(number).unwrap();
        let runs = lettered(&shown);
        let texts: Vec<&str> = runs.iter().rev().take(2).map(|run| run.3.as_str()).collect();
        assert_eq!(texts, [format!("page {} of {count}", number + 1), format!("Head of {count} pages")]);
        let foot = runs.last().unwrap();
        assert!(foot.1 > pt(400 - 36).minus(line) && foot.1 < pt(400 - 36), "page {number}");
    }
    // A page shows its head and its foot as soon as it is made, before the others are: they say
    // then how many pages there are so far.
    let mut early = Paginator::new(Arc::clone(world.registry.layouts()), Policy::default(), sheet(260, 400));
    early.set_resources(Resources::new().with(book()));
    early.update(world.doc());
    assert!(!early.run(1), "more pages to make");
    let made_so_far = early.pages().len();
    assert!(made_so_far < count);
    let runs = lettered(&early.show(0).unwrap());
    assert!(runs.iter().any(|run| run.3.starts_with("Head of ")), "{:?}", runs.last());
    // In the document's own text the same words are words.
    world.caret(0, 0);
    world.type_text("{page} ");
    world.settle();
    assert!(lettered(&world.pages.show(0).unwrap()).iter().any(|run| run.3.starts_with("{page} ")));
    // Without the foot the text ends at the sheet's own margin, and still starts under the head.
    world.run(document::REMOVE_PAGE_FOOT, &Args::new());
    world.settle();
    assert_eq!((world.pages.geometry().top, world.pages.geometry().bottom), (made.top, pt(10)));
    // A head that says how far it stands from the top stands there, and the text makes room for that.
    let head = document::story(world.doc(), true).unwrap().id();
    let edge = Op::SetAttr {
        op: id(9, 1),
        node: head,
        key: attr_key(&Name::new(document::STORY_EDGE)),
        value: Some(int(i64::from(pt(50).0))),
    };
    let doc = world.doc().apply(&edge).unwrap().0;
    let mut other = Paginator::new(Arc::clone(world.registry.layouts()), Policy::default(), sheet(260, 400));
    other.set_resources(Resources::new().with(book()));
    other.update(&doc);
    assert!(other.run(usize::MAX));
    assert_eq!(other.geometry().top, pt(50).plus(line).plus(pt(6)));
    let runs = lettered(&other.show(0).unwrap());
    let head_line = runs.last().unwrap();
    assert!(head_line.1 > pt(50) && head_line.1 < pt(50).plus(line), "{:?}", head_line.1);
    // Taken away, the sheet has its own margins again.
    world.run(document::REMOVE_PAGE_HEAD, &Args::new());
    world.settle();
    assert_eq!((world.pages.geometry().top, world.pages.geometry().bottom), (pt(10), pt(10)));
    // What stands at the head never takes more than two thirds of the sheet from the text.
    let mut small = World::new(sheet(260, 60));
    small.write(&["text"]);
    small.run(document::ADD_PAGE_HEAD, &Args::new().with("text", word("Head")));
    small.settle();
    assert_eq!(small.pages.geometry().top, pt(10), "asked for more than the sheet can give: not given");
}

/// A world whose document holds a table of two cells, the second holding a table of two cells itself.
fn with_a_table_in_a_cell(geometry: Geometry) -> World {
    let kind = |name: &str| kind_id(&Name::new(name));
    let grid = |at: u64, pos: NodePos| Op::InsertNode {
        id: id(1, at),
        kind: kind(table::NODE),
        shape: Shape::Grid { cell: kind(table::CELL), child: kind(paragraph::NODE) },
        pos,
    };
    let line = |at: u64, table: u64, axis: ed_model::Axis, after: Option<u64>| Op::InsertLine {
        axis,
        id: id(1, at),
        grid: id(1, table),
        after: after.map(|after| id(1, after)),
    };
    let cell = |table: u64, row: u64, col: u64| Op::Materialise {
        grid: id(1, table),
        row: id(1, row),
        col: id(1, col),
    };
    let (row, col) = (ed_model::Axis::Row, ed_model::Axis::Col);
    let mut doc = blank();
    // The outer table: one row (11), two columns (12, 13), after the document's first block.
    for op in [
        grid(10, NodePos::After(id(1, 2))),
        line(11, 10, row, None),
        line(12, 10, col, None),
        line(13, 10, col, Some(12)),
        cell(10, 11, 12),
        cell(10, 11, 13),
    ] {
        doc = doc.apply(&op).unwrap().0;
    }
    // The inner table, after the block of the outer table's second cell: one row (21), two columns.
    let second = ed_model::cell_child_id(id(1, 10), id(1, 11), id(1, 13));
    for op in [
        grid(20, NodePos::After(second)),
        line(21, 20, row, None),
        line(22, 20, col, None),
        line(23, 20, col, Some(22)),
        cell(20, 21, 22),
        cell(20, 21, 23),
    ] {
        doc = doc.apply(&op).unwrap().0;
    }
    let registry = registry();
    assert_eq!(registry.schema().problems(&doc), [], "a table may stand in a cell");
    let replica = Replica::new(ActorId::new(10), doc, 0, Arc::new(AllowAll));
    let editor = Editor::new(Arc::clone(&registry), replica, 1);
    let mut pages = Paginator::new(Arc::clone(registry.layouts()), Policy::default(), geometry);
    pages.set_resources(Resources::new().with(book()));
    World { registry, editor, pages }
}

#[test]
fn a_table_in_a_cell_is_written_in_and_laid_out_like_any_table() {
    let mut world = with_a_table_in_a_cell(sheet(260, 2000));
    // In reading order: the first block, the outer first cell, the outer second cell's own block, the
    // two cells of the table inside it.
    // two cells of the table inside it. The table already ended the document before anything was
    // done here: what is written into it gives it no paragraph after it — a change elsewhere is
    // not held to mending what it did not make.
    assert_eq!(world.texts().len(), 5);
    world.name_cells();
    assert_eq!(world.texts(), ["c0", "c1", "c2", "c3", "c4"]);
    let geometry = world.pages.geometry();
    let pages = world.settle();
    let found = pieces(&pages[0], &geometry);
    // The inner table is as wide as the cell it stands in, less the room at the cell's sides: its two
    // cells share that.
    let outer = pt(120);
    let inner = outer.minus(table::PAD.times(2));
    assert_eq!(found[2].x, pt(10).plus(outer).plus(table::PAD));
    assert_eq!(found[3].x, found[2].x.plus(table::PAD));
    assert_eq!(found[4].x, found[3].x.plus(Au(inner.0 / 2)));
    assert!(found[3].y > found[2].y && found[3].y == found[4].y);
    // Lines for both tables: three across and three down for each, the inner ones inside the outer cell.
    let (across, down) = ruled_both(&paint(&pages[0]));
    assert_eq!((across.len(), down.len()), (4, 6));
    // The tab key goes through the cells of the table the caret is in; past its last a row is made in it.
    world.caret(3, 0);
    world.run(editing::TAB, &Args::new());
    assert_eq!(world.kept(), (4, 0));
    world.run(editing::TAB, &Args::new());
    assert_eq!(world.texts().len(), 7, "a new row of two cells in the inner table");
    assert_eq!(world.head(), (5, 0));
    // A column added with the caret in the inner table is the inner table's.
    world.run(table::ADD_COLUMN, &Args::new());
    assert_eq!(world.texts().len(), 9);
    // The inner table is taken away alone.
    world.run(table::DELETE_TABLE, &Args::new());
    assert_eq!(world.texts(), ["c0", "c1", "c2"]);
    world.settle();
    // On a small sheet both tables go over pages, and nothing is set below a page's end.
    let mut small = with_a_table_in_a_cell(sheet(260, 100));
    small.caret(3, 0);
    small.type_text(&LATIN.repeat(2));
    small.caret(1, 0);
    small.type_text(&LATIN.repeat(2));
    let pages = small.settle();
    assert!(pages.len() > 2);
}

#[test]
fn a_field_of_dates_shows_its_date_in_the_order_and_from_the_side_it_says() {
    // The rule itself: year, month and day as digits in, the parts in the field's order out, the other
    // way round when written from the right; what is no such date as it is.
    let shown =
        |value: &str, format: Option<&str>, from_left: bool| field::date_text(value, format, from_left);
    assert_eq!(shown("2026-09-08", None, true), "08/09/2026");
    assert_eq!(shown("2026-09-08", None, false), "2026/09/08");
    assert_eq!(shown("2026-9-8", Some("mm/dd/yyyy"), true), "09/08/2026");
    assert_eq!(shown("2026-09-08", Some("mm/dd/yyyy"), false), "2026/08/09");
    assert_eq!(shown("1448-03-25T00:00:00Z", Some("yyyy-mm-dd"), true), "1448-03-25");
    assert_eq!(shown("1448-03-25", Some("yyyy-mm-dd"), false), "25-03-1448");
    assert_eq!(shown("2026-09-08", Some("whatever"), true), "08/09/2026");
    for odd in ["", "soon", "2026-09", "2026-09-08-01", "2026-xx-08", "-1-2-3"] {
        assert_eq!(shown(odd, None, true), odd, "{odd:?}");
    }
    // On the page: the field's box holds the date as the field writes it.
    let mut world = World::new(sheet(260, 2000));
    world.write(&["on "]);
    world.field(0, 3, "day", "Date", "date");
    let named = || Args::new().with("id", word("day"));
    world.run(field::SET_FIELD, &named().with("party", word("p")));
    let inside = |world: &mut World| {
        let list = paint(&world.settle()[0]);
        lettered(&list).into_iter().find(|run| !run.3.starts_with("on")).unwrap().3
    };
    world.run(field::SET_FIELD, &named().with("value", word("2026-09-08")));
    assert_eq!(inside(&mut world), "2026/09/08", "from the right, as a field that says nothing writes");
    world.run(field::SET_FIELD, &named().with("dir", word("ltr")));
    assert_eq!(inside(&mut world), "08/09/2026");
    world.run(field::SET_FIELD, &named().with("format", word("yyyy-mm-dd")));
    assert_eq!(inside(&mut world), "2026-09-08");
    world.run(field::SET_FIELD, &named().with("dir", word("rtl")));
    assert_eq!(inside(&mut world), "08-09-2026", "from the right when it says so");
    world.run(field::SET_FIELD, &named().with("format", AttrValue::Null).with("dir", AttrValue::Null));
    assert_eq!(inside(&mut world), "2026/09/08");
    let colours =
        |world: &mut World| boxes(&paint(&world.settle()[0])).iter().map(|found| found.0).collect::<Vec<_>>();
    assert_eq!(colours(&mut world), [field::FILLED], "a date filled in is a field filled in");
    // Each thing a field says is a property of the text this plugin owns.
    let owned = [
        field::FIELD,
        field::NAME,
        field::KIND,
        field::VALUE,
        field::PARTY,
        field::DATA,
        field::FORMAT,
        field::DIRECTION,
        field::SHOWN,
        field::REQUIRED,
        field::WIDTH,
        field::HEIGHT,
        field::X,
        field::Y,
    ];
    for name in owned {
        let found = world.registry.schema().prop(ed_api::prop_key(&Name::new(name), false));
        assert_eq!(found.map(|(_, owner)| owner.to_string()), Some(field::ID.to_owned()), "{name}");
    }
    // A field of text filled with the same shows it as it is.
    world.run(field::SET_FIELD, &named().with("type", word("text")));
    assert_eq!(inside(&mut world), "2026-09-08");
    // What is no order of a date, and no side.
    for (arg, value) in [("format", word("dd.mm.yyyy")), ("format", int(1)), ("dir", word("up"))] {
        let bad = Err(CommandError::BadArg(Arc::from(arg)));
        assert_eq!(world.try_run(field::SET_FIELD, &named().with(arg, value)), bad, "{arg}");
    }
}

#[test]
fn a_field_says_what_it_shows_and_whether_the_document_waits_for_it() {
    let mut world = World::new(sheet(400, 2000));
    world.write(&["on    "]);
    world.field(0, 3, "file", "Licence", "attachment");
    world.field(0, 5, "note", "Note", "text");
    world.field(0, 7, "sign", "Sign", "signature");
    let named = |id: &str| Args::new().with("id", word(id));
    let inside = |world: &mut World| {
        let list = paint(&world.settle()[0]);
        let texts = lettered(&list).into_iter().map(|run| run.3).filter(|text| !text.starts_with("on"));
        texts.collect::<Vec<_>>()
    };
    let waiting =
        |world: &World| field::waiting(world.doc()).iter().map(ToString::to_string).collect::<Vec<_>>();
    // A signature is waited for whatever it says; other fields only once they say so.
    assert_eq!(waiting(&world), ["sign"]);
    world.run(field::SET_FIELD, &named("note").with("required", AttrValue::Bool(true)));
    world.run(field::SET_FIELD, &named("file").with("required", AttrValue::Bool(true)));
    assert_eq!(waiting(&world), ["file", "note", "sign"], "in reading order");
    world.run(field::SET_FIELD, &named("note").with("required", AttrValue::Bool(false)));
    assert_eq!(waiting(&world), ["file", "sign"]);
    world.run(field::SET_FIELD, &named("note").with("required", AttrValue::Bool(true)));
    world.run(field::SET_FIELD, &named("note").with("required", AttrValue::Null));
    assert_eq!(waiting(&world), ["file", "sign"]);
    // Words to show are not shown while the field is empty: its name is.
    world.run(field::SET_FIELD, &named("file").with("shown", word("licence.pdf")));
    assert_eq!(inside(&mut world), ["Licence", "Note", "Sign"]);
    assert_eq!(waiting(&world), ["file", "sign"], "words to show fill nothing");
    // Filled, it shows them in place of what it was filled with — in its line, as the words
    // around it stand — and is waited for no longer.
    world.run(field::SET_FIELD, &named("file").with("value", word("b2a08be6")));
    let list = paint(&world.settle()[0]);
    assert!(
        lettered(&list).iter().any(|run| run.3.starts_with("on \u{2068}\u{a0}licence.pdf")),
        "{:?}",
        lettered(&list)
    );
    assert_eq!(inside(&mut world), ["Note", "Sign"]);
    assert_eq!(waiting(&world), ["sign"]);
    // Asked, the plugin tells all of it: what each field has, and nothing it has not.
    world.run(field::SET_FIELD, &named("file").with("data", word("{}")).with("x", int(640)));
    let told = |world: &World| {
        let all = world.registry.ask(&Name::new(field::FIELDS), world.doc(), &Args::new()).unwrap();
        all.into_iter().map(|field| field.said).collect::<Vec<_>>()
    };
    let yes = |yes: bool| AttrValue::Bool(yes);
    let file = Args::new()
        .with("id", word("file"))
        .with("name", word("Licence"))
        .with("type", word("attachment"))
        .with("value", word("b2a08be6"))
        .with("shown", word("licence.pdf"))
        .with("data", word("{}"))
        .with("required", yes(true))
        .with("filled", yes(true))
        .with("floats", yes(false))
        .with("said-height", int(1280));
    let note = Args::new()
        .with("id", word("note"))
        .with("name", word("Note"))
        .with("type", word("text"))
        .with("required", yes(false))
        .with("filled", yes(false))
        .with("floats", yes(false))
        .with("said-height", int(1280));
    assert_eq!(
        told(&world)[..2],
        [file.clone().with("flows", yes(true)), note],
        "a field that says how far across only does not float"
    );
    world.run(field::SET_FIELD, &named("file").with("y", int(0)));
    // One that floats also says how far across and down from its block's corner it is said to stand.
    // Floating, it is a box again: its words flow with no line.
    assert_eq!(told(&world)[0], file.with("floats", yes(true)).with("across", int(640)).with("down", int(0)));
    world.run(field::SET_FIELD, &named("file").with("x", AttrValue::Null).with("y", AttrValue::Null));
    world.run(field::SET_FIELD, &named("file").with("shown", word("")));
    let list = paint(&world.settle()[0]);
    assert!(
        lettered(&list).iter().any(|run| run.3.starts_with("on \u{2068}\u{a0}b2a08be6")),
        "{:?}",
        lettered(&list)
    );
    world.run(field::SET_FIELD, &named("sign").with("value", word("/files/sign.png")));
    assert_eq!(waiting(&world), Vec::<String>::new());
    // A field taken out is waited for no longer.
    world.run(field::SET_FIELD, &named("sign").with("value", word("")));
    world.run(field::REMOVE_FIELD, &named("sign"));
    assert_eq!(waiting(&world), Vec::<String>::new());
    // What is neither yes nor no, and words too long to show.
    let long = "x".repeat(257);
    for (arg, value) in [("required", word("yes")), ("required", int(1)), ("shown", word(&long))] {
        let bad = Err(CommandError::BadArg(Arc::from(arg)));
        assert_eq!(world.try_run(field::SET_FIELD, &named("note").with(arg, value)), bad, "{arg}");
    }
}

#[test]
fn the_layout_says_where_each_object_of_the_text_stands() {
    // Fields in their lines, one that floats, one in a block from the right, some on a later page:
    // where the layout says each stands is where its box is drawn.
    for rtl_sheet in [false, true] {
        let mut world = World::new(sheet(260, 150));
        if rtl_sheet {
            world.run(document::SET_PAGE, &Args::new().with(document::PAGE_DIRECTION, word("rtl")));
        }
        world.write(&["one two three", "four five", &LATIN.repeat(2), "six seven", "eight"]);
        world.field(4, 5, "last", "Last", "text");
        world.field(3, 4, "late", "Late", "date");
        // In the last lines of a block that goes over to the next page, and floating from that block.
        world.field(2, LATIN.len() * 2 - 10, "deep", "Deep", "text");
        world.field(1, 9, "end", "End", "text");
        world.field(1, 0, "start", "Start", "text");
        world.field(0, 4, "mid", "Mid", "text");
        let far = |points: i32| int(i64::from(pt(points).0));
        let floats =
            Args::new().with("id", word("over")).with("name", word("Over")).with("type", word("text"));
        world.caret(0, 9);
        world.run(field::INSERT_FIELD, &floats.with("x", far(30)).with("y", far(12)).with("width", far(40)));
        let hangs =
            Args::new().with("id", word("hangs")).with("name", word("Hangs")).with("type", word("text"));
        world.caret(2, 3);
        world.run(field::INSERT_FIELD, &hangs.with("x", far(100)).with("y", far(2)).with("width", far(30)));
        world.caret(1, 3);
        world.run(paragraph::SET_DIRECTION, &Args::new().with("value", word("rtl")));
        world.fill("mid", "filled");
        let pages = if rtl_sheet {
            world.pages.update(world.editor.view());
            assert!(world.pages.run(usize::MAX));
            world.pages.pages().to_vec()
        } else {
            world.settle()
        };
        let geometry = world.pages.geometry();
        assert_eq!(geometry.rtl, rtl_sheet);
        assert!(pages.len() > 1, "{}", pages.len());
        let painted: Vec<Vec<ed_display::Rect>> =
            pages.iter().map(|page| boxes(&paint(page)).into_iter().map(|found| found.1).collect()).collect();
        let fields = world.registry.ask(&Name::new(field::FIELDS), world.doc(), &Args::new()).unwrap();
        assert_eq!(fields.len(), 8);
        let mut stood: Vec<Vec<ed_display::Rect>> = vec![Vec::new(); pages.len()];
        for field in &fields {
            let (node, offset) = field.at.unwrap();
            let (page, rect) = world.pages.object(node, offset).unwrap();
            assert!(
                painted[page].contains(&rect),
                "{rtl_sheet} {field:?} at {rect:?} of {:?}",
                painted[page]
            );
            stood[page].push(rect);
            // Beside the object there is none.
            assert_eq!(world.pages.object(node, offset + 1), None, "{field:?}");
        }
        // Every box drawn is some field's, and no two fields stand in one place.
        for (page, drawn) in painted.iter().enumerate() {
            let mut said = stood[page].clone();
            let mut drawn = drawn.clone();
            let order = |rect: &ed_display::Rect| (rect.y, rect.x);
            said.sort_by_key(order);
            drawn.sort_by_key(order);
            assert_eq!(said, drawn, "page {page}");
        }
        assert!(stood.iter().filter(|page| !page.is_empty()).count() > 1, "fields on more than one page");
        // The one that floats is as large as it says, the others as the helper made them.
        let over = fields.iter().find(|field| field.said.str("id") == Ok("over")).unwrap();
        let (node, offset) = over.at.unwrap();
        let (page, rect) = world.pages.object(node, offset).unwrap();
        assert_eq!((page, rect.width, rect.height), (0, pt(40), pt(18)));
        // In a block on two pages: what floats stands once, with the block's first line; what is in
        // its last lines stands on the later page.
        let long = world.block(2);
        let on = world.pages.pages_of(long);
        assert_eq!(on.len(), 2, "{on:?}");
        let place =
            |id: &str| fields.iter().find(|field| field.said.str("id") == Ok(id)).unwrap().at.unwrap();
        let (hangs, deep) = (place("hangs"), place("deep"));
        assert_eq!((hangs.0, deep.0), (long, long));
        assert_eq!(world.pages.object(long, hangs.1).map(|found| found.0), Some(on.start));
        assert_eq!(ed_api::layout::object(&pages[on.start + 1], long, hangs.1), None);
        assert_eq!(world.pages.object(long, deep.1).map(|found| found.0), Some(on.start + 1));
        // A letter is no object, and a block without pages has none.
        assert_eq!(world.pages.object(world.block(0), 0), None);
        assert_eq!(world.pages.object(id(9, 9), 0), None);
    }
}

#[test]
fn a_party_seated_to_sign_fills_its_own_fields_and_nothing_else() {
    use ed_model::{Policy as _, Role};
    use ed_product_clm::{Seat, Seats, seat_allows, seat_known};
    // The contract as its writer left it: two parties' fields, one of nobody's, and some words.
    let mut world = World::new(sheet(400, 2000));
    world.write(&["on    ", "words"]);
    world.field(0, 3, "buyer", "Buyer", "signature");
    world.field(0, 5, "seller", "Seller", "text");
    world.field(0, 7, "free", "Free", "text");
    let named = |id: &str| Args::new().with("id", word(id));
    world.run(field::SET_FIELD, &named("buyer").with("party", word("4")));
    world.run(field::SET_FIELD, &named("seller").with("party", word("44")));
    let doc = world.doc().clone();
    let (writer, buyer, stranger) = (ActorId::new(10), ActorId::new(20), ActorId::new(30));
    let party = |name: &str| Seat::Party(Arc::from(name));
    let seats = Seats::new(Seat::Writer(Role::Reader))
        .with(writer, Seat::Writer(Role::Editor))
        .with(buyer, party("4"));
    let key = |name: &str| ed_api::prop_key(&Name::new(name), false);
    let on = |id: &str, changes: Vec<(ed_model::PropKey, Option<AttrValue>)>| {
        let (node, from, to) = field::find(&doc, id).unwrap();
        Op::SetPropsOn { elems: doc.ids_between(node, from, to).unwrap(), changes }
    };
    let value = |text: &str| vec![(key(field::VALUE), Some(word(text)))];
    // Its own field: filled, shown by other words, emptied again.
    assert!(seats.allows(buyer, &on("buyer", value("/files/sign.png")), &doc));
    let both = vec![(key(field::VALUE), Some(word("a"))), (key(field::SHOWN), Some(word("b")))];
    assert!(seats.allows(buyer, &on("buyer", both), &doc));
    assert!(seats.allows(
        buyer,
        &on("buyer", vec![(key(field::VALUE), None), (key(field::SHOWN), None)]),
        &doc
    ));
    // Not another party's field, nor nobody's; a party whose name only starts the same is another.
    assert!(!seats.allows(buyer, &on("seller", value("x")), &doc));
    assert!(!seats.allows(buyer, &on("free", value("x")), &doc));
    // Not its own field together with another's, nor with a letter beside it.
    let block = world.block(0);
    let wide = Op::SetPropsOn { elems: doc.ids_between(block, 2, 4).unwrap(), changes: value("x") };
    assert!(!seats.allows(buyer, &wide, &doc));
    let mut two = doc.ids_between(block, 3, 4).unwrap();
    for range in doc.ids_between(block, 5, 6).unwrap().iter() {
        two.insert(range);
    }
    assert!(!seats.allows(buyer, &Op::SetPropsOn { elems: two, changes: value("x") }, &doc));
    // Nothing about its field but what it is filled with: not who fills it, its name, its kind, its
    // box, or a look of the text.
    for name in [field::PARTY, field::NAME, field::KIND, field::FIELD, field::REQUIRED, field::DATA] {
        assert!(!seats.allows(buyer, &on("buyer", vec![(key(name), Some(word("44")))]), &doc), "{name}");
        let with_value = vec![(key(field::VALUE), Some(word("x"))), (key(name), None)];
        assert!(!seats.allows(buyer, &on("buyer", with_value), &doc), "{name}");
    }
    assert!(!seats.allows(buyer, &on("buyer", vec![(key(field::WIDTH), Some(int(640)))]), &doc));
    let bold = vec![(ed_api::prop_key(&Name::new(marks::BOLD), true), Some(AttrValue::Bool(true)))];
    assert!(!seats.allows(buyer, &on("buyer", bold), &doc));
    // What it is filled with is words of a sensible length, without signs that steer.
    assert!(!seats.allows(buyer, &on("buyer", vec![(key(field::VALUE), Some(int(1)))]), &doc));
    assert!(!seats.allows(buyer, &on("buyer", value(&"x".repeat(4097))), &doc));
    assert!(seats.allows(buyer, &on("buyer", value(&"x".repeat(4096))), &doc));
    assert!(!seats.allows(buyer, &on("buyer", value("a\u{7}b")), &doc));
    assert!(!seats.allows(
        buyer,
        &on("buyer", vec![(key(field::SHOWN), Some(word(&"x".repeat(257))))]),
        &doc
    ));
    // Characters the document does not have are not its fields.
    let mut unknown = ed_base::IdRangeSet::new();
    unknown.insert(ed_base::IdRange { actor: buyer, start: 500, end: 501 });
    assert!(!seats.allows(buyer, &Op::SetPropsOn { elems: unknown, changes: value("x") }, &doc));
    // No writing, no erasing, no blocks.
    let (node, from, to) = field::find(&doc, "buyer").unwrap();
    let erase = Op::Delete { op: id(20, 900), elems: doc.ids_between(node, from, to).unwrap() };
    assert!(!seats.allows(buyer, &erase, &doc));
    assert!(seats.allows(writer, &erase, &doc), "the writer may");
    // The others are as the rules say: the writer does anything, a stranger nothing.
    assert!(seats.allows(writer, &on("seller", vec![(key(field::PARTY), Some(word("4")))]), &doc));
    assert!(!seats.allows(stranger, &on("buyer", value("x")), &doc));
    // A party seated counts as a party even where the rules would let the actor write.
    let both_ways = Seats::new(Seat::Writer(Role::Owner)).with(buyer, party("4"));
    assert!(!both_ways.allows(buyer, &erase, &doc));
    assert!(both_ways.allows(stranger, &erase, &doc));
    // Seats by the names the application writes into passes.
    let seat = |name: &str| Seat::named(name);
    assert_eq!(seat("owner"), Some(Seat::Writer(Role::Owner)));
    assert_eq!(seat("editor"), Some(Seat::Writer(Role::Editor)));
    assert_eq!(seat("suggester"), Some(Seat::Writer(Role::Suggester)));
    assert_eq!(seat("reader"), Some(Seat::Writer(Role::Reader)));
    assert_eq!(seat("commenter"), Some(Seat::Commenter));
    // One seated to comment makes ranges that are comments, under their own name, and no other.
    {
        let doc = blank();
        let (me, other) = (ActorId::new(40), ActorId::new(41));
        let at = ed_model::Anchor::Start(id(1, 2));
        let range = |by: ActorId, kind: &str| Op::PutRange {
            id: ElemId::new(by, 5).unwrap(),
            kind: ed_api::range_kind(&Name::new(kind)),
            start: at,
            end: at,
            data: None,
        };
        assert!(Seat::Commenter.allows(me, &range(me, comment::RANGE), &doc));
        assert!(!Seat::Commenter.allows(me, &range(me, "lock"), &doc), "a range of another kind");
        assert!(!Seat::Commenter.allows(me, &range(other, comment::RANGE), &doc), "under another's name");
    }
    assert_eq!(seat("party:4"), Some(party("4")));
    assert_eq!(seat("party:a:b"), Some(party("a:b")));
    for no_seat in ["", "Owner", "party", "party:", "writer", " editor"] {
        assert_eq!(seat(no_seat), None, "{no_seat:?}");
        assert!(!seat_known(no_seat));
        assert!(!seat_allows(no_seat, writer, &erase, &doc), "{no_seat:?}");
    }
    assert!(seat_known("party:4") && seat_known("reader"));
    // Only the owner makes a contract out of another and takes one away.
    let keeps: Vec<&str> = ["owner", "editor", "suggester", "reader", "party:4", "king", ""]
        .into_iter()
        .filter(|name| ed_product_clm::seat_keeps(name))
        .collect();
    assert_eq!(keeps, ["owner"]);
    assert!(seat_allows("party:4", buyer, &on("buyer", value("x")), &doc));
    assert!(!seat_allows("party:44", buyer, &on("buyer", value("x")), &doc));
    assert!(seat_allows("editor", buyer, &erase, &doc) && seat_allows("owner", buyer, &erase, &doc));
    assert!(!seat_allows("reader", buyer, &erase, &doc) && !seat_allows("suggester", buyer, &erase, &doc));
    // What an editor is opened with for a seat: no name where the server has no door, and a name
    // that is no seat's allows nothing.
    let may = |name: &str, actor: ActorId, op: &Op| ed_product_clm::seated(name).allows(actor, op, &doc);
    assert!(may("", stranger, &erase) && may("owner", stranger, &erase) && may("editor", stranger, &erase));
    assert!(
        !may("reader", stranger, &erase) && !may("king", stranger, &erase) && !may("party:4", buyer, &erase)
    );
    assert!(
        may("party:4", buyer, &on("buyer", value("x"))) && !may("party:44", buyer, &on("buyer", value("x")))
    );
    // At the party's own editor: the command to fill works on its field and is refused elsewhere.
    let replica = Replica::new(buyer, doc.clone(), 0, Arc::new(seats));
    let mut editor = Editor::new(Arc::clone(&world.registry), replica, 1);
    let run = |editor: &mut Editor, name: &str, args: &Args| editor.run(&Name::new(name), args).map(|_| ());
    assert_eq!(
        run(&mut editor, field::SET_FIELD, &named("buyer").with("value", word("/files/s.png"))),
        Ok(())
    );
    assert_eq!(field::waiting(editor.view()), Vec::<Arc<str>>::new());
    let denied = Err(CommandError::Fail(Fail::Denied));
    assert_eq!(run(&mut editor, field::SET_FIELD, &named("seller").with("value", word("x"))), denied);
    assert_eq!(run(&mut editor, field::SET_FIELD, &named("buyer").with("party", word("44"))), denied);
    assert_eq!(run(&mut editor, field::REMOVE_FIELD, &named("buyer")), denied);
}

#[test]
fn text_being_composed_is_replaced_as_it_changes_and_undone_with_the_typing() {
    let mut world = World::new(sheet(400, 2000));
    world.write(&["ab"]);
    world.caret(0, 1);
    let put = |text: &str, replace: i64| Args::new().with("text", word(text)).with("replace", int(replace));
    let state = |world: &World| (world.texts().concat(), world.head().1);
    // A word spelt out: each change takes the place of what was composed so far.
    world.run(editing::INSERT_TEXT, &Args::new().with("text", word("k")));
    world.run(editing::INSERT_TEXT, &put("か", 1));
    assert_eq!(state(&world), ("aかb".to_owned(), 2));
    world.run(editing::INSERT_TEXT, &put("かん", 1));
    assert_eq!(state(&world), ("aかんb".to_owned(), 3));
    world.run(editing::INSERT_TEXT, &put("漢", 2));
    assert_eq!(state(&world), ("a漢b".to_owned(), 2));
    // A sign of two units is replaced whole, and is not cut in two.
    world.run(editing::INSERT_TEXT, &put("𝒳", 1));
    assert_eq!(state(&world), ("a𝒳b".to_owned(), 3));
    let bad = |name: &str| Err(CommandError::BadArg(Arc::from(name)));
    assert_eq!(world.try_run(editing::INSERT_TEXT, &put("x", 1)).map(|_| ()), bad("replace"));
    world.run(editing::INSERT_TEXT, &put("x", 2));
    assert_eq!(state(&world), ("axb".to_owned(), 2));
    // No more than stands before the caret in its block; none of it with text picked; a number of
    // units.
    assert_eq!(world.try_run(editing::INSERT_TEXT, &put("y", 3)).map(|_| ()), bad("replace"));
    for odd in [int(-1), int(1025), word("1"), AttrValue::Null] {
        let args = Args::new().with("text", word("y")).with("replace", odd.clone());
        assert_eq!(world.try_run(editing::INSERT_TEXT, &args).map(|_| ()), bad("replace"), "{odd:?}");
    }
    assert_eq!(world.try_run(editing::INSERT_TEXT, &put("a\u{7}", 1)).map(|_| ()), bad("text"));
    world.pick(0, 0, 2);
    assert_eq!(world.try_run(editing::INSERT_TEXT, &put("y", 1)).map(|_| ()), bad("replace"));
    assert_eq!(state(&world).0, "axb");
    // Nothing to replace is plain typing; no text takes what was composed away.
    world.caret(0, 2);
    world.run(editing::INSERT_TEXT, &put("y", 0));
    assert_eq!(state(&world), ("axyb".to_owned(), 3));
    world.run(editing::INSERT_TEXT, &put("", 2));
    assert_eq!(state(&world), ("ab".to_owned(), 1));
    assert_eq!(world.try_run(editing::INSERT_TEXT, &put("", 0)).map(|_| ()), bad("text"));
    // What takes the place of bold text is bold, though the letter before it is not.
    world.run(marks::TOGGLE_BOLD, &Args::new());
    world.run(editing::INSERT_TEXT, &Args::new().with("text", word("q")));
    world.run(editing::INSERT_TEXT, &put("QR", 1));
    assert_eq!(state(&world), ("aQRb".to_owned(), 3));
    let bold = |world: &World, at: u64| {
        let ids = world.doc().ids_between(world.block(0), at, at + 1).unwrap();
        let props = world.doc().char_props(ids.iter().next().unwrap());
        props[0].1.get(ed_api::prop_key(&Name::new(marks::BOLD), true)).cloned()
    };
    let yes = Some(AttrValue::Bool(true));
    assert_eq!(
        [bold(&world, 0), bold(&world, 1), bold(&world, 2), bold(&world, 3)],
        [None, yes.clone(), yes, None]
    );
    // Composing is typing: one step back takes away all that was typed and composed since the caret
    // was last put somewhere, and the next all before it.
    assert!(world.editor.undo().is_some());
    assert_eq!(state(&world).0, "axb");
    assert!(world.editor.undo().is_some());
    assert_eq!(state(&world).0, "ab");
    // In Arabic too, counted in the order it is written, not as it is seen.
    world.caret(0, 2);
    world.run(editing::INSERT_TEXT, &Args::new().with("text", word(" عق")));
    world.run(editing::INSERT_TEXT, &put("عقد", 2));
    assert_eq!(state(&world), ("ab عقد".to_owned(), 6));
}

#[test]
fn the_application_rewrites_adds_and_removes_blocks_by_their_names() {
    let mut world = World::new(sheet(400, 2000));
    world.write(&["The buyer pays  within ten days.", "second"]);
    // The first block: a bold word, a field in the middle, and the application's name for it.
    world.pick(0, 4, 9);
    world.run(marks::TOGGLE_BOLD, &Args::new());
    world.field(0, 15, "sum", "Sum", "text");
    world.caret(0, 0);
    world.run(paragraph::SET_REF, &Args::new().with("value", word("pay")));
    let text = |world: &World, block: usize| world.texts()[block].clone();
    assert_eq!(text(&world, 0), "The buyer pays \u{FFFC} within ten days.");
    let write = |name: &str, text: &str| Args::new().with("ref", word(name)).with("text", word(text));
    let bold = |world: &World, at: u64| {
        let ids = world.doc().ids_between(world.block(0), at, at + 1).unwrap();
        let props = world.doc().char_props(ids.iter().next().unwrap());
        props[0].1.get(ed_api::prop_key(&Name::new(marks::BOLD), true)).is_some()
    };
    // Only what differs is written anew: the field stays the field it was, the bold word stays bold,
    // and a caret after the changed words stays after them.
    world.caret(0, 16);
    let field_before = field::find(world.doc(), "sum").unwrap();
    world.run(paragraph::WRITE_BLOCK, &write("pay", "The buyer pays \u{FFFC} within thirty days."));
    assert_eq!(text(&world, 0), "The buyer pays \u{FFFC} within thirty days.");
    assert_eq!(field::find(world.doc(), "sum"), Some(field_before));
    assert_eq!((bold(&world, 4), bold(&world, 8), bold(&world, 10)), (true, true, false));
    assert_eq!(world.head(), (0, 16));
    // One step back gives the old words.
    assert!(world.editor.undo().is_some());
    assert_eq!(text(&world, 0), "The buyer pays \u{FFFC} within ten days.");
    // What takes the place of bold words is bold; what is put where nothing went is as its place.
    world.run(paragraph::WRITE_BLOCK, &write("pay", "The seller pays \u{FFFC} within ten days."));
    assert_eq!(text(&world, 0), "The seller pays \u{FFFC} within ten days.");
    assert!((4..10).all(|at| bold(&world, at)) && !bold(&world, 3) && !bold(&world, 11));
    world.run(paragraph::WRITE_BLOCK, &write("pay", "The seller pays \u{FFFC} within ten working days."));
    assert_eq!(text(&world, 0), "The seller pays \u{FFFC} within ten working days.");
    // The same words again change nothing.
    let same = write("pay", "The seller pays \u{FFFC} within ten working days.");
    assert_eq!(world.try_run(paragraph::WRITE_BLOCK, &same), Ok(Ran::NotApplicable));
    // Words that leave the field out take it away; a field cannot be written in where none was.
    let bad = |name: &str| Err(CommandError::BadArg(Arc::from(name)));
    let ran = |world: &mut World, name: &str, args: &Args| world.try_run(name, args).map(|_| ());
    assert_eq!(
        ran(&mut world, paragraph::WRITE_BLOCK, &write("pay", "A \u{FFFC} and \u{FFFC}.")),
        bad("text")
    );
    assert_eq!(ran(&mut world, paragraph::WRITE_BLOCK, &write("pay", "bell\u{7}")), bad("text"));
    assert_eq!(ran(&mut world, paragraph::WRITE_BLOCK, &write("nobody", "x")), bad("ref"));
    assert_eq!(ran(&mut world, paragraph::WRITE_BLOCK, &Args::new().with("ref", word("pay"))), bad("text"));
    world.run(paragraph::WRITE_BLOCK, &write("pay", "No field.\ttab\nline"));
    assert_eq!((text(&world, 0), field::find(world.doc(), "sum")), ("No field.\ttab\nline".to_owned(), None));
    world.run(paragraph::WRITE_BLOCK, &write("pay", ""));
    assert_eq!(text(&world, 0), "");
    world.run(paragraph::WRITE_BLOCK, &write("pay", "عقد 𝒳 جديد"));
    world.run(paragraph::WRITE_BLOCK, &write("pay", "عقد 𝒴 جديد"));
    assert_eq!(text(&world, 0), "عقد 𝒴 جديد");
    world.doc().check().unwrap();
    // A paragraph after a block, with words and a name of its own.
    let add = |after: &str| Args::new().with("after", word(after));
    world.run(paragraph::ADD_BLOCK, &add("pay").with("text", word("added")).with("ref", word("extra")));
    assert_eq!(world.texts(), ["عقد 𝒴 جديد", "added", "second"]);
    assert_eq!(paragraph::find(world.doc(), "extra"), Some(world.block(1)));
    world.run(paragraph::ADD_BLOCK, &add("extra"));
    assert_eq!(world.texts(), ["عقد 𝒴 جديد", "added", "", "second"]);
    // After a block nobody knows; under a name that is taken, or is no name; with words that steer.
    assert_eq!(ran(&mut world, paragraph::ADD_BLOCK, &add("nobody")), bad("after"));
    assert_eq!(ran(&mut world, paragraph::ADD_BLOCK, &add("pay").with("ref", word("extra"))), bad("ref"));
    assert_eq!(ran(&mut world, paragraph::ADD_BLOCK, &add("pay").with("ref", word(""))), bad("ref"));
    assert_eq!(
        ran(&mut world, paragraph::ADD_BLOCK, &add("pay").with("text", word("\u{FFFC}"))),
        bad("text")
    );
    assert_eq!(ran(&mut world, paragraph::ADD_BLOCK, &add("pay").with("text", int(1))), bad("text"));
    assert_eq!(world.texts().len(), 4);
    // A block taken away by its name; then nobody answers to the name.
    let named = |name: &str| Args::new().with("ref", word(name));
    world.run(paragraph::REMOVE_BLOCK, &named("extra"));
    assert_eq!(world.texts(), ["عقد 𝒴 جديد", "", "second"]);
    assert_eq!(ran(&mut world, paragraph::REMOVE_BLOCK, &named("extra")), bad("ref"));
    assert!(world.editor.undo().is_some());
    assert_eq!(world.texts(), ["عقد 𝒴 جديد", "added", "", "second"]);
    // In a cell of a table: the paragraph is added in the cell, after the block named.
    world.caret(3, 0);
    world.run(table::INSERT_TABLE, &Args::new().with("rows", int(1)).with("cols", int(2)));
    let cell = world.texts().len() - 2;
    world.caret(cell, 0);
    world.run(paragraph::SET_REF, &Args::new().with("value", word("cell")));
    world.run(paragraph::ADD_BLOCK, &add("cell").with("text", word("in the cell")));
    let (first, added) = (world.block(cell), world.block(cell + 1));
    assert_eq!(world.doc().text(added).as_deref(), Some("in the cell"));
    assert_eq!(world.doc().parent_of(added), world.doc().parent_of(first));
    world.doc().check().unwrap();
    world.settle();
    // With no block named, the new one comes last in the document — after a table too, and never
    // inside what is not shown.
    let count = world.texts().len();
    world.run(paragraph::ADD_BLOCK, &Args::new().with("text", word("at the end")).with("ref", word("tail")));
    assert_eq!(
        (world.texts().len(), world.texts().last().map(String::as_str)),
        (count + 1, Some("at the end"))
    );
    world.run(document::ADD_PAGE_HEAD, &Args::new().with("text", word("HEAD")));
    world.caret(count, 0);
    world.table(count, 1, 1);
    world.run(paragraph::ADD_BLOCK, &Args::new().with("text", word("after the table")));
    let texts = world.texts();
    assert_eq!(texts.last().map(String::as_str), Some("after the table"), "{texts:?}");
    let last = world.block(texts.len() - 1);
    assert_eq!(world.doc().parent_of(last), Some(world.doc().root().id()));
    world.doc().check().unwrap();
}

/// The texts of prose's pieces, tables in brackets, to see its shape at a glance.
fn shape_of(pieces: &[ed_api::inline::Piece]) -> String {
    let mut out = Vec::new();
    for piece in pieces {
        match piece {
            ed_api::inline::Piece::Text(passage) => {
                let label = passage.label.as_deref().map_or(String::new(), |label| format!("{label} "));
                let text: String = passage.text.iter().map(|stretch| &*stretch.text).collect();
                out.push(format!("{label}{text}"));
            }
            ed_api::inline::Piece::Grid(grid) => {
                let rows = grid.rows.iter().map(|row| {
                    let cells = row.cells.iter().map(|cell| {
                        format!("{}+{}x{}:{}", cell.col, cell.cols, cell.rows, shape_of(&cell.pieces))
                    });
                    cells.collect::<Vec<_>>().join(",")
                });
                out.push(format!("[{}]", rows.collect::<Vec<_>>().join(" / ")));
            }
        }
    }
    out.join("|")
}

#[test]
fn the_document_is_read_as_prose_for_a_file_of_text() {
    use ed_api::inline::{Align, GridLines, Piece as Part, Shown, Stand};
    let geometry = sheet(260, 2000);
    let mut world = World::new(geometry);
    world.write(&["Title", "عقد قصير", "one", "two", "Name: ", "after"]);
    world.caret(0, 0);
    world.run(heading::SET_HEADING, &Args::new().with("level", int(1)));
    world.pick(1, 0, 3);
    world.run(marks::TOGGLE_BOLD, &Args::new());
    world.list(2, list::DECIMAL);
    world.list(3, list::DECIMAL);
    world.caret(3, 0);
    world.run(list::INDENT_LIST, &Args::new());
    world.field(4, 6, "who", "Name", "text");
    world.fill("who", "Ali");
    let last = world.texts().len() - 1;
    world.pick(last, 0, 2);
    world.run(marks::SET_COLOR, &Args::new().with("value", int(0x0000_00FF)));
    world.pick(last, 3, 4);
    world.run(marks::SET_LINK, &Args::new().with("value", word("https://example.com/terms")));
    world.pick(last, 4, 5);
    world.run(marks::SET_LINK, &Args::new().with("value", word("https://example.com/other")));
    world.table(4, 2, 3);
    world.name_cells();
    // The first two cells of the first row become one; the last cell gets a colour and stands low.
    world.across((5, 0), (6, 0));
    world.run(table::MERGE_CELLS, &Args::new());
    let cells = world.texts().len();
    world.caret(cells - 2, 0);
    world.run(table::SET_CELL_FILL, &Args::new().with("value", int(0x00FF_00FF)));
    world.run(table::SET_CELL_ALIGN, &Args::new().with("value", word(table::BOTTOM)));
    world.run(table::SET_COLUMN_WIDTH, &Args::new().with("width", int(i64::from(pt(40).0))));
    world.run(document::ADD_PAGE_HEAD, &Args::new().with("text", word("Head {page}")));
    world.run(
        document::SET_FOOTER,
        &Args::new().with("text", word("p {page}/{pages}")).with("align", word("end")),
    );
    let prose = world.registry.prose(world.doc(), geometry);
    assert_eq!(prose.sheet, geometry);
    // Every block and the table, in reading order; the cell another lies over is not there, and what
    // stands at the head of pages is no part of the text.
    assert_eq!(
        shape_of(&prose.body),
        "Title|عقد قصير|1. one|1. two|Name: \u{FFFC}|[0+2x1:c5|c6,2+1x1:c7 / 0+1x1:c8,1+1x1:c9,2+1x1:c10]|after"
    );
    let Part::Text(title) = &prose.body[0] else { panic!() };
    assert!(title.look.bold && title.look.size > pt(12), "{:?}", title.look);
    assert!(title.block.rules.keep.with_next, "a heading stays with what follows");
    // It is a title of its level; plain blocks are none.
    assert_eq!(title.title, Some(1));
    assert_eq!((title.rtl, title.room), (false, pt(240)));
    // Arabic starts at the right without saying so; its bold letters are a stretch of their own.
    let Part::Text(arabic) = &prose.body[1] else { panic!() };
    assert!(arabic.rtl);
    let looks: Vec<(&str, bool)> = arabic.text.iter().map(|s| (&*s.text, s.look.bold)).collect();
    assert_eq!(looks, [("عقد", true), (" قصير", false)]);
    // Text that says something about its look which changes nothing — black, on black — is one
    // stretch with what stands beside it.
    let Part::Text(last) = prose.body.last().unwrap() else { panic!() };
    assert_eq!(last.text.len(), 3, "{:?}", last.text);
    // Text that leads somewhere says where — two places side by side are two stretches — and the
    // rest leads nowhere.
    let leads: Vec<(&str, Option<&str>)> = last.text.iter().map(|s| (&*s.text, s.link.as_deref())).collect();
    let (terms, other) = ("https://example.com/terms", "https://example.com/other");
    assert_eq!(leads, [("aft", None), ("e", Some(terms)), ("r", Some(other))]);
    // What is stored as an address and is none — put there by another program — leads nowhere.
    let block = world.block(world.texts().len() - 1);
    let elems = world.doc().ids_between(block, 0, 3).unwrap();
    let leads_to = ed_api::prop_key(&Name::new(marks::LINK), true);
    let script = Op::SetPropsOn { elems, changes: vec![(leads_to, Some(word("javascript:alert(1)")))] };
    let unsafe_doc = world.doc().apply(&script).unwrap().0;
    let read = world.registry.prose(&unsafe_doc, geometry);
    let Part::Text(last) = read.body.last().unwrap() else { panic!() };
    assert_eq!(last.text.first().map(|s| (&*s.text, s.link.clone())), Some(("aft", None)));
    assert_eq!(arabic.title, None);
    // List items are further in by a step for each level, and labelled as on the pages.
    let (Part::Text(one), Part::Text(two)) = (&prose.body[2], &prose.body[3]) else { panic!() };
    assert_eq!((one.block.indent_start, two.block.indent_start), (list::STEP, list::STEP.times(2)));
    assert_eq!(one.label.as_deref().map(str::to_owned), Some(world.labels()[2].clone()));
    // A field is an object in its line that shows its value.
    let Part::Text(named) = &prose.body[4] else { panic!() };
    let object = named.text[1].look.object.as_ref().unwrap();
    assert!(
        matches!(&object.shown, Shown::Boxed { text, fill, .. } if &**text == "Ali" && *fill == field::FILLED)
    );
    // The table: its columns as wide as on the pages, its lines, its cells with what they say.
    let Part::Grid(grid) = &prose.body[5] else { panic!() };
    assert_eq!(grid.columns, [pt(100), pt(100), pt(40)]);
    assert_eq!((grid.lines, grid.rtl, grid.pad), (GridLines::All, false, table::PAD));
    let low = &grid.rows[1].cells[2];
    assert_eq!((low.fill, low.stand), (Some(Color(0x00FF_00FF)), Stand::Bottom));
    assert_eq!(grid.rows[0].cells[0].stand, Stand::Top);
    let Part::Text(inside) = &low.pieces[0] else { panic!() };
    assert_eq!(inside.room, pt(40).minus(table::PAD.times(2)), "a cell's text has the cell less its sides");
    let Part::Text(wide) = &grid.rows[0].cells[0].pieces[0] else { panic!() };
    assert_eq!(wide.room, pt(200).minus(table::PAD.times(2)));
    // What stands at the head: the blocks, as far from the edge as they are drawn. At the foot: the
    // line, at the end where it was put, in the middle of its margin.
    let head = prose.head.as_ref().unwrap();
    assert_eq!((head.edge, shape_of(&head.pieces)), (document::EDGE, "Head {page}".to_owned()));
    let foot = prose.foot.as_ref().unwrap();
    assert_eq!(shape_of(&foot.pieces), "p {page}/{pages}");
    let Part::Text(line) = &foot.pieces[0] else { panic!() };
    assert_eq!((line.block.align, line.look.size, foot.edge), (Align::End, pt(10), Au::ZERO));
    // On a sheet that starts at the right so does the table; with other lines it says so; a block
    // that says its side keeps it.
    world.run(document::SET_PAGE, &Args::new().with(document::PAGE_DIRECTION, word("rtl")));
    world.caret(5, 0);
    world.run(table::SET_TABLE_LINES, &Args::new().with("value", word(table::LINES_BETWEEN)));
    world.caret(0, 0);
    world.run(paragraph::SET_DIRECTION, &Args::new().with("value", word("rtl")));
    world.caret(1, 0);
    world.run(paragraph::SET_DIRECTION, &Args::new().with("value", word("ltr")));
    // Blocks at the head that say how far they stand from the edge stand there.
    let head = document::story(world.doc(), true).unwrap().id();
    let edge = Op::SetAttr {
        op: id(9, 1),
        node: head,
        key: attr_key(&Name::new(document::STORY_EDGE)),
        value: Some(int(i64::from(pt(50).0))),
    };
    let moved = world.doc().apply(&edge).unwrap().0;
    assert_eq!(world.registry.prose(&moved, geometry).head.unwrap().edge, pt(50));
    world.run(document::REMOVE_PAGE_HEAD, &Args::new());
    let prose = world.registry.prose(world.doc(), geometry);
    assert!(prose.sheet.rtl && prose.head.is_none() && prose.foot.is_some());
    let (Part::Text(title), Part::Grid(grid)) = (&prose.body[0], &prose.body[5]) else { panic!() };
    assert!(title.rtl && grid.rtl);
    // A title of another level says that level.
    world.caret(0, 0);
    world.run(heading::SET_HEADING, &Args::new().with("level", int(3)));
    let Part::Text(deeper) = &world.registry.prose(world.doc(), geometry).body[0] else { panic!() };
    assert_eq!(deeper.title, Some(3));
    let Part::Text(arabic) = &prose.body[1] else { panic!() };
    assert!(!arabic.rtl, "Arabic in a block that says the left starts at the left");
    assert_eq!(grid.lines, GridLines::Between);
    // The line at the foot reads as its words do and stands where it was put on the sheet: Latin
    // words at the end of a sheet from the right are at their own start.
    let Part::Text(line) = &prose.foot.as_ref().unwrap().pieces[0] else { panic!() };
    assert_eq!((line.rtl, line.block.align), (false, Align::Start));
    // Arabic words read from the right on that sheet and keep the side they were given; a line of
    // numbers alone reads as the sheet does.
    let foot = |world: &World| {
        let prose = world.registry.prose(world.doc(), geometry);
        let Part::Text(line) = &prose.foot.unwrap().pieces[0] else { panic!() };
        (line.rtl, line.block.align)
    };
    world.run(
        document::SET_FOOTER,
        &Args::new().with("text", word("صفحة {page} من {pages}")).with("align", word("end")),
    );
    assert_eq!(foot(&world), (true, Align::End));
    world.run(
        document::SET_FOOTER,
        &Args::new().with("text", word("{page} / {pages}")).with("align", word("start")),
    );
    assert_eq!(foot(&world), (true, Align::Start));
    world.run(document::SET_PAGE, &Args::new().with(document::PAGE_DIRECTION, word("ltr")));
    world.run(
        document::SET_FOOTER,
        &Args::new().with("text", word("صفحة {page}")).with("align", word("start")),
    );
    assert_eq!(
        foot(&world),
        (true, Align::End),
        "Arabic at the left of a sheet from the left is at its own end"
    );
}

impl World {
    /// For each letter of a block, whether it says a look.
    fn marked(&self, block: usize, name: &str) -> String {
        let doc = self.doc();
        let node = self.block(block);
        let key = ed_api::prop_key(&Name::new(name), true);
        let ids = doc.ids_between(node, 0, doc.text_len(node).unwrap()).unwrap();
        let mut out = String::new();
        for range in ids.iter() {
            for (part, props) in doc.char_props(range) {
                let sign = if props.get(key) == Some(&AttrValue::Bool(true)) { 'x' } else { '-' };
                out.extend(std::iter::repeat_n(sign, (part.end - part.start) as usize));
            }
        }
        out
    }

    /// Type letter by letter, as keys do.
    fn keys(&mut self, text: &str) {
        for letter in text.chars() {
            self.type_text(&letter.to_string());
        }
    }
}

#[test]
fn a_table_that_ends_the_document_has_a_paragraph_after_it_to_write_on_in() {
    let mut world = World::new(sheet(400, 2000));
    world.write(&["one"]);
    world.table(0, 1, 2);
    // The table was made at the end: a block follows its two cells.
    assert_eq!(world.texts(), ["one", "", "", ""]);
    let last = world.doc().node(world.block(3)).unwrap();
    assert_eq!(last.kind(), kind_id(&Name::new(paragraph::NODE)));
    assert_eq!(world.doc().parent_of(last.id()), Some(world.doc().root().id()), "after the table, not in it");
    // Erased, it is there again with the next change; with text after the table there is no other.
    world.caret(3, 0);
    world.run(editing::DELETE_BACKWARD, &Args::new());
    world.caret(1, 0);
    world.type_text("a");
    assert_eq!(world.texts().len(), 4);
    world.caret(3, 0);
    world.type_text("end");
    world.caret(1, 0);
    world.type_text("b");
    assert_eq!(world.texts(), ["one", "ba", "", "end"]);
    // One step back takes the table and its paragraph together.
    let mut fresh = World::new(sheet(400, 2000));
    fresh.write(&["one"]);
    fresh.table(0, 1, 2);
    fresh.editor.undo().unwrap();
    assert_eq!(fresh.texts(), ["one"]);
    // A table inside a cell needs none: the cell's own blocks go on after it or the row does.
    let mut nested = World::new(sheet(400, 2000));
    nested.write(&["one", "two"]);
    nested.table(0, 1, 1);
    assert_eq!(nested.texts(), ["one", "", "two"]);
}

#[test]
fn a_note_is_a_number_in_the_text_and_its_words_at_the_document_s_end() {
    use ed_product_clm::note;
    let mut world = World::new(sheet(400, 2000));
    world.write(&["first words", "second"]);
    let number = |world: &World, block: usize, at: u64| {
        let key = ed_api::prop_key(&Name::new(note::NUMBER), false);
        let ids = world.doc().ids_between(world.block(block), at, at.saturating_add(1)).unwrap();
        let range = ids.iter().next().unwrap();
        world.doc().char_props(range).first().and_then(|(_, props)| props.get(key).cloned())
    };
    let notes = |world: &World| -> Vec<(i64, String)> {
        let told = world.registry.ask(&Name::new(note::NOTES), world.doc(), &Args::new()).unwrap();
        told.iter()
            .map(|told| match (told.said.get("number"), told.said.get("text")) {
                (Some(AttrValue::Int(number)), Some(AttrValue::Str(text))) => (*number, text.to_string()),
                other => panic!("{other:?}"),
            })
            .collect()
    };
    // Said with its words, it is a sign after the caret's place and a paragraph at the end; the
    // caret writes on in the text.
    world.caret(0, 5);
    world.run(note::INSERT_NOTE, &Args::new().with("text", word("about first")));
    assert_eq!(world.texts(), ["first\u{FFFC} words", "second", "about first"]);
    assert_eq!((world.head(), number(&world, 0, 5)), ((0, 6), Some(int(1))));
    assert_eq!(world.labels(), ["", "", "1"]);
    // Said without words, the caret goes into its paragraph to write them.
    world.caret(1, 6);
    world.run(note::INSERT_NOTE, &Args::new());
    assert_eq!(world.head(), (3, 0));
    world.type_text("about second");
    assert_eq!(notes(&world), [(1, "about first".to_owned()), (2, "about second".to_owned())]);
    // One put in before them is the first: the numbers count as the text reads, and the
    // paragraphs stand in that order.
    world.caret(0, 0);
    world.run(note::INSERT_NOTE, &Args::new().with("text", word("zero")));
    assert_eq!(world.texts()[2..], ["zero", "about first", "about second"]);
    assert_eq!(
        (number(&world, 0, 0), number(&world, 0, 6), number(&world, 1, 6)),
        (Some(int(1)), Some(int(2)), Some(int(3)))
    );
    assert_eq!(world.labels(), ["", "", "1", "2", "3"]);
    // A note's words may be several paragraphs: the number stands before the first.
    world.caret(3, 5);
    world.run(editing::SPLIT_BLOCK, &Args::new());
    assert_eq!(world.texts()[2..], ["zero", "about", " first", "about second"]);
    assert_eq!(world.labels()[2..], ["1", "2", "", "3"]);
    assert_eq!(notes(&world)[1], (2, "about\n first".to_owned()));
    // No note in a note.
    assert_eq!(world.try_run(note::INSERT_NOTE, &Args::new()), Ok(Ran::NotApplicable));
    // The sign erased, the note's paragraphs go with it and the others count on from one.
    world.caret(0, 7);
    world.run(editing::DELETE_BACKWARD, &Args::new());
    assert_eq!(world.texts(), ["\u{FFFC}first words", "second\u{FFFC}", "zero", "about second"]);
    assert_eq!((number(&world, 0, 0), number(&world, 1, 6)), (Some(int(1)), Some(int(2))));
    world.editor.undo().unwrap();
    assert_eq!(world.texts()[2..], ["zero", "about", " first", "about second"]);
    assert_eq!(world.labels()[2..], ["1", "2", "", "3"]);
    // Taken away from inside its paragraph, by its name, or with the caret after its sign.
    world.caret(5, 2);
    world.run(note::REMOVE_NOTE, &Args::new());
    assert_eq!(world.texts(), ["\u{FFFC}first\u{FFFC} words", "second", "zero", "about", " first"]);
    world.caret(0, 1);
    world.run(note::REMOVE_NOTE, &Args::new());
    assert_eq!(world.texts(), ["first\u{FFFC} words", "second", "about", " first"]);
    assert_eq!((number(&world, 0, 5), world.labels()[2].clone()), (Some(int(1)), "1".to_owned()));
    world.caret(1, 0);
    assert_eq!(world.try_run(note::REMOVE_NOTE, &Args::new()), Ok(Ran::NotApplicable));
    let bad = Args::new().with("text", word("a\nb"));
    assert_eq!(world.try_run(note::INSERT_NOTE, &bad), Err(CommandError::BadArg(Arc::from("text"))));
    // A paragraph of a note whose sign is gone is no one's: a note's last paragraph erased leaves
    // the note an empty one.
    world.doc().check().unwrap();
    let pages = world.settle();
    // The sign is drawn small above the line: its number is among what the page shows.
    let shown = lettered(&paint(&pages[0]));
    // — once in the text, once before the note's words.
    let ones = shown.iter().filter(|run| run.3 == "1").count();
    assert_eq!(ones, 2, "{:?}", shown.iter().map(|run| &run.3).collect::<Vec<_>>());
}

#[test]
fn notes_stand_at_the_foot_of_the_page_their_number_is_on_where_the_document_says_so() {
    use ed_product_clm::note;
    // Pages of a few lines: the text runs over several, and each note's number is on one of them.
    let mut world = World::new(sheet(300, 160));
    let long = format!("{LATIN} {LATIN}");
    world.write(&[long.as_str(), long.as_str(), "last words"]);
    world.caret(0, 10);
    world.run(note::INSERT_NOTE, &Args::new().with("text", word("about the first")));
    world.caret(2, 4);
    world.run(note::INSERT_NOTE, &Args::new().with("text", word("about the last")));
    // Where each line of words stands: (page, text of the block it belongs to is not known here)
    // — so the notes are found by what the pages hold outside their flow.
    let at_feet =
        |world: &mut World| -> Vec<usize> { world.settle().iter().map(|page| page.notes.len()).collect() };
    let pages = |world: &mut World| world.settle().len();
    // At the document's end, as they are until it says otherwise: no page has any at its foot.
    let before = pages(&mut world);
    assert!(before >= 2, "{before}");
    assert!(at_feet(&mut world).iter().all(|count| *count == 0));
    world.run(note::SET_NOTES_PLACE, &Args::new().with("value", word(note::FOOT)));
    assert_eq!(
        world.try_run(note::SET_NOTES_PLACE, &Args::new().with("value", word(note::FOOT))),
        Ok(Ran::NotApplicable)
    );
    // Read as prose for a Word file, each note is set at the foot: its sign stands for it in the
    // text, and its words are pieces of the body said to be its own.
    let footnotes = |world: &World| {
        let prose = world.registry.prose(world.doc(), world.pages.geometry());
        let passages = |at: &usize| match prose.body.get(*at) {
            Some(ed_api::inline::Piece::Text(passage)) => passage.text.iter().map(|run| &*run.text).collect(),
            _ => String::new(),
        };
        let signs: Vec<usize> = prose
            .body
            .iter()
            .filter_map(
                |piece| if let ed_api::inline::Piece::Text(passage) = piece { Some(passage) } else { None },
            )
            .flat_map(|passage| passage.text.iter().filter_map(|run| run.foot))
            .collect();
        let words: Vec<String> = prose.footnotes.iter().map(|at| at.iter().map(passages).collect()).collect();
        (signs, words)
    };
    assert_eq!(
        footnotes(&world),
        (vec![0, 1], vec!["about the first".to_owned(), "about the last".to_owned()])
    );
    let feet = at_feet(&mut world);
    // The first note is under the first page; the last under the page the last words are on.
    assert_eq!(feet.first(), Some(&1), "{feet:?}");
    assert_eq!(feet.iter().sum::<usize>(), 2, "{feet:?}");
    assert_eq!(feet.iter().rposition(|count| *count == 1), Some(feet.len() - 1), "{feet:?}");
    // A note stands at the very foot of its page's text, under a short line, and no text of the
    // page is drawn over it.
    let geometry = world.pages.geometry();
    let page = world.settle()[0].clone();
    let note_top = page.notes[0].y;
    let note_foot = note_top.plus(page.notes[0].fragment.size.block);
    assert_eq!(note_foot, geometry.height.minus(geometry.bottom));
    assert!(geometry.top.plus(page.body.size.block) <= note_top, "the text ends above the note");
    let list = paint(&page);
    let line = list.items.iter().any(|item| matches!(item, Item::Fill { rect, .. } if rect.y < note_top && rect.y > note_top.minus(pt(8)) && rect.height < pt(1)));
    assert!(line, "a short line over the notes");
    // Its words are written in where they stand: a click there puts the caret in the note.
    let found = ed_layout::hit(&page, page.notes[0].x.plus(pt(40)), note_top.plus(pt(5))).unwrap();
    assert_eq!(world.doc().text(found.node).unwrap(), "about the first");
    // Every letter of the document is on some page, as before.
    let letters = |world: &mut World| -> usize {
        let count = |list: &List| -> usize {
            list.items
                .iter()
                .map(|item| if let Item::Glyphs { glyphs, .. } = item { glyphs.len() } else { 0 })
                .sum()
        };
        world.drawn().iter().map(count).sum()
    };
    let at_foot = letters(&mut world);
    // Words written into a note are seen at once, where the note stands.
    world.caret(
        text_blocks(world.doc())
            .iter()
            .position(|block| world.doc().text(*block).unwrap() == "about the first")
            .unwrap(),
        0,
    );
    world.type_text("More ");
    assert_eq!(letters(&mut world), at_foot + 5);
    assert_eq!(at_feet(&mut world).first(), Some(&1));
    world.editor.undo().unwrap();
    // Said nothing again, they are at the document's end, and the same letters are drawn.
    world.run(note::SET_NOTES_PLACE, &Args::new());
    assert!(at_feet(&mut world).iter().all(|count| *count == 0));
    assert_eq!(footnotes(&world), (vec![], vec![]));
    assert_eq!(letters(&mut world), at_foot);
    let wrong = Args::new().with("value", word("side"));
    assert_eq!(world.try_run(note::SET_NOTES_PLACE, &wrong), Err(CommandError::BadArg(Arc::from("value"))));
    world.doc().check().unwrap();
}

#[test]
fn notes_brought_with_what_is_pasted_are_notes_with_their_words() {
    use ed_product_clm::note;
    let mut world = World::new(sheet(400, 4000));
    world.write(&["before", "after"]);
    world.caret(0, 6);
    // Three blocks, the first and the last with a note each among their words.
    let content = brought(&[
        ("n", int(3)),
        ("0.n", int(3)),
        ("0.0.text", word("one")),
        ("0.1.object", word("insert-note?text=s:first note")),
        ("0.2.text", word(" on")),
        ("1.n", int(1)),
        ("1.0.text", word("two")),
        ("2.n", int(2)),
        ("2.0.text", word("three")),
        ("2.1.object", word("insert-note?text=s:second %26 last")),
    ]);
    world.run(paste::PASTE, &content);
    assert_eq!(
        world.texts(),
        ["beforeone\u{FFFC} on", "two", "three\u{FFFC}", "after", "first note", "second & last"]
    );
    let told = world.registry.ask(&Name::new(note::NOTES), world.doc(), &Args::new()).unwrap();
    let numbers: Vec<_> = told.iter().map(|told| told.said.get("number").cloned()).collect();
    assert_eq!(numbers, [Some(int(1)), Some(int(2))]);
    world.doc().check().unwrap();
    // One step back takes all of it.
    world.editor.undo().unwrap();
    assert_eq!(world.texts(), ["before", "after"]);
    // With a table between the two blocks that hold them.
    let around = brought(&[
        ("n", int(3)),
        ("0.n", int(2)),
        ("0.0.text", word("one")),
        ("0.1.object", word("insert-note?text=s:first note")),
        ("1.kind", word("table")),
        ("1.rows", int(1)),
        ("1.cols", int(1)),
        ("1.0.0.n", int(1)),
        ("1.0.0.0.n", int(1)),
        ("1.0.0.0.0.text", word("cell")),
        ("2.n", int(2)),
        ("2.0.text", word("three")),
        ("2.1.object", word("insert-note?text=s:last note")),
    ]);
    world.run(paste::PASTE, &around);
    assert_eq!(
        world.texts(),
        ["beforeone\u{FFFC}", "cell", "three\u{FFFC}", "after", "first note", "last note"]
    );
    world.doc().check().unwrap();
    world.editor.undo().unwrap();
    // The same into a document with nothing in it: the notes stay last, the text before them.
    let mut empty = World::new(sheet(400, 4000));
    empty.caret(0, 0);
    let ran = empty.try_run(paste::PASTE, &around);
    assert!(matches!(ran, Ok(Ran::Sent(_))), "{ran:?}");
    assert_eq!(empty.texts(), ["one\u{FFFC}", "cell", "three\u{FFFC}", "first note", "last note"]);
    empty.doc().check().unwrap();
    // Brought into the last block of a document too, and into a cell of a table.
    world.caret(1, 5);
    world.run(paste::PASTE, &content);
    assert_eq!(world.texts()[world.texts().len() - 2..], ["first note", "second & last"]);
    world.editor.undo().unwrap();
    world.table(0, 1, 1);
    world.caret(1, 0);
    world.run(paste::PASTE, &content);
    assert_eq!(world.texts()[world.texts().len() - 2..], ["first note", "second & last"]);
    world.doc().check().unwrap();
}

#[test]
fn a_letter_typed_in_a_long_document_makes_one_page_again() {
    let mut world = World::new(sheet(400, 300));
    let texts: Vec<String> = (0..400).map(|at| format!("{at} {LATIN}")).collect();
    let refs: Vec<&str> = texts.iter().map(String::as_str).collect();
    world.write(&refs);
    for block in (0..400).rev().step_by(40) {
        world.table(block, 2, 2);
    }
    let pages = world.settle().len();
    assert!(pages > 40);
    let before = world.pages.stats();
    let middle = world.texts().len() / 2;
    world.caret(middle, 3);
    world.type_text("x");
    assert_eq!(world.settle().len(), pages);
    let after = world.pages.stats();
    assert!(after.pages - before.pages <= 2, "pages made again: {}", after.pages - before.pages);
}

#[test]
fn signs_typed_around_words_give_them_a_look() {
    let mut world = World::new(sheet(400, 2000));
    world.write(&["", "", "", "", "", ""]);
    world.caret(0, 0);
    world.keys("say **yes sir** now");
    assert_eq!(world.texts()[0], "say yes sir now");
    assert_eq!(world.marked(0, marks::BOLD), "----xxxxxxx----", "what is typed after is not bold");
    world.caret(1, 0);
    world.keys("*it* and ~~no~~ and `x*y` (*in*)");
    assert_eq!(world.texts()[1], "it and no and x*y (in)");
    assert_eq!(world.marked(1, marks::ITALIC), "xx-----------------xx-");
    assert_eq!(world.marked(1, marks::STRIKE), "-------xx-------------");
    assert_eq!(world.marked(1, marks::CODE), "--------------xxx-----");
    // In Arabic as in any letters.
    world.caret(2, 0);
    world.keys("**\u{645}\u{647}\u{645}**");
    assert_eq!(
        (world.texts()[2].as_str(), world.marked(2, marks::BOLD).as_str()),
        ("\u{645}\u{647}\u{645}", "xxx")
    );
    // Signs that do not hug words, or do not start one, or hold their like, are signs.
    world.caret(3, 0);
    world.keys("2 * 3 * 4, a*b*, ** x**, **a*b**, ~no~, ****");
    assert_eq!(world.texts()[3], "2 * 3 * 4, a*b*, ** x**, **a*b**, ~no~, ****");
    assert!(!world.marked(3, marks::BOLD).contains('x') && !world.marked(3, marks::ITALIC).contains('x'));
    // One step back gives the signs again, without the one that was being typed.
    world.caret(4, 0);
    world.keys("**b**");
    world.editor.undo().unwrap();
    assert_eq!(world.texts()[4], "**b*");
    // Text put in whole, not typed, is left as it is.
    world.caret(5, 0);
    world.type_text("**whole**");
    assert_eq!(world.texts()[5], "**whole**");
    // Low lines say the same looks as stars; a name written with them between its parts is a name.
    let mut world = World::new(sheet(400, 2000));
    world.write(&["", ""]);
    world.caret(0, 0);
    world.keys("__bold__ and _it_");
    assert_eq!(world.texts()[0], "bold and it");
    assert_eq!(world.marked(0, marks::BOLD), "xxxx-------");
    assert_eq!(world.marked(0, marks::ITALIC), "---------xx");
    world.caret(1, 0);
    world.keys("the_name_of_it and a_b_");
    assert_eq!(world.texts()[1], "the_name_of_it and a_b_");
    assert!(!world.marked(1, marks::ITALIC).contains('x'));
}

#[test]
fn the_erase_key_makes_a_title_a_paragraph_and_takes_an_empty_clause_s_title() {
    let mut world = World::new(sheet(400, 2000));
    world.write(&["Title", "after"]);
    world.caret(0, 0);
    world.run(heading::SET_HEADING, &Args::new().with("level", int(2)));
    world.run(heading::SET_NUMBERED, &Args::new().with("value", AttrValue::Bool(true)));
    let back = |world: &mut World| world.try_run(editing::DELETE_BACKWARD, &Args::new());
    // Inside the title the key erases a letter; at its start it makes the title a paragraph, once.
    world.caret(0, 2);
    back(&mut world).unwrap();
    assert_eq!((world.texts()[0].as_str(), world.attr(0, heading::LEVEL)), ("Ttle", Some(int(2))));
    world.caret(0, 0);
    back(&mut world).unwrap();
    assert_eq!((world.texts()[0].as_str(), world.attr(0, heading::LEVEL)), ("Ttle", None));
    assert_eq!(world.attr(0, heading::NUMBERED), None);
    assert_eq!(world.doc().node(world.block(0)).unwrap().kind(), kind_id(&Name::new(paragraph::NODE)));
    world.editor.undo().unwrap();
    assert_eq!(world.attr(0, heading::LEVEL), Some(int(2)), "one step back makes it a title again");
    // A clause with words under an empty title: the key leaves the words, no clause any more.
    world.clause(1, 5, "c1");
    let titles = |world: &World| world.kinds().iter().filter(|kind| **kind == "title").count();
    assert_eq!(titles(&world), 1);
    let title = world.kinds().iter().position(|kind| *kind == "title").unwrap();
    world.caret(title, 0);
    world.type_text("x");
    back(&mut world).unwrap();
    assert_eq!(titles(&world), 1, "the last letter of a title goes, the clause stays");
    world.caret(title.saturating_add(1), 0);
    world.type_text("kept");
    world.caret(title, 0);
    back(&mut world).unwrap();
    assert_eq!(titles(&world), 0);
    assert!(world.clause_of().iter().all(String::is_empty));
    assert!(world.texts().contains(&"kept".to_owned()));
    // A clause with nothing in it at all goes whole, and the caret is in what is left.
    let before = world.texts().len();
    let last = before.saturating_sub(1);
    let end = world.texts()[last].encode_utf16().count();
    world.clause(last, end, "c2");
    let made = world.texts().len();
    assert!(made > before);
    let title = world.kinds().iter().position(|kind| *kind == "title").unwrap();
    world.caret(title, 0);
    back(&mut world).unwrap();
    assert_eq!((titles(&world), world.texts().len()), (0, before));
    world.type_text("!");
    assert_eq!(world.texts().concat().matches('!').count(), 1, "what is typed next is seen");
}

#[test]
fn a_marker_and_a_space_typed_at_the_start_of_a_paragraph_start_a_list_or_a_title() {
    let mut world = World::new(sheet(260, 2000));
    world.write(&["", "", "", "", "", "", "", "", "", ""]);
    let space = |world: &mut World| world.type_text(" ");
    let typed = |world: &mut World, block: usize, marker: &str| {
        world.caret(block, 0);
        world.type_text(marker);
        space(world);
        world.type_text("item");
    };
    // Dots, numbers from the number typed, letters, the letters of the Arabic count; the marker
    // itself is gone and the caret writes on in the item.
    typed(&mut world, 0, "-");
    typed(&mut world, 1, "*");
    typed(&mut world, 2, "3.");
    typed(&mut world, 3, "1)");
    typed(&mut world, 4, "٢.");
    typed(&mut world, 5, "a.");
    typed(&mut world, 6, "أ.");
    assert_eq!(world.texts()[..7], ["item"; 7]);
    let list = |world: &World, block: usize| match world.attr(block, list::LIST) {
        Some(AttrValue::Str(kind)) => kind.to_string(),
        _ => String::new(),
    };
    let kinds: Vec<String> = (0..7).map(|block| list(&world, block)).collect();
    assert_eq!(
        kinds,
        [list::BULLET, list::BULLET, list::DECIMAL, list::DECIMAL, list::INDIC, list::ALPHA, list::ABJAD]
    );
    // Each numbered item counts from the number that was typed.
    assert_eq!(world.labels()[2..5], ["3.", "1)", "٢."]);
    // Counted on in those digits: the twelfth item after it is ١٤.
    world.caret(4, 0);
    world.run(list::SET_LIST_START, &Args::new().with("value", int(14)));
    assert_eq!(world.labels()[4], "١٤.");
    world.run(list::SET_LIST_START, &Args::new().with("value", int(2)));
    assert_eq!(world.attr(1, list::START), None, "the second dot joins the list before it");
    // One to six `#` make a title of that level; seven are seven signs.
    world.caret(7, 0);
    world.type_text("##");
    space(&mut world);
    world.type_text("Title");
    let is_title = |world: &World, block: usize| {
        world.doc().node(world.block(block)).unwrap().kind() == kind_id(&Name::new(heading::NODE))
    };
    assert_eq!(
        (world.texts()[7].as_str(), is_title(&world, 7), world.attr(7, heading::LEVEL)),
        ("Title", true, Some(int(2)))
    );
    world.caret(8, 0);
    world.type_text("#######");
    space(&mut world);
    assert_eq!((world.texts()[8].as_str(), is_title(&world, 8)), ("####### ", false));
    // Nothing happens where the marker is not all there is before the caret, where something is
    // picked, in a block that is an item or a title already, or for a marker nobody knows.
    world.caret(9, 0);
    world.type_text("x-");
    space(&mut world);
    world.type_text("1.");
    space(&mut world);
    world.type_text("0.");
    assert_eq!(world.texts()[9], "x- 1. 0.");
    world.run(editing::SPLIT_BLOCK, &Args::new());
    world.type_text("0.");
    space(&mut world);
    world.type_text("i.");
    space(&mut world);
    assert_eq!((world.texts()[10].as_str(), list(&world, 10)), ("0. i. ", String::new()));
    world.caret(0, 0);
    world.type_text("-");
    space(&mut world);
    assert_eq!(world.texts()[0], "- item", "an item already: the signs are text");
    world.caret(7, 0);
    world.type_text("#");
    space(&mut world);
    assert_eq!(world.texts()[7], "# Title", "a title already");
    // One step back undoes the list and brings the marker back.
    world.caret(8, 0);
    world.pick(8, 0, 8);
    world.run(editing::DELETE_BACKWARD, &Args::new());
    world.type_text("-");
    space(&mut world);
    assert_eq!((world.texts()[8].as_str(), list(&world, 8)), ("", list::BULLET.to_owned()));
    world.editor.undo();
    assert_eq!((world.texts()[8].as_str(), list(&world, 8)), ("-", String::new()));
    world.doc().check().unwrap();
    world.settle();
    // A number typed with a bracket keeps it, and so do the items that follow it; one typed
    // with a point has a point.
    let mut world = World::new(sheet(260, 2000));
    world.write(&["", ""]);
    world.caret(0, 0);
    world.type_text("1)");
    world.type_text(" ");
    world.type_text("first");
    world.run(editing::SPLIT_BLOCK, &Args::new());
    world.type_text("second");
    world.caret(2, 0);
    world.type_text("a.");
    world.type_text(" ");
    world.type_text("lettered");
    assert_eq!(world.texts(), ["first", "second", "lettered"]);
    assert_eq!(world.labels(), ["1)", "2)", "a."]);
    // A file that has lists of its own, and what is copied, are told which numbers are closed so.
    let told = format!("{:?}", world.registry.prose(world.doc(), world.pages.geometry()).body);
    assert_eq!(told.matches("bracket: true").count(), 2, "{told}");
    // A block put in such a list from the bar is closed as the list is; a list left and made
    // again from the bar is closed by a point, and a list of dots has no bracket to keep.
    world.caret(2, 0);
    world.run(list::TOGGLE_LIST, &Args::new().with("kind", word(list::DECIMAL)));
    assert_eq!(world.labels(), ["1)", "2)", "1)"], "it counts from where it did, closed as they are");
    // A letter typed after a list of letters joins it, closed as the list is.
    let mut joined = World::new(sheet(260, 2000));
    joined.write(&["", ""]);
    joined.caret(0, 0);
    joined.type_text("a)");
    joined.type_text(" ");
    joined.type_text("one");
    joined.caret(1, 0);
    joined.type_text("a.");
    joined.type_text(" ");
    assert_eq!(joined.labels(), ["a)", "b)"]);
    // Blocks picked together with items closed by a bracket are closed as those are, and a
    // list made of other numbers keeps how its numbers are closed.
    world.caret(2, 0);
    world.run(list::TOGGLE_LIST, &Args::new().with("kind", word(list::DECIMAL)));
    world.across((0, 0), (2, 3));
    world.run(list::TOGGLE_LIST, &Args::new().with("kind", word(list::DECIMAL)));
    assert_eq!(world.labels(), ["1)", "2)", "3)"]);
    world.run(list::TOGGLE_LIST, &Args::new().with("kind", word(list::ALPHA)));
    assert_eq!(world.labels(), ["a)", "b)", "c)"]);
    world.run(list::TOGGLE_LIST, &Args::new().with("kind", word(list::DECIMAL)));
    world.caret(0, 0);
    world.run(list::TOGGLE_LIST, &Args::new().with("kind", word(list::DECIMAL)));
    world.run(list::TOGGLE_LIST, &Args::new().with("kind", word(list::DECIMAL)));
    assert_eq!((world.labels()[0].as_str(), world.attr(0, list::BRACKET)), ("1.", None));
    world.caret(1, 0);
    world.run(list::TOGGLE_LIST, &Args::new().with("kind", word(list::BULLET)));
    assert_eq!(world.attr(1, list::BRACKET), None);
    // The key that ends a paragraph, pressed after a marker, does as the space does: the marker
    // goes, the paragraph is what it asked for, and no new paragraph is made.
    let mut world = World::new(sheet(260, 2000));
    world.write(&["", "", "", "", ""]);
    let entered = |world: &mut World, block: usize, marker: &str| {
        world.caret(block, 0);
        world.type_text(marker);
        world.run(editing::SPLIT_BLOCK, &Args::new());
        world.type_text("x");
    };
    entered(&mut world, 0, "-");
    entered(&mut world, 1, "2.");
    entered(&mut world, 2, "##");
    entered(&mut world, 3, ">");
    entered(&mut world, 4, "[ ]");
    assert_eq!(world.texts(), ["x", "x", "x", "x", "x"]);
    // A plus is a dot as a dash is, and spaces before a marker go with it.
    let mut spaced = World::new(sheet(260, 2000));
    spaced.write(&["", ""]);
    spaced.caret(0, 0);
    spaced.type_text("+");
    spaced.type_text(" ");
    spaced.type_text("plus");
    spaced.caret(1, 0);
    spaced.type_text("  1.");
    spaced.type_text(" ");
    spaced.type_text("after spaces");
    assert_eq!(spaced.texts(), ["plus", "after spaces"]);
    assert_eq!(
        (spaced.attr(0, list::LIST), spaced.attr(1, list::LIST)),
        (Some(word(list::BULLET)), Some(word(list::DECIMAL)))
    );
    assert_eq!(world.attr(0, list::LIST), Some(word(list::BULLET)));
    assert_eq!(
        (world.attr(1, list::LIST), world.attr(1, list::START)),
        (Some(word(list::DECIMAL)), Some(int(2)))
    );
    assert_eq!(world.attr(2, heading::LEVEL), Some(int(2)));
    assert_eq!(world.attr(3, ed_product_clm::quote::QUOTE), Some(AttrValue::Bool(true)));
    assert_eq!(world.attr(4, list::LIST), Some(word(list::CHECK)));
    // After words that are no marker the key ends the paragraph as ever; and after a marker
    // that words follow — `#hashtag` with the caret after its sign — it cuts the paragraph.
    world.caret(0, 1);
    world.run(editing::SPLIT_BLOCK, &Args::new());
    assert_eq!(world.texts().len(), 6);
    let mut world = World::new(sheet(260, 2000));
    world.write(&["#hashtag", "-5 degrees"]);
    world.caret(0, 1);
    world.run(editing::SPLIT_BLOCK, &Args::new());
    world.caret(2, 1);
    world.run(editing::SPLIT_BLOCK, &Args::new());
    assert_eq!(world.texts(), ["#", "hashtag", "-", "5 degrees"]);
    assert_eq!((world.attr(1, heading::LEVEL), world.attr(3, list::LIST)), (None, None));
    world.doc().check().unwrap();
}

#[test]
fn links_and_titles_are_found_where_they_stand_on_the_pages() {
    let mut world = World::new(sheet(260, 2000));
    world.write(&["Title", "plain link more words to fill this line and the next one too", "", "after"]);
    world.caret(0, 0);
    world.run(heading::SET_HEADING, &Args::new().with("level", int(2)));
    world.caret(2, 0);
    world.run(heading::SET_HEADING, &Args::new().with("level", int(1)));
    let address = "https://example.com/terms";
    world.pick(1, 6, 10);
    world.run(marks::SET_LINK, &Args::new().with("value", word(address)));
    let pages = world.settle();
    let found = world.registry.landmarks(world.doc(), &world.pages);
    // The link is one box, where its four letters are drawn: after the word before it, in its line.
    let block = world.block(1);
    let at = |offset: u64| {
        let hit = Hit { node: block, offset, affinity: Affinity::After };
        ed_layout::caret(&pages[0], hit).unwrap()
    };
    let (from, to) = (at(6), at(10));
    assert_eq!(found.links.len(), 1, "{:?}", found.links);
    let (page, rect, leads) = &found.links[0];
    assert_eq!((*page, &**leads), (0, address));
    assert_eq!((rect.x, rect.x.plus(rect.width)), (from.x, to.x), "{rect:?}");
    assert!(rect.x > pt(10) && rect.y == from.y);
    // A title with words is found with its level, its words and its place; an empty one is not.
    let frame = world.pages.frame(world.block(0)).unwrap();
    assert_eq!(found.titles, [(2, "Title".to_owned(), 0, frame.1.y)]);
    // A link over two lines is two boxes; two stretches side by side to one address are one link.
    world.pick(1, 10, 55);
    world.run(marks::SET_LINK, &Args::new().with("value", word(address)));
    world.pick(1, 12, 14);
    world.run(marks::TOGGLE_BOLD, &Args::new());
    world.settle();
    let found = world.registry.landmarks(world.doc(), &world.pages);
    assert_eq!(found.links.len(), 2, "{:?}", found.links);
    assert!(found.links[1].1.y > found.links[0].1.y);
    assert_eq!(found.links[0].1.x, from.x);
}

#[test]
fn a_field_of_dates_is_filled_only_with_a_date() {
    let mut world = World::new(sheet(260, 2000));
    world.write(&["Signed on ", "Note: "]);
    world.field(0, 10, "when", "Signed on", "date");
    world.field(1, 6, "note", "Note", "text");
    let set = |world: &mut World, id: &str, pairs: &[(&str, &str)]| {
        let args = pairs
            .iter()
            .fold(Args::new().with("id", word(id)), |args, (key, value)| args.with(key, word(value)));
        world.try_run(field::SET_FIELD, &args)
    };
    let bad = Err(CommandError::BadArg(Arc::from("value")));
    // A year of four digits, a month there is, a day no month is longer than.
    for not_a_date in [
        "tomorrow",
        "2026",
        "2026-09",
        "2026-13-01",
        "2026-00-10",
        "2026-09-32",
        "2026-09-00",
        "26-09-08",
        "02026-09-08",
        "2026-09-08-01",
        "2026-9a-08",
        "2026-+9-08",
        "2026-09-08T10:00",
        "2026/09/08",
        "2026-009-08",
        " 2026-09-08",
        "2026--08",
    ] {
        assert_eq!(set(&mut world, "when", &[("value", not_a_date)]), bad, "{not_a_date}");
    }
    for a_date in ["2026-09-08", "2026-9-8", "1448-02-30", "2026-12-31", "2026-01-01"] {
        assert!(set(&mut world, "when", &[("value", a_date)]).is_ok(), "{a_date}");
    }
    // Emptied and filled again; a field of words takes anything, and is held to a date once it is
    // made a field of dates.
    assert!(set(&mut world, "when", &[("value", "")]).is_ok());
    assert!(set(&mut world, "note", &[("value", "tomorrow")]).is_ok());
    assert_eq!(set(&mut world, "note", &[("type", "date")]), bad);
    assert!(set(&mut world, "note", &[("type", "date"), ("value", "2026-09-08")]).is_ok());
    assert!(set(&mut world, "note", &[("type", "text"), ("value", "whenever")]).is_ok());
    // Put in with a value that is no date, a field of dates is refused.
    world.caret(1, 0);
    let args = |value: &str| {
        let args = Args::new().with("id", word("new")).with("type", word("date")).with("name", word("N"));
        args.with("value", word(value))
    };
    assert_eq!(world.try_run(field::INSERT_FIELD, &args("soon")), bad);
    assert!(world.try_run(field::INSERT_FIELD, &args("2027-01-15")).is_ok());
    world.doc().check().unwrap();
}

#[test]
fn a_date_of_the_hijri_calendar_and_a_choice_of_the_filler_s_own_words_are_taken() {
    let mut world = World::new(sheet(260, 2000));
    world.write(&["On ", "By "]);
    world.field(0, 3, "when", "Date", "date");
    world.field(1, 3, "how", "Payment", "single");
    let run = |world: &mut World, id: &str, pairs: &[(&str, AttrValue)]| {
        let args = pairs
            .iter()
            .fold(Args::new().with("id", word(id)), |args, (key, value)| args.with(key, value.clone()));
        world.try_run(field::SET_FIELD, &args)
    };
    let bad = |name: &str| Err(CommandError::BadArg(Arc::from(name)));
    let told = |world: &World, id: &str, key: &str| {
        let fields = world.registry.ask(&Name::new(field::FIELDS), world.doc(), &Args::new()).unwrap();
        let found = fields.iter().find(|told| told.said.get("id") == Some(&word(id))).unwrap();
        match found.said.get(key) {
            Some(AttrValue::Str(said)) => said.to_string(),
            _ => String::new(),
        }
    };
    // A Gregorian month may have thirty-one days; a Hijri one has thirty at most.
    assert!(run(&mut world, "when", &[("value", word("2026-01-31"))]).is_ok());
    assert_eq!(
        run(&mut world, "when", &[("calendar", word("hijri"))]),
        bad("value"),
        "the date it holds is none"
    );
    assert!(run(&mut world, "when", &[("calendar", word("hijri")), ("value", word("1448-03-30"))]).is_ok());
    assert_eq!(run(&mut world, "when", &[("value", word("1448-03-31"))]), bad("value"));
    assert_eq!(run(&mut world, "when", &[("calendar", word("lunar"))]), bad("calendar"));
    assert_eq!(told(&world, "when", "calendar"), "hijri");
    assert!(run(&mut world, "when", &[("calendar", AttrValue::Null), ("value", word("2026-01-31"))]).is_ok());
    assert_eq!(told(&world, "when", "calendar"), "");
    // A field that is chosen from takes only its choices, until it says it takes other words too.
    assert!(run(&mut world, "how", &[("choices", word("cash|card"))]).is_ok());
    assert_eq!(run(&mut world, "how", &[("value", word("in kind"))]), bad("value"));
    assert!(run(&mut world, "how", &[("other", AttrValue::Bool(true)), ("value", word("in kind"))]).is_ok());
    assert_eq!(told(&world, "how", "value"), "in kind");
    assert!(run(&mut world, "how", &[("value", word("barter"))]).is_ok(), "it goes on taking them");
    // It may not stop taking them while it holds such words.
    assert_eq!(run(&mut world, "how", &[("other", AttrValue::Bool(false))]), bad("value"));
    assert!(run(&mut world, "how", &[("other", AttrValue::Bool(false)), ("value", word("card"))]).is_ok());
    assert_eq!(run(&mut world, "how", &[("other", word("yes"))]), bad("other"));
    // Whoever asks about the fields is told both.
    let fields = world.registry.ask(&Name::new(field::FIELDS), world.doc(), &Args::new()).unwrap();
    assert!(run(&mut world, "how", &[("other", AttrValue::Bool(true))]).is_ok());
    let again = world.registry.ask(&Name::new(field::FIELDS), world.doc(), &Args::new()).unwrap();
    assert_eq!(fields[1].said.get("other"), None);
    assert_eq!(again[1].said.get("other"), Some(&AttrValue::Bool(true)));
}

#[test]
fn a_field_of_choices_is_filled_only_with_what_may_be_chosen() {
    let mut world = World::new(sheet(260, 2000));
    world.write(&["Pay by ", "Days: ", "Any: "]);
    world.field(0, 7, "how", "Payment", "single");
    world.field(1, 6, "days", "Days", "multi");
    world.field(2, 5, "any", "Anything", "single");
    let set = |world: &mut World, id: &str, pairs: &[(&str, &str)]| {
        let args = pairs
            .iter()
            .fold(Args::new().with("id", word(id)), |args, (key, value)| args.with(key, word(value)));
        world.try_run(field::SET_FIELD, &args)
    };
    let bad = |name: &str| Err(CommandError::BadArg(Arc::from(name)));
    // What may be chosen is said once each, with something in each; the room around a choice goes.
    assert_eq!(set(&mut world, "how", &[("choices", "cash|cash")]), bad("choices"));
    assert_eq!(set(&mut world, "how", &[("choices", "cash||card")]), bad("choices"));
    assert!(set(&mut world, "how", &[("choices", " cash | bank transfer |card ")]).is_ok());
    let told = |world: &World, id: &str, key: &str| {
        let fields = world.registry.ask(&Name::new(field::FIELDS), world.doc(), &Args::new()).unwrap();
        let found = fields.iter().find(|told| told.said.get("id") == Some(&word(id))).unwrap();
        match found.said.get(key) {
            Some(AttrValue::Str(said)) => said.to_string(),
            _ => String::new(),
        }
    };
    assert_eq!(told(&world, "how", "choices"), "cash|bank transfer|card");
    // One of them fills the field; anything else is refused and the field is as it was.
    assert_eq!(set(&mut world, "how", &[("value", "cheque")]), bad("value"));
    assert!(set(&mut world, "how", &[("value", "bank transfer")]).is_ok());
    assert_eq!(set(&mut world, "how", &[("value", "cash|card")]), bad("value"));
    assert_eq!(told(&world, "how", "value"), "bank transfer");
    // The choices may not be changed so that what was chosen is none of them, unless the value goes
    // with them; emptied, the field is filled again.
    assert_eq!(set(&mut world, "how", &[("choices", "cash|card")]), bad("value"));
    assert!(set(&mut world, "how", &[("choices", "cash|card"), ("value", "card")]).is_ok());
    assert!(set(&mut world, "how", &[("value", "")]).is_ok());
    assert!(set(&mut world, "how", &[("value", "cash")]).is_ok());
    // Of several, any may be chosen, each once; they are shown as a list.
    assert!(set(&mut world, "days", &[("choices", "30|60|90")]).is_ok());
    assert_eq!(set(&mut world, "days", &[("value", "30|45")]), bad("value"));
    assert_eq!(set(&mut world, "days", &[("value", "30|30")]), bad("value"));
    assert!(set(&mut world, "days", &[("value", "30|90")]).is_ok());
    world.settle();
    let shown = lettered(&world.pages.show(0).unwrap());
    assert!(
        shown.iter().any(|run| run.3.contains("30, 90")),
        "{:?}",
        shown.iter().map(|run| &run.3).collect::<Vec<_>>()
    );
    assert!(set(&mut world, "days", &[("value", "60")]).is_ok());
    // A field that says no choices takes any value; a kind that is not chosen from is not held to them.
    assert!(set(&mut world, "any", &[("value", "whatever")]).is_ok());
    assert!(set(&mut world, "how", &[("type", "text"), ("value", "by hand")]).is_ok());
    assert_eq!(set(&mut world, "how", &[("type", "single")]), bad("value"), "a kind chosen from, again");
    // A field put in with choices and a value that is none of them is refused.
    world.caret(2, 0);
    let args = |value: &str| {
        let args = Args::new().with("id", word("new")).with("type", word("choice")).with("name", word("N"));
        args.with("choices", word("a|b")).with("value", word(value))
    };
    assert_eq!(world.try_run(field::INSERT_FIELD, &args("c")), bad("value"));
    assert!(world.try_run(field::INSERT_FIELD, &args("b")).is_ok());
    assert_eq!(told(&world, "new", "value"), "b");
    world.doc().check().unwrap();
}

#[test]
fn the_line_down_a_quote_stands_before_the_number_of_an_item_not_over_it() {
    let mut world = World::new(sheet(300, 2000));
    world.write(&["quoted item"]);
    world.caret(0, 0);
    world.run(quote::TOGGLE_QUOTE, &Args::new());
    let bar = |world: &mut World| -> ed_api::display::Rect {
        let list = &world.drawn()[0];
        let bars = list.items.iter().filter_map(|item| match item {
            Item::Fill { rect, color } if *color == quote::COLOR => Some(*rect),
            _ => None,
        });
        bars.max_by_key(|rect| rect.height).unwrap()
    };
    let first_glyph = |world: &mut World| -> Au {
        let drawn = world.drawn();
        let xs = drawn[0].items.iter().filter_map(|item| match item {
            Item::Glyphs { x, .. } => Some(*x),
            _ => None,
        });
        xs.min().unwrap()
    };
    // Alone, the line stands four points in and the words eighteen.
    let alone = bar(&mut world);
    assert_eq!((alone.x, first_glyph(&mut world)), (pt(10 + 4), pt(10 + 18)));
    // An item of a list: the line stays where it stood, and the number is written after it.
    world.list(0, list::DECIMAL);
    let listed = bar(&mut world);
    assert_eq!(listed.x, alone.x);
    assert!(
        first_glyph(&mut world) >= listed.x.plus(listed.width).plus(pt(2)),
        "the number is clear of the line"
    );
    world.doc().check().unwrap();
}

#[test]
fn text_beside_a_floating_picture_that_runs_over_a_page_end_loses_no_letter() {
    // Pages that hold a few lines: the paragraph beside the picture goes on to the next pages.
    let mut world = World::new(sheet(300, 100));
    let long = format!("{LATIN} {LATIN} {LATIN}");
    world.write(&["", long.as_str(), "after"]);
    let far = |points: i32| int(i64::from(pt(points).0));
    world.caret(0, 0);
    world.run(
        image::INSERT_IMAGE,
        &Args::new().with("src", word("/p.png")).with("width", far(80)).with("height", far(70)),
    );
    let nth = || Args::new().with("index", int(0));
    world.run(image::SET_IMAGE_PLACE, &nth().with("x", far(0)).with("y", far(0)));
    let letters = |world: &mut World| -> (usize, usize) {
        let drawn = world.drawn();
        let count = |list: &List| -> usize {
            list.items
                .iter()
                .map(|item| if let Item::Glyphs { glyphs, .. } = item { glyphs.len() } else { 0 })
                .sum()
        };
        (drawn.iter().map(count).sum(), drawn.len())
    };
    let (over, pages) = letters(&mut world);
    assert!(pages >= 2, "{pages}");
    world.run(image::SET_IMAGE_WRAP, &nth().with("value", AttrValue::Bool(true)));
    let (round, _) = letters(&mut world);
    assert_eq!(round, over, "every letter is drawn, on whichever page its line falls");
    // And when words are written before the paragraph, so that it starts elsewhere on its page.
    world.caret(1, 0);
    world.type_text("More words before. ");
    let (more, _) = letters(&mut world);
    world.run(image::SET_IMAGE_WRAP, &nth());
    assert_eq!(more, letters(&mut world).0);
    assert!(more > over);
    world.doc().check().unwrap();
}

#[test]
fn things_to_tick_have_a_drawn_box_that_is_ticked_and_unticked() {
    let mut world = World::new(sheet(300, 2000));
    world.write(&["buy paper", "sign it", "plain"]);
    let tick_colour = Color(0x4950_57FF);
    // The bars and squares of the boxes drawn on the page: four bars a box, one more where ticked.
    let drawn = |world: &mut World| -> usize {
        let list = &world.drawn()[0];
        list.items
            .iter()
            .filter(|item| matches!(item, Item::Fill { color, .. } if *color == tick_colour))
            .count()
    };
    let checks = |world: &World| -> Vec<bool> {
        let told = world.registry.ask(&Name::new(list::CHECKS), world.doc(), &Args::new()).unwrap();
        told.iter().map(|item| item.said.get("checked") == Some(&AttrValue::Bool(true))).collect()
    };
    assert_eq!(drawn(&mut world), 0);
    world.across((0, 0), (1, 2));
    world.run(list::TOGGLE_LIST, &Args::new().with("kind", word(list::CHECK)));
    assert_eq!((drawn(&mut world), checks(&world)), (8, vec![false, false]));
    // No sign is written for the box: no font need have one.
    let glyphs = |world: &mut World| -> usize {
        world.drawn()[0].items.iter().filter(|item| matches!(item, Item::Glyphs { .. })).count()
    };
    assert_eq!(glyphs(&mut world), 3, "three lines of words and nothing else written");
    // Ticked: the one the caret is in, the other way round from what it is; said, as said.
    world.caret(1, 0);
    world.run(list::TOGGLE_CHECK, &Args::new());
    assert_eq!((drawn(&mut world), checks(&world)), (9, vec![false, true]));
    world.run(list::TOGGLE_CHECK, &Args::new());
    assert_eq!(checks(&world), [false, false]);
    world.across((0, 0), (1, 2));
    world.run(list::TOGGLE_CHECK, &Args::new().with("value", AttrValue::Bool(true)));
    assert_eq!((drawn(&mut world), checks(&world)), (10, vec![true, true]));
    assert_eq!(
        world.try_run(list::TOGGLE_CHECK, &Args::new().with("value", AttrValue::Bool(true))),
        Ok(Ran::NotApplicable)
    );
    let wrong = Args::new().with("value", int(1));
    assert_eq!(world.try_run(list::TOGGLE_CHECK, &wrong), Err(CommandError::BadArg(Arc::from("value"))));
    // Outside such a list there is nothing to tick.
    world.caret(2, 0);
    assert_eq!(world.try_run(list::TOGGLE_CHECK, &Args::new()), Ok(Ran::NotApplicable));
    // The item split off a ticked one is not ticked; made another kind of list, a tick is gone.
    world.caret(1, 7);
    world.run(editing::SPLIT_BLOCK, &Args::new());
    assert_eq!(checks(&world), [true, true, false]);
    world.caret(0, 0);
    world.run(list::TOGGLE_LIST, &Args::new().with("kind", word(list::BULLET)));
    assert_eq!((checks(&world), world.attr(0, list::CHECKED)), (vec![true, false], None));
    // Typed at a block's start, `[]` and a space start such a list.
    world.caret(3, 0);
    world.type_text("[]");
    world.type_text(" ");
    assert_eq!((world.texts()[3].as_str(), world.attr(3, list::LIST)), ("plain", Some(word(list::CHECK))));
    // As it is written elsewhere too: with a space in the box, and with an x for one ticked.
    world.caret(3, 5);
    for (typed, ticked) in [("[ ]", None), ("[x]", Some(AttrValue::Bool(true)))] {
        world.run(editing::SPLIT_BLOCK, &Args::new());
        world.run(list::TOGGLE_LIST, &Args::new().with("kind", word(list::CHECK)));
        let block = world.head().0;
        assert_eq!(world.attr(block, list::LIST), None, "a plain block to type in");
        world.type_text(typed);
        world.type_text(" ");
        world.type_text("task");
        assert_eq!(world.texts()[block], "task");
        assert_eq!(
            (world.attr(block, list::LIST), world.attr(block, list::CHECKED)),
            (Some(word(list::CHECK)), ticked)
        );
    }
    world.doc().check().unwrap();
}

#[test]
fn the_text_of_a_block_goes_round_a_picture_that_floats_and_asks_for_it() {
    let mut world = World::new(sheet(300, 2000));
    let long = format!("{LATIN} {LATIN}");
    world.write(&[long.as_str(), "after"]);
    let far = |points: i32| int(i64::from(pt(points).0));
    world.caret(0, 0);
    world.run(
        image::INSERT_IMAGE,
        &Args::new().with("src", word("/p.png")).with("width", far(80)).with("height", far(40)),
    );
    let nth = || Args::new().with("index", int(0));
    world.run(image::SET_IMAGE_PLACE, &nth().with("x", far(0)).with("y", far(0)));
    // Where each line of text starts and how far it reaches, top to bottom.
    let lines = |world: &mut World| -> Vec<(Au, Au, Au)> {
        let mut found: Vec<(Au, Au, Au)> = Vec::new();
        for item in &world.drawn()[0].items {
            let Item::Glyphs { x, y, glyphs, .. } = item else { continue };
            let end = glyphs.iter().map(|glyph| x.plus(glyph.x)).max().unwrap_or(*x);
            match found.iter_mut().find(|(_, line, _)| line == y) {
                Some(line) => *line = (line.0.min(*x), *y, line.2.max(end)),
                None => found.push((*x, *y, end)),
            }
        }
        found.sort_by_key(|(_, y, _)| *y);
        found
    };
    // The sheet's text starts ten points in. Lying over the text, the picture moves no line.
    let over = lines(&mut world);
    assert!(over.iter().all(|(x, ..)| *x == pt(10)), "{over:?}");
    let picture_bottom = over[0].1.plus(pt(40));
    // Asked to, the lines beside it start after it — eight points clear — and those under it at the edge.
    world.run(image::SET_IMAGE_WRAP, &nth().with("value", AttrValue::Bool(true)));
    assert_eq!(
        world.try_run(image::SET_IMAGE_WRAP, &nth().with("value", AttrValue::Bool(true))),
        Ok(Ran::NotApplicable)
    );
    let round = lines(&mut world);
    let beside: Vec<_> = round.iter().copied().filter(|(_, y, _)| *y < picture_bottom).collect();
    let under: Vec<_> = round.iter().copied().filter(|(_, y, _)| *y >= picture_bottom).collect();
    assert!(beside.len() >= 2 && under.len() >= 2, "{round:?}");
    assert!(beside.iter().all(|(x, ..)| *x == pt(10 + 80 + 8)), "{round:?}");
    assert!(under.iter().take(under.len() - 1).all(|(x, ..)| *x == pt(10)), "{round:?}");
    assert!(round.len() > over.len(), "narrower lines are more lines");
    let told = world.registry.ask(&Name::new(image::IMAGES), world.doc(), &Args::new()).unwrap();
    assert_eq!(told[0].said.get("wraps"), Some(&AttrValue::Bool(true)));
    // Only above and under it, as Word's top and bottom: no line beside it, the first under its foot.
    let clear = nth().with("value", AttrValue::Bool(true)).with("clear", AttrValue::Bool(true));
    world.run(image::SET_IMAGE_WRAP, &clear);
    let apart = lines(&mut world);
    assert!(apart.iter().all(|(x, ..)| *x == pt(10)) && apart[0].1 >= picture_bottom, "{apart:?}");
    let told = world.registry.ask(&Name::new(image::IMAGES), world.doc(), &Args::new()).unwrap();
    assert_eq!(told[0].said.get("clear"), Some(&AttrValue::Bool(true)));
    world.run(image::SET_IMAGE_WRAP, &nth().with("value", AttrValue::Bool(true)));
    assert_eq!(lines(&mut world), round);
    // At the other edge the lines end before it and start where they always do.
    world.run(image::SET_IMAGE_PLACE, &nth().with("x", far(200)).with("y", far(0)));
    let ending = lines(&mut world);
    let beside: Vec<_> = ending.iter().filter(|(_, y, _)| *y < picture_bottom).collect();
    assert!(beside.iter().all(|(x, _, end)| *x == pt(10) && *end <= pt(10 + 200 - 8)), "{ending:?}");
    // In the middle of a narrow sheet nothing fits beside it: the text starts under it.
    world.run(image::SET_IMAGE_PLACE, &nth().with("x", far(20)).with("y", far(0)));
    world.run(image::SET_IMAGE_SIZE, &nth().with("width", far(260)).with("height", far(40)));
    let below = lines(&mut world);
    assert!(below[0].1 >= picture_bottom.minus(pt(14)), "{below:?}");
    // Let go of, the text lies under the picture again as it did.
    world.run(image::SET_IMAGE_SIZE, &nth().with("width", far(80)).with("height", far(40)));
    world.run(image::SET_IMAGE_PLACE, &nth().with("x", far(0)).with("y", far(0)));
    world.run(image::SET_IMAGE_WRAP, &nth());
    assert_eq!(lines(&mut world), over);
    world.doc().check().unwrap();
}

#[test]
fn the_text_of_the_blocks_after_a_floating_picture_goes_round_it_too() {
    let mut world = World::new(sheet(300, 2000));
    let long = format!("{LATIN} {LATIN}");
    // A picture in a block of its own, as it is put in; the words are in the blocks after it.
    world.write(&["before", "", long.as_str(), "after"]);
    let far = |points: i32| int(i64::from(pt(points).0));
    world.caret(1, 0);
    world.run(
        image::INSERT_IMAGE,
        &Args::new().with("src", word("/p.png")).with("width", far(80)).with("height", far(60)),
    );
    let nth = || Args::new().with("index", int(0));
    world.run(image::SET_IMAGE_PLACE, &nth().with("x", far(0)).with("y", far(0)));
    let starts = |world: &mut World| -> Vec<(Au, Au)> {
        let mut found: Vec<(Au, Au)> = Vec::new();
        for item in &world.drawn()[0].items {
            let Item::Glyphs { x, y, .. } = item else { continue };
            match found.iter_mut().find(|(_, line)| line == y) {
                Some(line) => line.0 = line.0.min(*x),
                None => found.push((*x, *y)),
            }
        }
        found.sort_by_key(|(_, y)| *y);
        found
    };
    let over = starts(&mut world);
    assert!(over.iter().all(|(x, _)| *x == pt(10)), "{over:?}");
    world.run(image::SET_IMAGE_WRAP, &nth().with("value", AttrValue::Bool(true)));
    let round = starts(&mut world);
    // The picture's top is its block's; its foot is sixty points further down the page.
    let top = paint(&world.settle()[0])
        .items
        .iter()
        .find_map(|item| match item {
            Item::Image { rect, .. } => Some(rect.y),
            _ => None,
        })
        .unwrap();
    let foot = top.plus(pt(60));
    // A line is beside the picture while its top is above the picture's foot: its letters stand
    // on a line some eleven points under its top.
    let beside: Vec<_> = round.iter().filter(|(_, y)| *y < foot.plus(pt(11))).collect();
    let under: Vec<_> = round.iter().filter(|(_, y)| *y >= foot.plus(pt(12))).collect();
    assert!(beside.len() >= 3 && under.len() >= 2, "{round:?}");
    // The block before the picture's is no narrower; the lines beside the picture are, and the
    // first line at the edge again stands right under the picture's foot, no line further down.
    assert!(beside.iter().skip(1).all(|(x, _)| *x == pt(10 + 80 + 8)), "{round:?}");
    assert_eq!(beside[0].0, pt(10), "{round:?}");
    assert!(under.iter().all(|(x, _)| *x == pt(10)), "{round:?}");
    let first_under = round.iter().find(|(x, y)| *x == pt(10) && *y > top).unwrap();
    assert!(first_under.1 < foot.plus(pt(28)), "{round:?}");
    // Only above and under it, the blocks after it have no line beside it either.
    let clear = nth().with("value", AttrValue::Bool(true)).with("clear", AttrValue::Bool(true));
    world.run(image::SET_IMAGE_WRAP, &clear);
    let apart = starts(&mut world);
    assert!(apart.iter().all(|(x, _)| *x == pt(10)), "{apart:?}");
    assert!(apart.iter().filter(|(_, y)| *y > top).all(|(_, y)| *y >= foot), "{apart:?}");
    world.run(image::SET_IMAGE_WRAP, &nth().with("value", AttrValue::Bool(true)));
    assert_eq!(starts(&mut world), round);
    // Words written into the block before change nothing of that; taken off, all is as before.
    world.caret(2, 0);
    world.type_text("More. ");
    let again = starts(&mut world);
    assert!(again.iter().filter(|(_, y)| *y < foot).skip(1).all(|(x, _)| *x == pt(10 + 80 + 8)), "{again:?}");
    world.editor.undo().unwrap();
    // A block that reads from the right ends its lines before the picture, which stands at the
    // left: no letter of the lines beside it is drawn over it.
    world.caret(3, 0);
    world.type_text(&format!("{ARABIC} {ARABIC} {ARABIC} "));
    world.pick(2, 0, long.encode_utf16().count());
    world.run(editing::DELETE_BACKWARD, &Args::new());
    let arabic = starts(&mut world);
    let beside: Vec<_> = arabic.iter().filter(|(_, y)| *y < foot && *y > top).collect();
    // (The space a line ends with hangs past its text, into the room left beside the picture.)
    assert!(!beside.is_empty(), "{arabic:?}");
    assert!(beside.iter().all(|(x, _)| *x >= pt(10 + 80)), "{arabic:?}");
    assert!(arabic.iter().any(|(x, y)| *y >= foot.plus(pt(12)) && *x < pt(10 + 80)), "{arabic:?}");
    world.editor.undo().unwrap();
    world.editor.undo().unwrap();
    world.run(image::SET_IMAGE_WRAP, &nth());
    assert_eq!(starts(&mut world), over);
    world.doc().check().unwrap();
}

#[test]
fn a_picture_is_taken_out_shown_as_another_and_described_by_its_number_or_picked() {
    let mut world = World::new(sheet(260, 2000));
    world.write(&["ab"]);
    let far = |points: i32| int(i64::from(pt(points).0));
    let sized = |width: i32, height: i32| Args::new().with("width", far(width)).with("height", far(height));
    world.caret(0, 1);
    world.run(image::INSERT_IMAGE, &sized(40, 30).with("src", word("/one.png")));
    world.run(image::INSERT_IMAGE, &sized(40, 30).with("src", word("/two.png")).with("alt", word("second")));
    let told = |world: &World, name: &str| -> Vec<Option<AttrValue>> {
        let found = world.registry.ask(&Name::new(image::IMAGES), world.doc(), &Args::new()).unwrap();
        found.iter().map(|picture| picture.said.get(name).cloned()).collect()
    };
    let nth = |index: i64| Args::new().with("index", int(index));
    // Words about a picture that floats, which cannot be picked: by its number.
    world.run(image::SET_IMAGE_PLACE, &nth(0).with("x", far(5)).with("y", far(5)));
    world.run(image::SET_IMAGE_ALT, &nth(0).with("value", word("first")));
    assert_eq!(told(&world, "alt"), [Some(word("first")), Some(word("second"))]);
    // Another picture in its place: its address and size change, its words and its place stay.
    let cut = nth(0).with("src", word("/one-cut.png")).with("width", far(20)).with("height", far(10));
    world.run(image::SET_IMAGE_SOURCE, &cut);
    assert_eq!(told(&world, "src"), [Some(word("/one-cut.png")), Some(word("/two.png"))]);
    let sides = |world: &World, at: u64| -> Vec<Option<AttrValue>> {
        let doc = world.doc();
        let ids = doc.ids_between(world.block(0), at, at + 1).unwrap();
        let props = doc.char_props(ids.iter().next().unwrap());
        [image::WIDTH, image::HEIGHT]
            .map(|name| props[0].1.get(ed_api::prop_key(&Name::new(name), false)).cloned())
            .to_vec()
    };
    assert_eq!(sides(&world, 1), [Some(far(20)), Some(far(10))], "as large as it says now");
    assert_eq!(sides(&world, 2), [Some(far(40)), Some(far(30))]);
    assert_eq!(told(&world, "alt")[0], Some(word("first")));
    assert_eq!(told(&world, "floats"), [Some(AttrValue::Bool(true)), Some(AttrValue::Bool(false))]);
    let bad = |name: &str| Err(CommandError::BadArg(Arc::from(name)));
    assert_eq!(world.try_run(image::SET_IMAGE_SOURCE, &nth(0).with("src", word("javascript:x"))), bad("src"));
    // With one side said and not the other, neither is known; with neither, it stays as large as it is.
    let one_side = nth(0).with("src", word("/x.png")).with("width", far(20));
    assert_eq!(world.try_run(image::SET_IMAGE_SOURCE, &one_side), bad("height"));
    world.run(image::SET_IMAGE_SOURCE, &nth(0).with("src", word("/moved.png")));
    assert_eq!(told(&world, "src")[0], Some(word("/moved.png")));
    assert_eq!(sides(&world, 1), [Some(far(20)), Some(far(10))], "as large as it was");
    world.editor.undo();
    assert_eq!(world.try_run(image::SET_IMAGE_SOURCE, &cut.clone().with("index", int(9))), bad("index"));
    // One that is kept as it is shows no other picture, and is taken out all the same.
    world.run(image::SET_IMAGE_LOCK, &nth(1).with("value", AttrValue::Bool(true)));
    let other = nth(1).with("src", word("/x.png")).with("width", far(20)).with("height", far(10));
    assert_eq!(world.try_run(image::SET_IMAGE_SOURCE, &other), Ok(Ran::NotApplicable));
    world.run(image::REMOVE_IMAGE, &nth(1));
    assert_eq!(told(&world, "src"), [Some(word("/one-cut.png"))]);
    assert_eq!(world.texts(), ["a\u{FFFC}b"]);
    // The one that is left, taken out by its number though it floats; one step back gives it again.
    world.run(image::REMOVE_IMAGE, &nth(0));
    assert_eq!((world.texts(), told(&world, "src").len()), (vec!["ab".to_owned()], 0));
    assert_eq!(world.try_run(image::REMOVE_IMAGE, &nth(0)), bad("index"));
    assert_eq!(world.try_run(image::REMOVE_IMAGE, &Args::new()), Ok(Ran::NotApplicable), "nothing is picked");
    world.editor.undo().unwrap();
    assert_eq!(told(&world, "src"), [Some(word("/one-cut.png"))]);
    world.doc().check().unwrap();
}

#[test]
fn a_picture_that_is_kept_as_it_is_is_neither_moved_nor_made_larger() {
    let mut world = World::new(sheet(260, 2000));
    world.write(&["ab"]);
    let far = |points: i32| int(i64::from(pt(points).0));
    let sized = |width: i32, height: i32| Args::new().with("width", far(width)).with("height", far(height));
    world.caret(0, 1);
    world.run(image::INSERT_IMAGE, &sized(40, 30).with("src", word("/logo.png")));
    let told = |world: &World| {
        let found = world.registry.ask(&Name::new(image::IMAGES), world.doc(), &Args::new()).unwrap();
        (found[0].said.get("locked").cloned(), found[0].said.get("floats").cloned())
    };
    let nth = || Args::new().with("index", int(0));
    let lock = |on: bool| nth().with("value", AttrValue::Bool(on));
    assert_eq!(told(&world), (None, Some(AttrValue::Bool(false))));
    world.run(image::SET_IMAGE_LOCK, &lock(true));
    assert_eq!(world.try_run(image::SET_IMAGE_LOCK, &lock(true)), Ok(Ran::NotApplicable));
    assert_eq!(told(&world).0, Some(AttrValue::Bool(true)));
    // Kept so, it is told no other size and no other place, by its number or picked.
    let larger = nth().with("width", far(80)).with("height", far(60));
    assert_eq!(world.try_run(image::SET_IMAGE_SIZE, &larger), Ok(Ran::NotApplicable));
    let floating = nth().with("x", far(10)).with("y", far(10));
    assert_eq!(world.try_run(image::SET_IMAGE_PLACE, &floating), Ok(Ran::NotApplicable));
    world.pick(0, 1, 2);
    assert_eq!(world.try_run(image::SET_IMAGE_SIZE, &sized(80, 60)), Ok(Ran::NotApplicable));
    assert_eq!(told(&world), (Some(AttrValue::Bool(true)), Some(AttrValue::Bool(false))));
    // Let go — picked, without its number — it is made larger and moved again.
    world.run(image::SET_IMAGE_LOCK, &Args::new().with("value", AttrValue::Bool(false)));
    assert!(matches!(world.try_run(image::SET_IMAGE_SIZE, &larger), Ok(Ran::Sent(_))));
    assert!(matches!(world.try_run(image::SET_IMAGE_PLACE, &floating), Ok(Ran::Sent(_))));
    assert_eq!(told(&world), (None, Some(AttrValue::Bool(true))));
    let wrong = nth().with("value", int(1));
    assert_eq!(world.try_run(image::SET_IMAGE_LOCK, &wrong), Err(CommandError::BadArg(Arc::from("value"))));
    world.caret(0, 0);
    assert_eq!(
        world.try_run(image::SET_IMAGE_LOCK, &Args::new().with("value", AttrValue::Bool(true))),
        Ok(Ran::NotApplicable),
        "nothing is picked"
    );
}

#[test]
fn the_text_of_a_page_is_set_in_columns_side_by_side() {
    use std::collections::BTreeSet;
    // A sheet with 380 points across for text and room for a dozen lines.
    let made = || {
        let mut world = World::new(sheet(400, 220));
        let paragraphs: Vec<String> = (0..12).map(|at| format!("{at} {LATIN}")).collect();
        let texts: Vec<&str> = paragraphs.iter().map(String::as_str).collect();
        world.write(&texts);
        world
    };
    let mut plain = made();
    let geometry = plain.pages.geometry();
    let one = plain.settle().len();
    let read = |world: &mut World| -> Vec<(usize, Au, Au, NodeId, usize)> {
        let pages = world.settle();
        let mut found = Vec::new();
        for (number, page) in pages.iter().enumerate() {
            for piece in pieces(page, &geometry) {
                found.push((number, piece.x, piece.fragment.size.inline, piece.node, piece.text.rows.start));
            }
        }
        found
    };
    let mut world = made();
    let two = Args::new().with(document::COLUMNS, int(2));
    world.run(document::SET_PAGE, &two);
    let set = read(&mut world);
    // Each column is half of what the room between them leaves, the second a column and that room on.
    let column = Au(pt(380).minus(document::GAP).0 / 2);
    let lefts: BTreeSet<Au> = set.iter().map(|piece| piece.1).collect();
    assert_eq!(lefts, BTreeSet::from([pt(10), pt(10).plus(column).plus(document::GAP)]));
    assert!(set.iter().all(|piece| piece.2 == column), "every piece is a column wide");
    // The text reads on down the first column, then down the second, then on the next page:
    // nothing is left out and nothing comes twice.
    let order: Vec<(NodeId, usize)> = set.iter().map(|piece| (piece.3, piece.4)).collect();
    let mut sorted = order.clone();
    sorted.sort_by_key(|(node, row)| (text_blocks(world.doc()).iter().position(|block| block == node), *row));
    assert_eq!(order, sorted);
    assert_eq!(order.iter().map(|(node, _)| *node).collect::<BTreeSet<_>>().len(), 12);
    let places: Vec<(usize, Au)> = set.iter().map(|piece| (piece.0, piece.1)).collect();
    assert!(places.windows(2).all(|pair| pair[0] <= pair[1]), "a page's first column before its second");
    // Narrower lines are more lines: about as many pages, never fewer than half.
    let pages = world.settle().len();
    assert!(pages >= one / 2 && pages <= one.saturating_add(1), "{pages} {one}");
    // Every place in the text has its caret, and a click in the second column lands in its text.
    world.check_carets();
    let second = set.iter().find(|piece| piece.0 == 0 && piece.1 > pt(10)).unwrap();
    let pages = world.settle();
    let page_rects = pieces(&pages[0], &geometry);
    let there = page_rects.iter().find(|piece| piece.x > pt(10)).unwrap();
    let hit = ed_layout::hit(&pages[0], there.x.plus(pt(20)), there.y.plus(pt(4))).unwrap();
    assert_eq!(hit.node, second.3);
    // The files are told how many columns there are, and that a block's lines have a column's room.
    let prose = world.registry.prose(world.doc(), geometry);
    assert_eq!(prose.columns, (2, document::GAP));
    let Some(ed_api::inline::Piece::Text(passage)) = prose.body.first() else { panic!("text") };
    assert_eq!(passage.room, column);
    // Columns too narrow to read are not made: on this sheet four are two.
    world.run(document::SET_PAGE, &Args::new().with(document::COLUMNS, int(4)));
    let narrow = Geometry { width: pt(260), ..geometry };
    world.pages.set_geometry(narrow);
    let count = |world: &mut World| read(world).iter().map(|piece| piece.1).collect::<BTreeSet<Au>>().len();
    assert_eq!(count(&mut world), 2);
    world.pages.set_geometry(geometry);
    assert_eq!(count(&mut world), 4);
    // The room between them is what the document says; one column is a document that says nothing.
    let wide =
        Args::new().with(document::COLUMNS, int(2)).with(document::COLUMN_GAP, int(i64::from(pt(40).0)));
    world.run(document::SET_PAGE, &wide);
    let lefts: BTreeSet<Au> = read(&mut world).iter().map(|piece| piece.1).collect();
    assert_eq!(lefts, BTreeSet::from([pt(10), pt(10).plus(pt(170)).plus(pt(40))]));
    world.run(document::SET_PAGE, &Args::new().with(document::COLUMNS, int(1)));
    assert_eq!(world.doc().root().attr(attr_key(&Name::new(document::COLUMNS))), None);
    assert_eq!(count(&mut world), 1);
    assert_eq!(world.settle().len(), one);
    for wrong in [0, 5] {
        let bad = Args::new().with(document::COLUMNS, int(wrong));
        assert_eq!(
            world.try_run(document::SET_PAGE, &bad),
            Err(CommandError::BadArg(Arc::from(document::COLUMNS)))
        );
    }
}

#[test]
fn a_table_s_lines_have_a_colour_and_its_sizes_may_be_kept() {
    let mut world = World::new(sheet(260, 2000));
    world.write(&["before"]);
    world.table(0, 2, 2);
    world.caret(1, 0);
    let geometry = world.pages.geometry();
    let red = Color(0xCC00_00FF);
    let fills = |world: &mut World, color: Color| {
        let pages = world.settle();
        let list = paint(&pages[0]);
        list.items
            .iter()
            .filter(|item| matches!(item, Item::Fill { color: found, .. } if *found == color))
            .count()
    };
    // A table that says no colour has the old page's light grey lines.
    let black = fills(&mut world, ed_product_clm::TABLE_LINES);
    assert!(black > 4 && fills(&mut world, red) == 0 && fills(&mut world, Color::BLACK) == 0);
    // Said a colour, every line is drawn in it; which lines are drawn is as it was.
    let colored = Args::new().with("color", int(i64::from(red.0)));
    world.run(table::SET_TABLE_LINES, &colored);
    assert_eq!((fills(&mut world, ed_product_clm::TABLE_LINES), fills(&mut world, red)), (0, black));
    assert_eq!(world.try_run(table::SET_TABLE_LINES, &colored), Ok(Ran::NotApplicable));
    // Which lines are drawn is said without a word about their colour, which stays.
    world.run(table::SET_TABLE_LINES, &Args::new().with("value", word(table::LINES_BETWEEN)));
    let between = fills(&mut world, red);
    assert!(between > 0 && between < black);
    // And their colour without a word about which are drawn, which stay.
    let blue = Color(0x0000_CCFF);
    world.run(table::SET_TABLE_LINES, &Args::new().with("color", int(i64::from(blue.0))));
    assert_eq!((fills(&mut world, blue), fills(&mut world, red)), (between, 0));
    world.run(table::SET_TABLE_LINES, &colored);
    world.run(table::SET_TABLE_LINES, &Args::new());
    assert_eq!(fills(&mut world, red), black);
    // The files are told the colour.
    let prose = world.registry.prose(world.doc(), geometry).body;
    let Some(ed_api::inline::Piece::Grid(grid)) = prose.get(1) else { panic!("a table") };
    assert_eq!(grid.line, Some(red));
    // No colour is the light grey again; a colour that is none is refused.
    world.run(table::SET_TABLE_LINES, &Args::new().with("color", AttrValue::Null));
    assert_eq!((fills(&mut world, ed_product_clm::TABLE_LINES), fills(&mut world, red)), (black, 0));
    let bad = Args::new().with("color", int(-1));
    assert_eq!(world.try_run(table::SET_TABLE_LINES, &bad), Err(CommandError::BadArg(Arc::from("color"))));
    // A table that keeps its sizes: no column is made wider and no row taller until it is let go.
    let lock = |on: bool| Args::new().with("value", AttrValue::Bool(on));
    let wide = Args::new().with("width", int(i64::from(pt(40).0)));
    let tall = Args::new().with("height", int(i64::from(pt(60).0)));
    world.run(table::SET_TABLE_LOCK, &lock(true));
    assert_eq!(world.try_run(table::SET_TABLE_LOCK, &lock(true)), Ok(Ran::NotApplicable));
    assert_eq!(world.try_run(table::SET_COLUMN_WIDTH, &wide), Ok(Ran::NotApplicable));
    assert_eq!(world.try_run(table::SET_ROW_HEIGHT, &tall), Ok(Ran::NotApplicable));
    let told = world.registry.ask(&Name::new(table::CELLS), world.doc(), &Args::new()).unwrap();
    assert!(told.iter().all(|cell| cell.said.get("locked") == Some(&AttrValue::Bool(true))));
    // Its text is written in as ever, and rows are still added.
    world.type_text("x");
    world.run(table::ADD_ROW, &Args::new());
    world.run(table::SET_TABLE_LOCK, &lock(false));
    assert!(matches!(world.try_run(table::SET_COLUMN_WIDTH, &wide), Ok(Ran::Sent(_))));
    assert!(matches!(world.try_run(table::SET_ROW_HEIGHT, &tall), Ok(Ran::Sent(_))));
    let wrong = Args::new().with("value", int(1));
    assert_eq!(world.try_run(table::SET_TABLE_LOCK, &wrong), Err(CommandError::BadArg(Arc::from("value"))));
}

#[test]
fn a_table_may_start_at_the_other_side_than_its_page() {
    let mut world = World::new(sheet(260, 2000));
    world.write(&["before"]);
    world.table(0, 2, 3);
    world.name_cells();
    // The first column is forty points wide, the two after it share the rest; the last two cells
    // of the second row are one.
    world.caret(1, 0);
    world.run(table::SET_COLUMN_WIDTH, &Args::new().with("width", int(i64::from(pt(40).0))));
    world.across((5, 0), (6, 0));
    world.run(table::MERGE_CELLS, &Args::new());
    world.caret(1, 0);
    let geometry = world.pages.geometry();
    let seen = |world: &mut World| {
        let pages = world.settle();
        let cells: Vec<(String, Au, Au)> = pieces(&pages[0], &geometry)
            .iter()
            .skip(1)
            .take(5)
            .map(|piece| (world.doc().text(piece.node).unwrap(), piece.x, piece.fragment.size.inline))
            .collect();
        let (across, down) = ruled_both(&paint(&pages[0]));
        let mut lines: Vec<(Au, Au)> = across.iter().map(|rule| (rule.x, rule.width)).collect();
        lines.extend(down.iter().map(|rule| (rule.x, rule.height)));
        lines.sort_unstable();
        (cells, lines)
    };
    let (plain, lines) = seen(&mut world);
    let names: Vec<&str> = plain.iter().map(|cell| cell.0.as_str()).collect();
    assert_eq!(names, ["c1", "c2", "c3", "c4", "c5"]);
    assert!(plain[0].1 < plain[1].1 && plain[1].1 < plain[2].1);
    let other = Args::new().with("value", word(table::OTHER));
    world.run(table::SET_TABLE_SIDE, &other);
    let (turned, turned_lines) = seen(&mut world);
    // Each cell is as wide as it was and stands as far from the right edge as it stood from the left.
    let edges = (pt(10), pt(250));
    for (was, now) in plain.iter().zip(&turned) {
        assert_eq!((was.0.as_str(), was.2), (now.0.as_str(), now.2));
        assert_eq!(now.1.plus(now.2).minus(edges.0), edges.1.minus(was.1), "{was:?} {now:?}");
    }
    assert!(turned[0].1 > turned[1].1 && turned[1].1 > turned[2].1, "{turned:?}");
    // The lines are those of the table seen in a mirror.
    let mirrored = |lines: &[(Au, Au)]| {
        let mut found: Vec<Au> = lines.iter().map(|line| line.0).collect();
        found.dedup();
        found.len()
    };
    assert_eq!((lines.len(), mirrored(&lines)), (turned_lines.len(), mirrored(&turned_lines)));
    assert_ne!(lines, turned_lines);
    // With lines only between its columns, the two at its sides are still the ones left out.
    world.run(table::SET_TABLE_LINES, &Args::new().with("value", word(table::LINES_BETWEEN)));
    let pages = world.settle();
    let (_, down) = ruled_both(&paint(&pages[0]));
    assert!(
        !down.is_empty() && down.iter().all(|rule| rule.x > edges.0 && rule.x < edges.1.minus(pt(2))),
        "{down:?}"
    );
    world.run(table::SET_TABLE_LINES, &Args::new());
    // The files are told, and whoever asks about its cells.
    let prose = world.registry.prose(world.doc(), geometry).body;
    let Some(ed_api::inline::Piece::Grid(grid)) = prose.get(1) else { panic!("a table") };
    assert!(grid.rtl, "on a page that starts at the left it starts at the right");
    let told = world.registry.ask(&Name::new(table::CELLS), world.doc(), &Args::new()).unwrap();
    assert!(told.iter().all(|cell| cell.said.get("side") == Some(&word(table::OTHER))));
    // Said again it is nothing to do; taken back the table is as it was; another word is refused.
    assert_eq!(world.try_run(table::SET_TABLE_SIDE, &other), Ok(Ran::NotApplicable));
    world.run(table::SET_TABLE_SIDE, &Args::new());
    assert_eq!(seen(&mut world), (plain, lines));
    let bad = Args::new().with("value", word("left"));
    assert_eq!(world.try_run(table::SET_TABLE_SIDE, &bad), Err(CommandError::BadArg(Arc::from("value"))));
    world.caret(0, 0);
    assert_eq!(world.try_run(table::SET_TABLE_SIDE, &other), Ok(Ran::NotApplicable));
}

#[test]
fn a_table_that_says_so_keeps_each_row_on_one_page() {
    // Four rows of some lines each after a line of text: on some sheet a row goes on over two pages.
    let made = |height: i32, lines: usize| {
        let mut world = World::new(sheet(260, height));
        world.write(&["before"]);
        world.table(0, 4, 1);
        for row in 1..=4 {
            world.caret(row, 0);
            world.type_text(&LATIN.repeat(lines));
        }
        world.caret(1, 0);
        world
    };
    // How many parts of cells start a page in the middle of their text, and on how many pages.
    let split = |world: &mut World| {
        let geometry = world.pages.geometry();
        let pages = world.settle();
        let parts: usize = pages
            .iter()
            .map(|page| pieces(page, &geometry).iter().filter(|piece| piece.text.rows.start > 0).count())
            .sum();
        (parts, pages.len())
    };
    let whole = |on: bool| Args::new().with("value", AttrValue::Bool(on));
    let height = (120..400).find(|height| split(&mut made(*height, 1)).0 > 0).unwrap();
    let mut world = made(height, 1);
    let (_, before) = split(&mut world);
    world.run(table::SET_ROWS_WHOLE, &whole(true));
    let (parts, pages) = split(&mut world);
    assert_eq!(parts, 0, "every row is whole on its page");
    assert!(pages >= before);
    let geometry = world.pages.geometry();
    let prose = world.registry.prose(world.doc(), geometry).body;
    let Some(ed_api::inline::Piece::Grid(grid)) = prose.get(1) else { panic!("a table") };
    assert!(grid.whole);
    let told = world.registry.ask(&Name::new(table::CELLS), world.doc(), &Args::new()).unwrap();
    assert!(
        told.iter().all(|cell| cell.said.get("whole") == Some(&AttrValue::Bool(true))) && told.len() == 4
    );
    // Said again it is nothing to do; taken back, the row goes on over the pages as before.
    assert_eq!(world.try_run(table::SET_ROWS_WHOLE, &whole(true)), Ok(Ran::NotApplicable));
    world.run(table::SET_ROWS_WHOLE, &whole(false));
    assert_eq!(split(&mut world), (1.max(split(&mut made(height, 1)).0), before));
    assert_eq!(world.try_run(table::SET_ROWS_WHOLE, &Args::new()), Ok(Ran::NotApplicable));
    let bad = Args::new().with("value", int(1));
    assert_eq!(world.try_run(table::SET_ROWS_WHOLE, &bad), Err(CommandError::BadArg(Arc::from("value"))));
    world.caret(0, 0);
    assert_eq!(world.try_run(table::SET_ROWS_WHOLE, &whole(true)), Ok(Ran::NotApplicable));
    // A row no page can hold goes on over the pages all the same, and everything is still set.
    let mut tall = made(100, 3);
    let plain = split(&mut tall);
    tall.run(table::SET_ROWS_WHOLE, &whole(true));
    let kept = split(&mut tall);
    assert!(plain.0 > 0 && kept.0 > 0);
    let geometry = tall.pages.geometry();
    let pages = tall.settle();
    let set: usize = pages
        .iter()
        .map(|page| pieces(page, &geometry).iter().map(|piece| piece.text.rows.len()).sum::<usize>())
        .sum();
    tall.run(table::SET_ROWS_WHOLE, &whole(false));
    let pages = tall.settle();
    let usual: usize = pages
        .iter()
        .map(|page| pieces(page, &geometry).iter().map(|piece| piece.text.rows.len()).sum::<usize>())
        .sum();
    assert_eq!(set, usual, "no line is lost");
}

#[test]
fn the_rows_at_a_table_s_head_are_shown_again_on_every_page_it_goes_on_to() {
    let mut world = World::new(sheet(260, 200));
    world.write(&["before"]);
    world.table(0, 30, 2);
    world.name_cells();
    let plain = world.settle();
    assert!(plain.len() >= 3, "a table over several pages: {}", plain.len());
    let geometry = world.pages.geometry();
    // The text each page shows, in the order it is drawn.
    let shown = |world: &World, page: usize| -> Vec<String> {
        lettered(&world.pages.show(page).unwrap()).into_iter().map(|run| run.3).collect()
    };
    assert!(!shown(&world, 1).contains(&"c1".to_owned()));
    let first_row_before = pieces(&plain[1], &geometry)[0].y;
    // One row at the head: every later page shows it first, the page it stands on shows it once.
    world.caret(1, 0);
    world.run(table::SET_TABLE_HEADER, &Args::new().with("rows", int(1)));
    let pages = world.settle();
    assert!(pages.len() >= plain.len(), "the rows shown again take room");
    assert_eq!(shown(&world, 0).iter().filter(|text| *text == "c1").count(), 1);
    for (page, made) in pages.iter().enumerate().skip(1) {
        let texts = shown(&world, page);
        assert!(
            texts.contains(&"c1".to_owned()) && texts.contains(&"c2".to_owned()),
            "page {page}: {texts:?}"
        );
        // The rows of the page's own start under the row that is shown again.
        let own = pieces(made, &geometry);
        assert!(own[0].y > first_row_before, "page {page}");
        assert!(
            !own.iter().any(|piece| piece.node == world.block(1)),
            "what is shown again is no text of the page"
        );
    }
    // A click on the row shown again goes to the text of the page, not into the head's cell.
    let below = pieces(&pages[1], &geometry)[0].node;
    let at = ed_layout::hit(&pages[1], pt(40), first_row_before.plus(pt(2))).unwrap();
    assert_eq!(at.node, below);
    // What is written in the head's cell shows on every page.
    world.caret(1, 2);
    world.type_text("!");
    world.settle();
    assert!(shown(&world, 2).contains(&"c1!".to_owned()));
    // Two rows; then none again. More than a table may show again is refused.
    world.run(table::SET_TABLE_HEADER, &Args::new().with("rows", int(2)));
    world.settle();
    // Read as prose — for a Word file — the table says how many rows it shows again.
    let prose = world.registry.prose(world.doc(), sheet(260, 200));
    let ed_api::inline::Piece::Grid(read) = &prose.body[1] else { panic!() };
    assert_eq!(read.header, 2);
    assert!(shown(&world, 1).contains(&"c3".to_owned()));
    assert!(world.try_run(table::SET_TABLE_HEADER, &Args::new().with("rows", int(6))).is_err());
    world.run(table::SET_TABLE_HEADER, &Args::new());
    let again = world.settle();
    assert_eq!(again.len(), plain.len());
    assert!(!shown(&world, 1).contains(&"c1!".to_owned()));
    // Outside a table there is nothing to set.
    world.caret(0, 0);
    assert_eq!(
        world.try_run(table::SET_TABLE_HEADER, &Args::new().with("rows", int(1))),
        Ok(Ran::NotApplicable)
    );
}

#[test]
fn another_wording_takes_the_place_of_a_clause_s_and_the_clauses_are_told() {
    let mut world = World::new(sheet(260, 2000));
    world.write(&["intro", "", "outro"]);
    world.clause(1, 0, "pay");
    world.type_text("Payment");
    world.caret(2, 0);
    world.type_text("Within thirty days.");
    world.run(editing::SPLIT_BLOCK, &Args::new());
    world.type_text("By transfer.");
    world.run(
        clause::SET_CLAUSE,
        &Args::new().with("id", word("pay")).with("group", word("payment")).with("variant", word("a")),
    );
    assert_eq!(world.texts(), ["intro", "Payment", "Within thirty days.", "By transfer.", "outro"]);
    let told = |world: &World, key: &str| {
        let all = world.registry.ask(&Name::new(clause::CLAUSES), world.doc(), &Args::new()).unwrap();
        assert_eq!(all.len(), 1);
        match all[0].said.get(key) {
            Some(AttrValue::Str(said)) => said.to_string(),
            Some(AttrValue::Bool(said)) => said.to_string(),
            _ => String::new(),
        }
    };
    assert_eq!(
        (
            told(&world, "id"),
            told(&world, "title"),
            told(&world, "text"),
            told(&world, "variant"),
            told(&world, "numbered")
        ),
        (
            "pay".to_owned(),
            "Payment".to_owned(),
            "Within thirty days.\nBy transfer.".to_owned(),
            "a".to_owned(),
            "true".to_owned()
        )
    );
    assert_eq!(
        (told(&world, "group"), told(&world, "optional"), told(&world, "accepted")),
        ("payment".to_owned(), "false".to_owned(), String::new())
    );
    // A shorter wording: its one line takes the first block's place, the second block goes; the
    // title and the text around the clause stay, and the clause says which wording it has now.
    let swap = |text: &str| Args::new().with("id", word("pay")).with("text", word(text));
    world.run(clause::SET_CLAUSE_WORDING, &swap("On delivery.").with("variant", word("b")));
    assert_eq!(world.texts(), ["intro", "Payment", "On delivery.", "outro"]);
    assert_eq!((told(&world, "variant"), told(&world, "text")), ("b".to_owned(), "On delivery.".to_owned()));
    assert_eq!(world.clause_of(), ["", "pay", "pay", ""]);
    assert_eq!(world.labels()[1], "1.", "its number stays");
    // One step back brings the old wording, whole.
    world.editor.undo();
    assert_eq!(world.texts(), ["intro", "Payment", "Within thirty days.", "By transfer.", "outro"]);
    assert_eq!(told(&world, "variant"), "a");
    // A longer wording adds blocks to the clause, after its last; a new title's words replace the old.
    world.run(clause::SET_CLAUSE_WORDING, &swap("One.\nTwo.\n\nFour.").with("title", word("Paying")));
    assert_eq!(world.texts(), ["intro", "Paying", "One.", "Two.", "", "Four.", "outro"]);
    assert_eq!(world.clause_of(), ["", "pay", "pay", "pay", "pay", "pay", ""]);
    assert_eq!(told(&world, "variant"), "a", "not said, the wording's name stays");
    // With the caret in the clause no name is needed; outside any clause there is nothing to do.
    world.caret(3, 0);
    world.run(clause::SET_CLAUSE_WORDING, &Args::new().with("text", word("Only.")).with("variant", word("")));
    assert_eq!(world.texts(), ["intro", "Paying", "Only.", "outro"]);
    assert_eq!(told(&world, "variant"), "");
    world.caret(0, 0);
    assert_eq!(
        world.try_run(clause::SET_CLAUSE_WORDING, &Args::new().with("text", word("x"))),
        Ok(Ran::NotApplicable)
    );
    assert_eq!(
        world.try_run(clause::SET_CLAUSE_WORDING, &swap("x").with("id", word("none"))),
        Ok(Ran::NotApplicable)
    );
    // Words are needed, and no signs that steer but line ends.
    let bad = |name: &str| Err(CommandError::BadArg(Arc::from(name)));
    assert_eq!(world.try_run(clause::SET_CLAUSE_WORDING, &Args::new().with("id", word("pay"))), bad("text"));
    assert_eq!(world.try_run(clause::SET_CLAUSE_WORDING, &swap("a\tb")), bad("text"));
    assert_eq!(
        world.try_run(clause::SET_CLAUSE_WORDING, &swap("x").with("title", word("a\nb"))),
        bad("title")
    );
    assert_eq!(world.texts(), ["intro", "Paying", "Only.", "outro"]);
    // Asked for by name: that clause, or none.
    let one = |id: &str| {
        world
            .registry
            .ask(&Name::new(clause::CLAUSES), world.doc(), &Args::new().with("id", word(id)))
            .unwrap()
            .len()
    };
    assert_eq!((one("pay"), one("other")), (1, 0));
    world.doc().check().unwrap();
    world.settle();
}

#[test]
fn what_is_picked_across_cells_is_the_cells_from_corner_to_corner() {
    let start = || {
        let mut world = World::new(sheet(260, 2000));
        world.write(&["before", "after"]);
        world.table(0, 3, 3);
        world.name_cells();
        world
    };
    let mut world = start();
    assert_eq!(world.texts(), ["before", "c1", "c2", "c3", "c4", "c5", "c6", "c7", "c8", "c9", "after"]);
    let filled = |world: &mut World| -> Vec<usize> {
        world.run(table::SET_CELL_FILL, &Args::new().with("value", int(0x00FF_00FF)));
        let has = |block: &usize| {
            let cell = world.doc().parent_of(world.block(*block)).unwrap();
            world.doc().node(cell).unwrap().attr(attr_key(&Name::new(table::FILL))).is_some()
        };
        (1..=9).filter(has).collect()
    };
    // The caret's column, from its first cell's start to its last cell's end: a command about cells
    // is about those three, and not the cells between them in reading order.
    world.caret(5, 1);
    world.run(table::PICK_COLUMN, &Args::new());
    let ends = |world: &World| {
        let selection = world.editor.selection().unwrap();
        let doc = world.doc();
        let (from, to) =
            (doc.anchor_offset(&selection.anchor).unwrap(), doc.anchor_offset(&selection.head).unwrap());
        ((from.container, from.offset), (to.container, to.offset))
    };
    assert_eq!(ends(&world), ((world.block(2), 0), (world.block(8), 2)));
    assert_eq!(filled(&mut world), [2, 5, 8]);
    // From one cell to another, whichever was picked first: the cells between them as corners.
    for (from, to) in [((1, 1), (5, 0)), ((5, 2), (1, 0)), ((2, 0), (4, 1)), ((4, 0), (2, 2))] {
        let mut world = start();
        world.across(from, to);
        assert_eq!(filled(&mut world), [1, 2, 4, 5], "{from:?} {to:?}");
    }
    // The erase key empties them, each whole, and they stay; the others keep their text.
    let mut world = start();
    world.across((3, 1), (9, 1));
    world.run(editing::DELETE_BACKWARD, &Args::new());
    assert_eq!(world.texts(), ["before", "c1", "c2", "", "c4", "c5", "", "c7", "c8", "", "after"]);
    world.doc().check().unwrap();
    // A cell that lies over others is picked whole with whatever touches it.
    let mut world = start();
    world.across((1, 0), (2, 1));
    world.run(table::MERGE_CELLS, &Args::new());
    let after = world.texts();
    let at = |text: &str| after.iter().position(|found| found == text).unwrap();
    world.across((at("c4"), 0), (at("c5"), 1));
    world.run(editing::DELETE_BACKWARD, &Args::new());
    assert_eq!(world.texts().iter().filter(|text| text.is_empty()).count(), 2, "{:?}", world.texts());
    let mut world = start();
    world.across((1, 0), (2, 1));
    world.run(table::MERGE_CELLS, &Args::new());
    world.caret(at("c8"), 1);
    world.run(table::PICK_COLUMN, &Args::new());
    world.run(editing::DELETE_BACKWARD, &Args::new());
    let left: Vec<String> = world.texts().into_iter().filter(|text| text.starts_with('c')).collect();
    assert_eq!(left, ["c3", "c6", "c9"], "a column under a cell that lies over two is picked with both");
    // From a cell beside the merged one to a cell under it: the merged cell lies half inside, so
    // it is picked whole, and with it the cell under its other half.
    let mut world = start();
    world.across((1, 0), (2, 1));
    world.run(table::MERGE_CELLS, &Args::new());
    world.across((at("c5"), 1), (at("c3"), 0));
    world.run(editing::DELETE_BACKWARD, &Args::new());
    let left: Vec<String> = world.texts().into_iter().filter(|text| text.starts_with('c')).collect();
    assert_eq!(left, ["c7", "c8", "c9"]);
    // From a cell of one table to a cell of another, what is picked is everything between them.
    let mut world = start();
    world.caret(10, 5);
    world.run(table::INSERT_TABLE, &Args::new().with("rows", int(1)).with("cols", int(2)));
    world.type_text("d1");
    let texts = world.texts();
    assert_eq!(texts[10..], ["after", "d1", "", ""]);
    world.across((9, 1), (11, 1));
    world.run(editing::DELETE_BACKWARD, &Args::new());
    assert_eq!(world.texts()[7..], ["c7", "c8", "c", "1", "", ""], "the paragraph between went, no cell did");
    // Inside one cell, and from outside a table into it, what is picked is text from one end to the other.
    let mut world = start();
    world.across((5, 0), (5, 1));
    world.run(editing::DELETE_BACKWARD, &Args::new());
    assert_eq!(world.texts()[5], "5");
    world.across((0, 3), (2, 1));
    world.run(editing::DELETE_BACKWARD, &Args::new());
    assert_eq!(world.texts()[..3], ["bef", "", "2"]);
    // Outside a table there is no column to pick.
    world.caret(0, 0);
    assert_eq!(world.try_run(table::PICK_COLUMN, &Args::new()), Ok(Ran::NotApplicable));
    world.settle();
}

#[test]
fn a_row_of_a_table_and_the_whole_table_are_picked() {
    let mut world = World::new(sheet(260, 2000));
    world.write(&["before", "after"]);
    world.table(0, 3, 2);
    world.name_cells();
    assert_eq!(world.texts(), ["before", "c1", "c2", "c3", "c4", "c5", "c6", "after"]);
    // From the second cell of the second row: the whole row, from its first cell's start to its
    // last cell's end.
    world.caret(4, 1);
    world.run(table::PICK_ROW, &Args::new());
    let picked = |world: &World| {
        let selection = world.editor.selection().unwrap();
        let doc = world.doc();
        let (from, to) =
            (doc.anchor_offset(&selection.anchor).unwrap(), doc.anchor_offset(&selection.head).unwrap());
        ((from.container, from.offset), (to.container, to.offset))
    };
    assert_eq!(picked(&world), ((world.block(3), 0), (world.block(4), 2)));
    // A command about cells is then about both, and no other.
    world.run(table::SET_CELL_FILL, &Args::new().with("value", int(0x00FF_00FF)));
    let filled: Vec<bool> = (1..=6)
        .map(|block| {
            let cell = world.doc().parent_of(world.block(block)).unwrap();
            world.doc().node(cell).unwrap().attr(attr_key(&Name::new(table::FILL))).is_some()
        })
        .collect();
    assert_eq!(filled, [false, false, true, true, false, false]);
    // The whole table: from its first cell to its last, and nothing outside it.
    world.run(table::PICK_TABLE, &Args::new());
    assert_eq!(picked(&world), ((world.block(1), 0), (world.block(6), 2)));
    // A cell with two blocks is picked to the end of its second.
    world.caret(4, 2);
    world.run(editing::SPLIT_BLOCK, &Args::new());
    world.type_text("more");
    world.run(table::PICK_ROW, &Args::new());
    assert_eq!(picked(&world), ((world.block(3), 0), (world.block(5), 4)));
    // Outside a table there is nothing to pick.
    world.caret(0, 0);
    assert_eq!(world.try_run(table::PICK_ROW, &Args::new()), Ok(Ran::NotApplicable));
    assert_eq!(world.try_run(table::PICK_TABLE, &Args::new()), Ok(Ran::NotApplicable));
}

#[test]
fn the_first_page_has_a_head_of_its_own_where_the_document_gives_it_one() {
    let mut world = World::new(sheet(260, 600));
    world.write(&[LATIN; 24]);
    world.run(document::ADD_PAGE_HEAD, &Args::new().with("text", word("HEAD")));
    world.run(document::ADD_PAGE_FOOT, &Args::new().with("text", word("FOOT")));
    let pages = world.settle();
    let geometry = world.pages.geometry();
    let (first_line, second_line) = (pieces(&pages[0], &geometry)[0].y, pieces(&pages[1], &geometry)[0].y);
    assert_eq!(first_line, second_line);
    let has = |world: &World, page: usize, text: &str| {
        lettered(&world.pages.show(page).unwrap()).into_iter().any(|run| run.3 == text)
    };
    // Blocks for the first page only stand there in place of the others; every other page is as it was.
    let first = |args: Args| args.with("first", AttrValue::Bool(true));
    world.run(document::ADD_PAGE_HEAD, &first(Args::new().with("text", word("COVER"))));
    let after = world.settle();
    assert!(has(&world, 0, "COVER") && !has(&world, 0, "HEAD") && has(&world, 0, "FOOT"));
    assert!(has(&world, 1, "HEAD") && !has(&world, 1, "COVER") && has(&world, 2, "HEAD"));
    assert_eq!(pieces(&after[1], &geometry)[0].y, second_line);
    assert_eq!(
        world.try_run(document::ADD_PAGE_HEAD, &first(Args::new())),
        Ok(Ran::NotApplicable),
        "it has one"
    );
    // A click on it puts the caret into it, not into the head of the other pages.
    let own = document::first_story(world.doc(), true).unwrap();
    let every = document::story(world.doc(), true).unwrap();
    assert_ne!(own.id(), every.id());
    let at = ed_layout::hit(&after[0], pt(40), pt(40)).unwrap();
    assert_eq!(world.doc().parent_of(at.node), Some(own.id()));
    let at = ed_layout::hit(&after[1], pt(40), pt(40)).unwrap();
    assert_eq!(world.doc().parent_of(at.node), Some(every.id()));
    // It stands as far from the sheet's edge as it says, and the text starts under it — on every
    // page alike, so that the pages have one room for their text.
    let edge = first(Args::new().with(document::STORY_EDGE, int(i64::from(pt(90).0))));
    world.run(document::SET_PAGE_HEAD, &edge);
    let lower = world.settle();
    let geometry = world.pages.geometry();
    let cover = lettered(&world.pages.show(0).unwrap()).into_iter().find(|run| run.3 == "COVER").unwrap().1;
    let head = lettered(&world.pages.show(1).unwrap()).into_iter().find(|run| run.3 == "HEAD").unwrap().1;
    assert!(cover > head.plus(pt(40)), "{cover:?} {head:?}");
    assert!(pieces(&lower[0], &geometry)[0].y > first_line.plus(pt(20)));
    assert_eq!(pieces(&lower[1], &geometry)[0].y, pieces(&lower[0], &geometry)[0].y);
    // Read as prose the head says both: what every page has, and the first page's own.
    let prose = world.registry.prose(world.doc(), sheet(260, 600));
    let head = prose.head.as_ref().unwrap();
    let said = |pieces: &[ed_api::inline::Piece]| format!("{pieces:?}");
    assert!(said(&head.pieces).contains("HEAD") && !said(&head.pieces).contains("COVER"));
    assert!(said(head.first.as_ref().unwrap()).contains("COVER"));
    assert!(prose.foot.as_ref().unwrap().first.is_none() && !head.skip_first);
    // Where the other pages' head is left off the first page, the first page's own still stands.
    world.run(document::SET_PAGE_HEAD, &Args::new().with(document::STORY_SKIP_FIRST, AttrValue::Bool(true)));
    world.settle();
    assert!(has(&world, 0, "COVER") && has(&world, 1, "HEAD"));
    // Taken away, the first page shows nothing there, as the others' head says; said no longer, their head.
    world.run(document::REMOVE_PAGE_HEAD, &first(Args::new()));
    world.settle();
    assert!(!has(&world, 0, "COVER") && !has(&world, 0, "HEAD") && has(&world, 1, "HEAD"));
    assert!(
        document::first_story(world.doc(), true).is_none() && document::story(world.doc(), true).is_some()
    );
    world.run(document::SET_PAGE_HEAD, &Args::new().with(document::STORY_SKIP_FIRST, AttrValue::Bool(false)));
    world.settle();
    assert!(has(&world, 0, "HEAD"));
    assert_eq!(world.try_run(document::REMOVE_PAGE_HEAD, &first(Args::new())), Ok(Ran::NotApplicable));
    // The first page's foot the same way; and what is no yes or no is refused.
    world.run(document::ADD_PAGE_FOOT, &first(Args::new().with("text", word("COVERFOOT"))));
    world.settle();
    assert!(has(&world, 0, "COVERFOOT") && !has(&world, 0, "FOOT") && has(&world, 1, "FOOT"));
    let bad = Err(CommandError::BadArg(Arc::from("first")));
    assert_eq!(world.try_run(document::ADD_PAGE_HEAD, &Args::new().with("first", word("yes"))), bad);
    assert_eq!(world.try_run(document::REMOVE_PAGE_FOOT, &Args::new().with("first", int(1))), bad);
    world.doc().check().unwrap();
}

#[test]
fn a_section_shows_its_own_head_or_the_one_before_it_and_even_pages_their_own() {
    let mut world = World::new(sheet(260, 300));
    world.write(&[LATIN; 36]);
    world.run(document::ADD_PAGE_HEAD, &Args::new().with("text", word("HEAD")));
    world.run(document::ADD_PAGE_FOOT, &Args::new().with("text", word("FOOT")));
    for block in [24, 12] {
        world.caret(block, 0);
        world.run(document::INSERT_SECTION, &Args::new());
    }
    let (second, third) = (world.block(12), world.block(24));
    let ends_on = |world: &mut World| -> Vec<(Option<NodeId>, Vec<String>)> {
        let pages = world.settle();
        (0..pages.len())
            .map(|page| {
                let words = lettered(&world.pages.show(page).unwrap()).into_iter().map(|run| run.3);
                let ends = words.filter(|word| word.chars().all(|c| c.is_ascii_uppercase()));
                (pages[page].section, ends.collect())
            })
            .collect()
    };
    let at = |text: &[&str]| text.iter().map(|text| (*text).to_owned()).collect::<Vec<_>>();
    // A section of its own says nothing of its ends: it shows the document's.
    let before = ends_on(&mut world);
    assert!(before.iter().any(|(section, _)| *section == Some(third)) && before.len() >= 6, "{before:?}");
    assert!(before.iter().all(|(_, ends)| *ends == at(&["HEAD", "FOOT"])), "{before:?}");
    // The second section's own head stands on its pages and on the third's, which says none.
    let own = |section: NodeId| Args::new().with("section", word(&section.to_string()));
    world.run(document::ADD_PAGE_HEAD, &own(second).with("text", word("SECOND")));
    for (section, ends) in ends_on(&mut world) {
        let head = if section.is_some() { "SECOND" } else { "HEAD" };
        assert_eq!(ends, at(&[head, "FOOT"]), "{section:?}");
    }
    assert_eq!(world.try_run(document::ADD_PAGE_HEAD, &own(second)), Ok(Ran::NotApplicable), "it has one");
    // Even pages show their own at both ends where the document says they have them: none until
    // there are, as in Word.
    world.run(document::SET_PAGE, &Args::new().with(document::EVEN_PAGES, AttrValue::Bool(true)));
    let even = ends_on(&mut world);
    assert!(even.iter().skip(1).step_by(2).all(|(_, ends)| ends.is_empty()), "{even:?}");
    world.run(
        document::ADD_PAGE_HEAD,
        &Args::new().with("even", AttrValue::Bool(true)).with("text", word("EVEN")),
    );
    for (page, (section, ends)) in ends_on(&mut world).into_iter().enumerate() {
        let odd = if section.is_some() { at(&["SECOND", "FOOT"]) } else { at(&["HEAD", "FOOT"]) };
        assert_eq!(ends, if page % 2 == 1 { at(&["EVEN"]) } else { odd }, "page {page}");
    }
    // A section's first page has its own where the section gives it one.
    let first_of_third = ends_on(&mut world).iter().position(|(section, _)| *section == Some(third)).unwrap();
    let cover = own(third).with("first", AttrValue::Bool(true)).with("text", word("THIRD"));
    world.run(document::ADD_PAGE_HEAD, &cover);
    let pages_now = ends_on(&mut world);
    assert_eq!(pages_now[first_of_third].1, at(&["THIRD", "FOOT"]));
    assert!(
        pages_now.iter().filter(|(_, ends)| ends.contains(&"THIRD".to_owned())).count() == 1,
        "{pages_now:?}"
    );
    // Even or odd, that page is the title's page: its other end is every page's, as in Word.
    let again = Args::new().with("from", word(&third.to_string())).with(document::PAGE_NUMBER_START, int(2));
    world.run(document::SET_SECTION, &again);
    let pages_now = ends_on(&mut world);
    assert_eq!(world.pages.pages()[first_of_third].shown, 2);
    assert_eq!(pages_now[first_of_third].1, at(&["THIRD", "FOOT"]));
    assert_eq!(pages_now[first_of_third + 2].1, at(&["EVEN"]));
    // Every page is as a layout made from nothing has it.
    let mut fresh = world.fresh();
    fresh.update(world.doc());
    while !fresh.run(64) {}
    for page in 0..pages_now.len() {
        assert_eq!(fresh.show(page), world.pages.show(page), "page {page}");
    }
    // Read as prose: the document's even pages, and what each section has of its own.
    let prose = world.registry.prose(world.doc(), sheet(260, 300));
    let said = |pieces: Option<&Vec<ed_api::inline::Piece>>| format!("{pieces:?}");
    assert!(prose.even_pages && said(prose.head.as_ref().unwrap().even.as_ref()).contains("EVEN"));
    let [_, two, three] = prose.sections.as_slice() else { panic!("{:?}", prose.sections) };
    assert!(said(two.head.as_ref().unwrap().every.as_ref()).contains("SECOND") && two.foot.is_none());
    let third_own = three.head.as_ref().unwrap();
    assert!(third_own.every.is_none() && said(third_own.first.as_ref()).contains("THIRD"));
    // Asked, each is told with its section and its pages.
    let told = world.registry.ask(&Name::new(document::ENDS), world.doc(), &Args::new()).unwrap();
    let of = |section: NodeId| AttrValue::Str(Arc::from(section.to_string()));
    assert!(told.iter().any(|told| told.said.get("section") == Some(&of(second))));
    assert!(told.iter().any(|told| told.said.get("even") == Some(&AttrValue::Bool(true))));
    // Taken away, the second section shows the document's head again, and so does the third.
    world.run(document::REMOVE_PAGE_HEAD, &own(second));
    assert!(
        ends_on(&mut world)
            .iter()
            .step_by(2)
            .all(|(_, ends)| ends.first().is_some_and(|head| head != "SECOND"))
    );
    // A section that goes takes its own with it.
    world.run(document::REMOVE_SECTION, &Args::new().with("id", word(&third.to_string())));
    assert!(document::own_story(world.doc(), true, document::Which::First, Some(third)).is_none());
    assert!(!ends_on(&mut world).iter().any(|(_, ends)| ends.contains(&"THIRD".to_owned())));
    // A block that starts no section is none to name; a page is no first and an even one.
    let bad = |name: &str| Err(CommandError::BadArg(Arc::from(name)));
    assert_eq!(world.try_run(document::ADD_PAGE_FOOT, &own(world.block(3))), bad("section"));
    let both = Args::new().with("first", AttrValue::Bool(true)).with("even", AttrValue::Bool(true));
    assert_eq!(world.try_run(document::ADD_PAGE_FOOT, &both), bad("even"));
    world.doc().check().unwrap();
}

#[test]
fn the_head_of_pages_is_left_off_the_first_page_where_it_says_so() {
    let mut world = World::new(sheet(260, 300));
    world.write(&[LATIN; 12]);
    world.run(document::ADD_PAGE_HEAD, &Args::new().with("text", word("HEAD")));
    world.run(document::ADD_PAGE_FOOT, &Args::new().with("text", word("FOOT")));
    let pages = world.settle();
    assert!(pages.len() >= 3);
    let shown = |world: &World, page: usize| -> Vec<String> {
        lettered(&world.pages.show(page).unwrap()).into_iter().map(|run| run.3).collect()
    };
    let has = |world: &World, page: usize, text: &str| shown(world, page).iter().any(|run| run == text);
    assert!(has(&world, 0, "HEAD") && has(&world, 0, "FOOT") && has(&world, 1, "HEAD"));
    let first_line = pieces(&pages[0], &world.pages.geometry())[0].y;
    // Said of the head: the first page shows none, the others do; the foot is on every page, and
    // the first page's text starts where it did.
    let skip = |on: bool| Args::new().with(document::STORY_SKIP_FIRST, AttrValue::Bool(on));
    world.run(document::SET_PAGE_HEAD, &skip(true));
    let after = world.settle();
    assert_eq!(after.len(), pages.len());
    assert!(!has(&world, 0, "HEAD") && has(&world, 0, "FOOT"));
    assert!(has(&world, 1, "HEAD") && has(&world, 2, "HEAD"));
    assert_eq!(pieces(&after[0], &world.pages.geometry())[0].y, first_line);
    // A click where the head would stand on the first page finds the page's own text.
    let at = ed_layout::hit(&after[0], pt(40), pt(2)).unwrap();
    assert_eq!(at.node, world.block(0));
    // Read as prose it says so, for a Word file.
    let prose = world.registry.prose(world.doc(), sheet(260, 300));
    assert!(prose.head.as_ref().unwrap().skip_first && !prose.foot.as_ref().unwrap().skip_first);
    // Said again it changes nothing; taken back, the first page shows the head again.
    assert_eq!(world.try_run(document::SET_PAGE_HEAD, &skip(true)), Ok(Ran::NotApplicable));
    world.run(document::SET_PAGE_HEAD, &skip(false));
    world.settle();
    assert!(has(&world, 0, "HEAD"));
    // How far the foot stands from the sheet's edge is set the same way.
    let before = lettered(&world.pages.show(0).unwrap()).into_iter().find(|run| run.3 == "FOOT").unwrap().1;
    world.run(document::SET_PAGE_FOOT, &Args::new().with(document::STORY_EDGE, int(i64::from(pt(10).0))));
    world.settle();
    let lower = lettered(&world.pages.show(0).unwrap()).into_iter().find(|run| run.3 == "FOOT").unwrap().1;
    assert!(lower > before, "{lower:?} {before:?}");
    // Without such blocks there is nothing to set; what is no yes or no is refused.
    world.run(document::REMOVE_PAGE_HEAD, &Args::new());
    assert_eq!(world.try_run(document::SET_PAGE_HEAD, &skip(true)), Ok(Ran::NotApplicable));
    let odd = Args::new().with(document::STORY_SKIP_FIRST, word("yes"));
    assert!(world.try_run(document::SET_PAGE_FOOT, &odd).is_err());
}

#[test]
fn an_empty_field_the_document_waits_for_stands_out() {
    let mut world = World::new(sheet(260, 2000));
    world.write(&["a ", "b ", "c "]);
    world.field(0, 2, "plain", "Plain", "text");
    world.field(1, 2, "must", "Must", "text");
    world.field(2, 2, "sign", "Sign", "signature");
    world
        .run(field::SET_FIELD, &Args::new().with("id", word("must")).with("required", AttrValue::Bool(true)));
    let colours = |world: &mut World| -> Vec<Color> {
        boxes(&paint(&world.settle()[0])).into_iter().map(|(color, _)| color).collect()
    };
    // One that may stay empty, one that must be filled, a signature: which always must.
    assert_eq!(colours(&mut world), [field::EMPTY, field::WAITED_FOR, field::WAITED_FOR]);
    // Filled, it is a filled field like any other; no longer required, an empty one like any other.
    world.fill("must", "done");
    assert_eq!(colours(&mut world), [field::EMPTY, field::FILLED, field::WAITED_FOR]);
    world.run(
        field::SET_FIELD,
        &Args::new()
            .with("id", word("must"))
            .with("value", word(""))
            .with("required", AttrValue::Bool(false)),
    );
    assert_eq!(colours(&mut world), [field::EMPTY, field::EMPTY, field::WAITED_FOR]);
}

#[test]
fn blocks_are_moved_up_and_down_among_their_neighbours() {
    let mut world = World::new(sheet(260, 2000));
    world.write(&["one", "two", "three", "four"]);
    world.run(document::ADD_PAGE_HEAD, &Args::new().with("text", word("HEAD")));
    // The caret's block goes down a place and the caret goes with it, where it was in its text.
    world.caret(0, 2);
    world.run(paragraph::MOVE_BLOCK_DOWN, &Args::new());
    assert_eq!(
        (world.texts(), world.head()),
        (vec!["two".to_owned(), "one".into(), "three".into(), "four".into()], (1, 2))
    );
    world.run(paragraph::MOVE_BLOCK_DOWN, &Args::new());
    world.run(paragraph::MOVE_BLOCK_DOWN, &Args::new());
    assert_eq!(world.texts(), ["two", "three", "four", "one"]);
    // At the end there is nowhere further down; at the start — what is not shown, the head of
    // pages, is no neighbour — nowhere further up.
    assert_eq!(world.try_run(paragraph::MOVE_BLOCK_DOWN, &Args::new()), Ok(Ran::NotApplicable));
    world.caret(0, 0);
    assert_eq!(world.try_run(paragraph::MOVE_BLOCK_UP, &Args::new()), Ok(Ran::NotApplicable));
    assert_eq!(world.texts(), ["two", "three", "four", "one"]);
    // Two blocks picked move together, in their order; one step back puts them back.
    world.across((1, 1), (2, 2));
    world.run(paragraph::MOVE_BLOCK_UP, &Args::new());
    assert_eq!(world.texts(), ["three", "four", "two", "one"]);
    world.run(paragraph::MOVE_BLOCK_DOWN, &Args::new());
    world.run(paragraph::MOVE_BLOCK_DOWN, &Args::new());
    assert_eq!(world.texts(), ["two", "one", "three", "four"]);
    world.editor.undo();
    assert_eq!(world.texts(), ["two", "three", "four", "one"]);
    // A list item takes its label along: the numbers follow the new order.
    world.list(0, list::DECIMAL);
    world.list(1, list::DECIMAL);
    world.caret(1, 0);
    world.run(paragraph::MOVE_BLOCK_UP, &Args::new());
    assert_eq!(world.texts()[..2], ["three", "two"]);
    assert_eq!(world.labels()[..2], ["1.", "2."]);
    // In a table's cell a block moves within the cell and never out of it.
    world.table(3, 1, 2);
    let cell = world.texts().iter().position(String::is_empty).unwrap();
    world.caret(cell, 0);
    world.type_text("a");
    world.run(editing::SPLIT_BLOCK, &Args::new());
    world.type_text("b");
    world.run(paragraph::MOVE_BLOCK_UP, &Args::new());
    assert_eq!(world.texts()[cell..cell + 2], ["b", "a"]);
    assert_eq!(world.try_run(paragraph::MOVE_BLOCK_UP, &Args::new()), Ok(Ran::NotApplicable));
    world.doc().check().unwrap();
    world.settle();
}

#[test]
fn a_block_is_moved_to_where_another_stands() {
    let mut world = World::new(sheet(260, 2000));
    world.write(&["one", "two", "three", "four", "five"]);
    world.run(document::ADD_PAGE_HEAD, &Args::new().with("text", word("HEAD")));
    let to =
        |block: i64, after: bool| Args::new().with("to", int(block)).with("after", AttrValue::Bool(after));
    // The caret's block goes before the fourth: the caret goes with it.
    world.caret(0, 1);
    world.run(paragraph::MOVE_BLOCK, &to(3, false));
    assert_eq!(
        (world.texts(), world.head()),
        (vec!["two".to_owned(), "three".into(), "one".into(), "four".into(), "five".into()], (2, 1))
    );
    // After the last; and back before the first.
    world.run(paragraph::MOVE_BLOCK, &to(4, true));
    assert_eq!(world.texts(), ["two", "three", "four", "five", "one"]);
    world.run(paragraph::MOVE_BLOCK, &to(0, false));
    assert_eq!(world.texts(), ["one", "two", "three", "four", "five"]);
    // Two picked blocks go together, in their order; one step back undoes the whole move.
    world.across((1, 0), (2, 1));
    world.run(paragraph::MOVE_BLOCK, &to(4, true));
    assert_eq!(world.texts(), ["one", "four", "five", "two", "three"]);
    world.editor.undo();
    assert_eq!(world.texts(), ["one", "two", "three", "four", "five"]);
    // Dropped on itself, or where it already stands, a block stays.
    world.caret(2, 0);
    for stay in [to(2, false), to(2, true), to(1, true), to(3, false)] {
        assert_eq!(world.try_run(paragraph::MOVE_BLOCK, &stay), Ok(Ran::NotApplicable));
    }
    // A block aimed at a table's cell goes beside the table, not into it; one in a cell is not
    // carried out of it.
    world.table(4, 1, 2);
    let texts = world.texts();
    let cell = texts.iter().position(String::is_empty).unwrap() as i64;
    world.caret(0, 0);
    world.run(paragraph::MOVE_BLOCK, &to(cell + 1, true));
    let after = world.texts();
    let landed = after.iter().position(|text| text == "one").unwrap();
    assert_eq!(landed as i64, cell + 1, "after both cells of the table: {after:?}");
    assert_eq!(world.doc().parent_of(world.block(landed)), Some(world.doc().root().id()));
    world.caret(cell as usize - 1, 0);
    assert_eq!(world.try_run(paragraph::MOVE_BLOCK, &to(0, false)), Ok(Ran::NotApplicable));
    // A place there is none of is refused.
    world.caret(0, 0);
    assert!(world.try_run(paragraph::MOVE_BLOCK, &to(99, false)).is_err());
    assert!(world.try_run(paragraph::MOVE_BLOCK, &Args::new()).is_err());
    world.doc().check().unwrap();
    world.settle();
}

#[test]
fn the_document_is_laid_out_to_be_read_on_a_small_screen_and_as_printed_again() {
    let mut world = World::new(sheet(260, 300));
    world.write(&[LATIN, "sign here", LATIN, LATIN]);
    world.run(document::ADD_PAGE_HEAD, &Args::new().with("text", word("HEAD")));
    world.run(document::SET_FOOTER, &Args::new().with("text", word("p {page}")));
    world.field(1, 9, "sign", "Sign", "signature");
    let far = |points: i32| int(i64::from(pt(points).0));
    world.run(field::SET_FIELD, &Args::new().with("id", word("sign")).with("x", far(150)).with("y", far(40)));
    let printed = world.settle();
    let print_sheet = world.pages.geometry();
    let texts = |world: &World, page: usize| -> Vec<String> {
        lettered(&world.pages.show(page).unwrap()).into_iter().map(|run| run.3).collect()
    };
    assert!(texts(&world, 0).contains(&"HEAD".to_owned()) && texts(&world, 0).contains(&"p 1".to_owned()));
    let line_of = |pages: &[Page], geometry: &Geometry| pieces(&pages[0], geometry)[1].fragment.size.block;
    let one_line = line_of(&printed, &print_sheet);
    // To be read: one narrow column on the sheet that was set, starting at the side the document
    // starts at, with nothing of the document's own sheet and nothing at the ends of pages.
    let narrow = Geometry {
        width: pt(160),
        height: pt(900),
        top: pt(8),
        bottom: pt(8),
        start: pt(10),
        end: pt(10),
        rtl: false,
    };
    world.pages.set_reading(true);
    world.pages.set_geometry(narrow);
    let read = world.settle();
    let sheet_now = world.pages.geometry();
    assert_eq!(sheet_now, narrow);
    assert!(world.pages.reading());
    assert!(
        !texts(&world, 0).iter().any(|text| text == "HEAD" || text.starts_with("p ")),
        "{:?}",
        texts(&world, 0)
    );
    assert_eq!(pieces(&read[0], &sheet_now)[0].y, pt(8), "the text starts at the top of the column");
    // What floats on the printed page stands on a line of its own under its paragraph's words: the
    // paragraph is taller by its box, and the box is inside the column.
    let read_line = line_of(&read, &sheet_now);
    assert!(read_line > one_line && read_line >= pt(20), "{read_line:?} {one_line:?}");
    let shown = boxes(&paint(&read[0]));
    assert_eq!(shown.len(), 1);
    assert!(shown[0].1.x >= pt(10) && shown[0].1.x.plus(shown[0].1.width) <= pt(150), "{:?}", shown[0].1);
    let words = pieces(&read[0], &sheet_now)[1].y;
    assert!(shown[0].1.y >= words.plus(pt(10)), "{:?} {words:?}", shown[0].1);
    // The document itself is as it was: not a letter, not a setting.
    assert_eq!(world.texts()[1], "sign here\u{FFFC}");
    // As printed again: the document's sheet, its head and foot, the field floating where it did.
    world.pages.set_reading(false);
    world.pages.set_geometry(sheet(260, 300));
    let again = world.settle();
    assert_eq!(world.pages.geometry(), print_sheet);
    assert_eq!(again.len(), printed.len());
    assert!(texts(&world, 0).contains(&"HEAD".to_owned()));
    assert_eq!(line_of(&again, &print_sheet), one_line);
    // A document that starts at the right is read from the right: that much of its sheet stays.
    world.run(document::SET_PAGE, &Args::new().with(document::PAGE_DIRECTION, word("rtl")));
    world.pages.set_reading(true);
    world.pages.set_geometry(narrow);
    world.pages.update(world.editor.view());
    assert_eq!(world.pages.geometry(), Geometry { rtl: true, ..narrow });
}

#[test]
fn a_field_that_floats_keeps_its_place_by_its_block_through_changes() {
    let mut world = World::new(sheet(260, 2000));
    world.write(&["first block", "the block the field belongs to", "last block"]);
    world.field(1, 4, "sign", "Sign", "signature");
    let far = |points: i32| int(i64::from(pt(points).0));
    world.run(field::SET_FIELD, &Args::new().with("id", word("sign")).with("x", far(120)).with("y", far(25)));
    // Where the field's box stands on the page, and where its block starts.
    let places = |world: &mut World| {
        let geometry = world.pages.geometry();
        let pages = world.settle();
        let rect = boxes(&paint(&pages[0]))[0].1;
        let block =
            pieces(&pages[0], &geometry).into_iter().find(|piece| piece.node == world.block(1)).unwrap();
        ((rect.x, rect.y), (block.x, block.y))
    };
    let (at, block) = places(&mut world);
    assert_eq!(at, (block.0.plus(pt(120)), block.1.plus(pt(25))));
    // Text written inside its own block, before and after the place it is anchored at, and a look
    // that makes the block's lines taller: the field does not move.
    world.caret(1, 0);
    world.type_text("More words at the very start of ");
    world.caret(1, 60);
    world.type_text(" and more at its end");
    assert_eq!(places(&mut world), (at, block), "typing in its block does not move it");
    // A block written above pushes its block down, and the field with it by exactly as much; it
    // stays as far across.
    world.caret(0, 0);
    world.run(editing::SPLIT_BLOCK, &Args::new());
    world.run(editing::SPLIT_BLOCK, &Args::new());
    let (moved, pushed) = places_after_blocks(&mut world, 3);
    assert_eq!(moved.0, at.0);
    assert_eq!(moved.1.minus(at.1), pushed.1.minus(block.1));
    assert!(pushed.1 > block.1);
    // Taken back, it is exactly where it was.
    world.editor.undo();
    world.editor.undo();
    assert_eq!(places(&mut world), (at, block));
    // The document stored and opened again — as the server keeps it — shows it at the same place:
    // nothing about where it stands is worked out anew from the page.
    let stored = world.doc().snapshot();
    let opened = Document::from_snapshot(&stored).unwrap();
    let mut pages = Paginator::new(Arc::clone(world.registry.layouts()), Policy::default(), sheet(260, 2000));
    pages.set_resources(Resources::new().with(book()));
    pages.update(&opened);
    assert!(pages.run(usize::MAX));
    let again = boxes(&paint(&pages.pages()[0]))[0].1;
    assert_eq!((again.x, again.y), at);
    // Its block split in two before its anchor: it goes with the half that holds its anchor.
    world.caret(1, 5);
    world.run(editing::SPLIT_BLOCK, &Args::new());
    let geometry = world.pages.geometry();
    let pages = world.settle();
    let rect = boxes(&paint(&pages[0]))[0].1;
    let holder = pieces(&pages[0], &geometry).into_iter().find(|piece| piece.node == world.block(2)).unwrap();
    assert_eq!((rect.x, rect.y), (holder.x.plus(pt(120)), holder.y.plus(pt(25))));
}

/// As `places` in the test above, for the field's block at another number.
fn places_after_blocks(world: &mut World, number: usize) -> ((Au, Au), (Au, Au)) {
    let geometry = world.pages.geometry();
    let pages = world.settle();
    let rect = boxes(&paint(&pages[0]))[0].1;
    let block =
        pieces(&pages[0], &geometry).into_iter().find(|piece| piece.node == world.block(number)).unwrap();
    ((rect.x, rect.y), (block.x, block.y))
}

#[test]
fn a_party_s_fields_are_settled_once_it_has_signed() {
    use ed_model::{Policy as _, Role};
    use ed_product_clm::{Seat, Seats};
    let mut world = World::new(sheet(400, 2000));
    world.write(&["on      "]);
    world.field(0, 3, "sign", "Sign", "signature");
    world.field(0, 5, "name", "Name", "text");
    world.field(0, 7, "other", "Other", "text");
    world.field(0, 9, "empty", "Empty", "text");
    let named = |id: &str| Args::new().with("id", word(id));
    for id in ["sign", "name", "empty"] {
        world.run(field::SET_FIELD, &named(id).with("party", word("buyer")));
    }
    world.run(field::SET_FIELD, &named("other").with("party", word("seller")));
    world.fill("sign", "/files/sign.png");
    world.fill("name", "Ali");
    world.fill("other", "Sara");
    let told = |world: &World, id: &str, key: &str| {
        let fields = world.registry.ask(&Name::new(field::FIELDS), world.doc(), &Args::new()).unwrap();
        let found = fields.iter().find(|told| told.said.get("id") == Some(&word(id))).unwrap();
        found.said.get(key).cloned()
    };
    assert_eq!(told(&world, "sign", "settled"), None, "only a settled field says so");
    // The buyer has signed: its filled fields are settled; the seller's, and one it left empty, not.
    world.run(field::SETTLE_FIELDS, &Args::new().with("party", word("buyer")));
    let settled = |world: &World| -> Vec<bool> {
        ["sign", "name", "other", "empty"]
            .iter()
            .map(|id| told(world, id, "settled") == Some(AttrValue::Bool(true)))
            .collect()
    };
    assert_eq!(settled(&world), [true, true, false, false]);
    assert_eq!(
        world.try_run(field::SETTLE_FIELDS, &Args::new().with("party", word("buyer"))),
        Ok(Ran::NotApplicable)
    );
    // What a settled field was filled with stands: filling it again, or emptying it, is refused.
    let bad = |name: &str| Err(CommandError::BadArg(Arc::from(name)));
    assert_eq!(world.try_run(field::SET_FIELD, &named("name").with("value", word("Omar"))), bad("value"));
    assert_eq!(world.try_run(field::SET_FIELD, &named("name").with("value", word(""))), bad("value"));
    assert_eq!(told(&world, "name", "value"), Some(word("Ali")));
    // Things about it that are not what it was filled with may still change; the seller's field fills.
    assert!(world.try_run(field::SET_FIELD, &named("name").with("name", word("Full name"))).is_ok());
    assert!(world.try_run(field::SET_FIELD, &named("other").with("value", word("Sarah"))).is_ok());
    // The buyer's own seat can no longer touch its settled fields; its empty one it still fills.
    let doc = world.doc().clone();
    let buyer = ActorId::new(20);
    let seats = Seats::new(Seat::Writer(Role::Reader)).with(buyer, Seat::Party(Arc::from("buyer")));
    let value = |id: &str, text: &str| {
        let (node, from, to) = field::find(&doc, id).unwrap();
        let key = ed_api::prop_key(&Name::new(field::VALUE), false);
        Op::SetPropsOn {
            elems: doc.ids_between(node, from, to).unwrap(),
            changes: vec![(key, Some(word(text)))],
        }
    };
    assert!(!seats.allows(buyer, &value("sign", "/files/other.png"), &doc));
    assert!(!seats.allows(buyer, &value("name", "Omar"), &doc));
    assert!(seats.allows(buyer, &value("empty", "now"), &doc));
    // And it cannot unsettle one: that is not something a party says.
    let unsettle = {
        let (node, from, to) = field::find(&doc, "name").unwrap();
        let key = ed_api::prop_key(&Name::new(field::SETTLED), false);
        Op::SetPropsOn { elems: doc.ids_between(node, from, to).unwrap(), changes: vec![(key, None)] }
    };
    assert!(!seats.allows(buyer, &unsettle, &doc));
    // Whoever writes the contract unsettles a field and fills it anew in one command, or says so first.
    let again = named("name").with("settled", AttrValue::Bool(false)).with("value", word("Omar"));
    assert!(world.try_run(field::SET_FIELD, &again).is_ok());
    assert_eq!((told(&world, "name", "value"), settled(&world)[1]), (Some(word("Omar")), false));
    // With no party named, every filled field is settled.
    world.run(field::SETTLE_FIELDS, &Args::new());
    assert_eq!(settled(&world), [true, true, true, false]);
    assert!(world.try_run(field::SETTLE_FIELDS, &Args::new().with("party", int(1))).is_err());
}

#[test]
fn three_dashes_at_the_start_of_a_paragraph_are_a_rule() {
    let mut world = World::new(sheet(260, 2000));
    world.write(&["before", "", "after"]);
    let ruled = |world: &World, block: usize| world.attr(block, rule::RULE) == Some(AttrValue::Bool(true));
    // Two dashes are two dashes; the third makes the paragraph a rule and the caret goes on below it.
    world.caret(1, 0);
    world.type_text("--");
    assert!(!ruled(&world, 1));
    world.type_text("-");
    assert_eq!(world.texts(), ["before", "", "", "after"]);
    assert!(ruled(&world, 1) && !ruled(&world, 2));
    assert_eq!(world.head(), (2, 0));
    // One step back brings the two dashes.
    world.editor.undo();
    assert_eq!((world.texts()[1].as_str(), ruled(&world, 1)), ("--", false));
    // Not where the dashes are not all there is, nor in the middle of them.
    world.caret(0, 6);
    world.type_text("---");
    assert_eq!(world.texts()[0], "before---");
    world.caret(1, 1);
    world.type_text("-");
    assert_eq!((world.texts()[1].as_str(), ruled(&world, 1)), ("---", false));
    // Three stars, or three low lines, make a rule when a space follows them; without it they
    // are signs — a line of low lines to sign on starts with three.
    for (signs, makes) in
        [("*** ", true), ("___ ", true), ("***\n", true), ("***", false), ("____", false), ("**_ ", false)]
    {
        let mut other = World::new(sheet(260, 2000));
        other.write(&["before", "", "after"]);
        other.caret(1, 0);
        for sign in signs.chars() {
            if sign == '\n' {
                other.run(editing::SPLIT_BLOCK, &Args::new());
            } else {
                other.type_text(&sign.to_string());
            }
        }
        let ruled = other.attr(1, rule::RULE) == Some(AttrValue::Bool(true));
        assert_eq!((ruled, other.texts().len()), (makes, if makes { 4 } else { 3 }), "{signs}");
        other.doc().check().unwrap();
    }
    world.doc().check().unwrap();
    world.settle();
}

#[test]
fn a_quote_is_set_in_with_a_line_down_the_side_its_lines_start_at() {
    let mut world = World::new(sheet(260, 2000));
    world.write(&["plain", "quoted", "after"]);
    let geometry = world.pages.geometry();
    let quoted = |world: &World, block: usize| world.attr(block, quote::QUOTE) == Some(AttrValue::Bool(true));
    let bars = |list: &List| -> Vec<ed_display::Rect> {
        let bar = |item: &Item| match item {
            Item::Fill { rect, color } if *color == quote::COLOR => Some(*rect),
            _ => None,
        };
        list.items.iter().filter_map(bar).collect()
    };
    world.caret(1, 2);
    world.run(quote::TOGGLE_QUOTE, &Args::new());
    assert_eq!([0, 1, 2].map(|block| quoted(&world, block)), [false, true, false]);
    // Its text starts further in, and a line as tall as the block stands in that room.
    let pages = world.settle();
    let found = pieces(&pages[0], &geometry);
    let lines = bars(&paint(&pages[0]));
    assert_eq!(lines.len(), 1);
    let row = &found[1].text.para.rows[0];
    assert_eq!(row.x, found[0].text.para.rows[0].x.plus(quote::ROOM));
    assert_eq!((lines[0].x, lines[0].width), (found[0].x.plus(quote::LINE_AT), ed_api::inline::BAR));
    assert_eq!((lines[0].y, lines[0].height), (found[1].y, found[1].text.para.height));
    // Read as prose it says so, for the files made of it.
    let prose = world.registry.prose(world.doc(), geometry).body;
    let barred: Vec<bool> = prose
        .iter()
        .map(|piece| matches!(piece, ed_api::inline::Piece::Text(passage) if passage.block.barred.is_some()))
        .collect();
    assert_eq!(barred, [false, true, false]);
    // Where lines start at the right, the line stands at the right.
    world.run(paragraph::SET_DIRECTION, &Args::new().with("value", word("rtl")));
    let pages = world.settle();
    let found = pieces(&pages[0], &geometry);
    let lines = bars(&paint(&pages[0]));
    let right = found[0].x.plus(pt(240));
    assert_eq!(lines[0].x.plus(lines[0].width), right.minus(quote::LINE_AT));
    world.run(paragraph::SET_DIRECTION, &Args::new());
    // Inside a quote the keys do what they do anywhere: one takes a letter back, the other
    // starts a new block — also at the start of a quote with words in it.
    world.caret(1, 3);
    world.run(editing::DELETE_BACKWARD, &Args::new());
    assert_eq!((world.texts()[1].as_str(), quoted(&world, 1)), ("quted", true));
    world.type_text("o");
    world.caret(1, 0);
    world.run(editing::SPLIT_BLOCK, &Args::new());
    assert_eq!(world.texts(), ["plain", "", "quoted", "after"]);
    assert!(quoted(&world, 1) && quoted(&world, 2));
    world.run(editing::DELETE_BACKWARD, &Args::new());
    world.run(editing::DELETE_BACKWARD, &Args::new());
    assert_eq!(
        (world.texts(), quoted(&world, 1)),
        (vec!["plain".to_owned(), "quoted".into(), "after".into()], true)
    );
    // The key that starts a new block goes on quoting; in a quote with nothing in it, it ends the
    // quote; the key that takes back, at a quote's start, makes the block plain with its words.
    world.caret(1, 6);
    world.run(editing::SPLIT_BLOCK, &Args::new());
    assert_eq!((world.texts().len(), quoted(&world, 2), world.head()), (4, true, (2, 0)));
    world.run(editing::SPLIT_BLOCK, &Args::new());
    assert_eq!((world.texts().len(), quoted(&world, 2), world.head()), (4, false, (2, 0)));
    world.caret(1, 0);
    world.run(editing::DELETE_BACKWARD, &Args::new());
    assert_eq!(
        (world.texts()[..2].to_vec(), quoted(&world, 1)),
        (vec!["plain".to_owned(), "quoted".into()], false)
    );
    world.run(editing::DELETE_BACKWARD, &Args::new());
    assert_eq!(world.texts()[0], "plainquoted", "plain again, the key joins it to the block before");
    // Several blocks picked are quoted together; where all are quotes already, they are plain again.
    world.editor.undo().unwrap();
    world.editor.undo().unwrap();
    world.across((0, 1), (2, 0));
    world.run(quote::TOGGLE_QUOTE, &Args::new());
    assert_eq!([0, 1, 2, 3].map(|block| quoted(&world, block)), [true, true, true, false]);
    world.run(quote::TOGGLE_QUOTE, &Args::new());
    assert_eq!([0, 1, 2, 3].map(|block| quoted(&world, block)), [false; 4]);
    // `>` and a space typed in an empty paragraph start a quote; anywhere else they are typed.
    world.caret(2, 0);
    world.type_text(">");
    world.type_text(" ");
    assert_eq!((world.texts()[2].as_str(), quoted(&world, 2), world.head()), ("", true, (2, 0)));
    world.type_text(">");
    world.type_text(" ");
    assert_eq!((world.texts()[2].as_str(), quoted(&world, 2)), ("> ", true));
    world.caret(0, 5);
    world.type_text(">");
    world.type_text(" ");
    assert_eq!((world.texts()[0].as_str(), quoted(&world, 0)), ("plain> ", false));
    // Brought from elsewhere a quote is a quote; what is no yes or no is refused.
    world.caret(3, 5);
    world.run(editing::SPLIT_BLOCK, &Args::new());
    let content = |quote: AttrValue| {
        brought(&[("n", int(1)), ("0.quote", quote), ("0.n", int(1)), ("0.0.text", word("q"))])
    };
    let refused = Err(CommandError::BadArg(Arc::from("0.quote")));
    assert_eq!(world.try_run(paste::PASTE, &content(word("yes"))), refused);
    assert_eq!((world.texts()[4].as_str(), quoted(&world, 4)), ("", false));
    world.run(paste::PASTE, &content(AttrValue::Bool(true)));
    assert_eq!((world.texts()[4].as_str(), quoted(&world, 4)), ("q", true));
    // What is brought into it plain makes an empty quote plain.
    world.run(editing::SPLIT_BLOCK, &Args::new());
    world.run(paste::PASTE, &content(AttrValue::Bool(false)));
    assert_eq!((world.texts()[5].as_str(), quoted(&world, 5)), ("q", false));
    world.doc().check().unwrap();
    world.settle();
}

#[test]
fn text_made_code_is_set_in_a_family_of_one_width_on_grey() {
    let mut world = World::new(sheet(260, 2000));
    world.write(&["run cargo test now", "after"]);
    world.pick(0, 4, 14);
    world.run(marks::TOGGLE_CODE, &Args::new());
    // The stretches of the first block as prose reads them: text, first family, what is behind.
    let looks = |world: &World| -> Vec<(String, Option<String>, Option<u32>)> {
        let prose = world.registry.prose(world.doc(), world.pages.geometry()).body;
        let Some(ed_api::inline::Piece::Text(passage)) = prose.first() else { panic!("a block of text") };
        passage
            .text
            .iter()
            .map(|stretch| {
                let family = stretch.look.families.first().map(ToString::to_string);
                (stretch.text.to_string(), family, stretch.look.highlight.map(|behind| behind.0))
            })
            .collect()
    };
    let plain = |text: &str| {
        (
            text.to_owned(),
            ed_api::inline::TextStyle::default().families.first().map(ToString::to_string),
            None,
        )
    };
    let code = |text: &str, behind: u32| (text.to_owned(), Some(marks::CODE_FAMILY.to_owned()), Some(behind));
    assert_eq!(looks(&world), [plain("run "), code("cargo test", marks::CODE_BEHIND), plain(" now")]);
    // A colour behind that the text says for itself has the last word; the family stays.
    world.pick(0, 4, 9);
    world.run(marks::SET_HIGHLIGHT, &Args::new().with("value", int(0xFFFF_00FF)));
    assert_eq!(
        looks(&world),
        [plain("run "), code("cargo", 0xFFFF_00FF), code(" test", marks::CODE_BEHIND), plain(" now")]
    );
    world.run(marks::SET_HIGHLIGHT, &Args::new());
    // Made code again, it is plain; brought from elsewhere as code, it is code.
    world.pick(0, 4, 14);
    world.run(marks::TOGGLE_CODE, &Args::new());
    assert_eq!(looks(&world), [plain("run cargo test now")]);
    world.caret(0, 18);
    let content = |code: AttrValue| {
        brought(&[("n", int(1)), ("0.n", int(1)), ("0.0.text", word("!x")), ("0.0.code", code)])
    };
    assert_eq!(
        world.try_run(paste::PASTE, &content(int(1))),
        Err(CommandError::BadArg(Arc::from("0.0.code")))
    );
    world.run(paste::PASTE, &content(AttrValue::Bool(true)));
    assert_eq!(looks(&world), [plain("run cargo test now"), code("!x", marks::CODE_BEHIND)]);
    world.doc().check().unwrap();
    world.settle();
}

#[test]
fn a_table_says_the_room_around_it_and_in_its_cells() {
    let mut world = World::new(sheet(260, 2000));
    world.write(&["before", "after"]);
    world.table(0, 2, 2);
    world.name_cells();
    let geometry = world.pages.geometry();
    // Where the blocks stand: before, the four cells, after.
    let tops = |world: &mut World| {
        let pages = world.settle();
        pieces(&pages[0], &geometry).iter().map(|piece| piece.y).collect::<Vec<_>>()
    };
    let usual = tops(&mut world);
    let line = usual[3].minus(usual[1]).minus(table::PAD_V.times(2));
    world.caret(1, 0);
    let room = |pad: i32, before: i32, after: i32| {
        Args::new()
            .with("pad-down", int(i64::from(pt(pad).0)))
            .with("before", int(i64::from(pt(before).0)))
            .with("after", int(i64::from(pt(after).0)))
    };
    world.run(table::SET_TABLE_ROOM, &room(10, 20, 0));
    let said = tops(&mut world);
    // The first cell's text: under the block before, the table's room, and the cell's own.
    let first_row =
        usual[0].plus(usual[1].minus(usual[0]).minus(pt(6)).minus(table::PAD_V)).plus(pt(20)).plus(pt(10));
    assert_eq!(said[1], first_row);
    assert_eq!(said[3], said[1].plus(line).plus(pt(20)), "a row is its text and the room above and below it");
    // No room under the table: what follows stands right under its last row.
    assert_eq!(
        said[5].minus(said[3]),
        usual[5].minus(usual[3]).plus(pt(10).minus(table::PAD_V)).minus(pt(6))
    );
    // Read as prose, for the files: the room in its cells.
    let prose = world.registry.prose(world.doc(), geometry).body;
    let Some(ed_api::inline::Piece::Grid(grid)) = prose.get(1) else { panic!("a table") };
    assert_eq!(grid.pad_down, pt(10));
    assert_eq!((grid.space_before, grid.space_after), (pt(20), pt(0)));
    assert_eq!(grid.default_line, ed_product_clm::TABLE_LINES);
    assert_eq!(grid.rule_inset.times(2), table::RULE);
    // Nothing said takes a setting away; outside a table there is nothing to do; a length that is
    // none is refused.
    world.run(
        table::SET_TABLE_ROOM,
        &Args::new()
            .with("pad-down", AttrValue::Null)
            .with("before", AttrValue::Null)
            .with("after", AttrValue::Null),
    );
    assert_eq!(tops(&mut world), usual);
    assert_eq!(world.try_run(table::SET_TABLE_ROOM, &Args::new()), Ok(Ran::NotApplicable));
    let bad = Args::new().with("before", int(-1));
    assert_eq!(world.try_run(table::SET_TABLE_ROOM, &bad), Err(CommandError::BadArg(Arc::from("before"))));
    world.caret(0, 0);
    assert_eq!(world.try_run(table::SET_TABLE_ROOM, &room(1, 1, 1)), Ok(Ran::NotApplicable));
}

#[test]
fn tabs_go_to_the_stops_a_block_says() {
    let mut world = World::new(sheet(260, 2000));
    world.write(&["ab\tcd\tef", "after"]);
    let geometry = world.pages.geometry();
    // Where the letters of the first line stand from its start, and how wide each is; the tabs
    // dots lead over; the dots drawn on the page.
    let line = |world: &mut World| {
        let pages = world.settle();
        let found = pieces(&pages[0], &geometry);
        let row = &found[0].text.para.rows[0];
        let mut seen: Vec<(usize, Au, Au)> =
            row.line.seen.iter().map(|seen| (seen.cluster, seen.x, seen.width)).collect();
        seen.sort_by_key(|(cluster, ..)| *cluster);
        let dots = paint(&pages[0]).items.iter().filter(|item| matches!(item, Item::Fill { rect, .. } if rect.width == Au(48) && rect.height == Au(48))).count();
        (seen, row.line.dotted.clone(), dots)
    };
    let stops = |world: &mut World, said: &str| {
        world.run(paragraph::SET_TABS, &Args::new().with("value", word(said)));
    };
    // No stop said: one every 36 points.
    let (seen, dotted, dots) = line(&mut world);
    assert_eq!((seen[3].1, seen[6].1, dotted.len(), dots), (pt(36), pt(72), 0, 0));
    // A stop text starts at, and one it ends at with dots leading up to it.
    world.caret(0, 0);
    stops(&mut world, "6400:s;12800:e:d");
    let (seen, dotted, dots) = line(&mut world);
    assert_eq!(seen[3].1, pt(100));
    assert_eq!(seen[7].1.plus(seen[7].2), pt(200), "the last letter ends at the stop");
    assert_eq!(dotted, [5]);
    assert!(dots > 5, "{dots} dots");
    // Past the last stop a tab goes on to the next of the usual ones.
    stops(&mut world, "640:s");
    let (seen, ..) = line(&mut world);
    assert_eq!((seen[3].1, seen[6].1), (pt(36), pt(72)));
    // Text stands with its middle at a stop.
    stops(&mut world, "6400:c");
    let (seen, ..) = line(&mut world);
    let middle = seen[3].1.plus(Au(i32::midpoint(seen[3].2.0, seen[4].2.0)));
    assert!((middle.0 - pt(100).0).abs() <= 1, "{middle:?}");
    // Stops are counted from the edge the block's lines start at, whatever sets its text in.
    stops(&mut world, "6400:s");
    world.run(paragraph::SET_INDENT, &Args::new().with(paragraph::INDENT_START, int(i64::from(pt(20).0))));
    let (seen, ..) = line(&mut world);
    assert_eq!(seen[3].1, pt(80));
    // Text that does not fit before the stop it ends at stands after what is before it.
    world.run(paragraph::SET_INDENT, &Args::new().with(paragraph::INDENT_START, AttrValue::Null));
    // Where the lines after the first start is a stop for the first line, nearer than the usual ones.
    world.run(paragraph::SET_TABS, &Args::new());
    world.run(paragraph::SET_INDENT, &Args::new().with(paragraph::HANGING, int(i64::from(pt(30).0))));
    let (seen, ..) = line(&mut world);
    assert_eq!((seen[3].1, seen[6].1), (pt(30), pt(72)));
    world.run(paragraph::SET_INDENT, &Args::new().with(paragraph::HANGING, AttrValue::Null));
    stops(&mut world, "1280:e");
    let (seen, ..) = line(&mut world);
    assert_eq!(seen[3].1, seen[1].1.plus(seen[1].2), "the tab has no room");
    // Read as prose the block says its stops, for the files; nothing said takes them away.
    stops(&mut world, "6400:s;12800:e:d");
    let prose = world.registry.prose(world.doc(), geometry).body;
    let Some(ed_api::inline::Piece::Text(passage)) = prose.first() else { panic!("a block of text") };
    let said: Vec<_> = passage.block.tabs.stops().map(|stop| (stop.at, stop.dots)).collect();
    assert_eq!(said, [(pt(100), false), (pt(200), true)]);
    world.run(paragraph::SET_TABS, &Args::new());
    assert_eq!(world.attr(0, paragraph::TABS), None);
    // What says no stops is refused.
    for said in
        ["", "x", "0:s", "6400", "6400:q", "6400:s:x", "6400:s:d:d", "1:s;2:s;3:s;4:s;5:s;6:s;7:s;8:s;9:s"]
    {
        let refused = world.try_run(paragraph::SET_TABS, &Args::new().with("value", word(said)));
        assert_eq!(refused, Err(CommandError::BadArg(Arc::from("value"))), "{said}");
    }
    world.doc().check().unwrap();
}

#[test]
fn bold_is_toggled_as_it_is_seen_in_a_title_whose_text_is_bold_of_itself() {
    let mut world = World::new(sheet(260, 2000));
    world.write(&["Title here", "plain here"]);
    world.caret(0, 0);
    world.run(heading::SET_HEADING, &Args::new().with("level", int(1)));
    // Which stretches of a block are bold, as they are read.
    let bold = |world: &World, block: usize| -> Vec<(String, bool)> {
        let prose = world.registry.prose(world.doc(), world.pages.geometry()).body;
        let Some(ed_api::inline::Piece::Text(passage)) = prose.get(block) else { panic!("a block of text") };
        passage.text.iter().map(|stretch| (stretch.text.to_string(), stretch.look.bold)).collect()
    };
    let part = |text: &str, bold: bool| (text.to_owned(), bold);
    assert_eq!(bold(&world, 0), [part("Title here", true)]);
    // In the title, toggling makes the word plain: it says it is not bold.
    world.pick(0, 0, 5);
    world.run(marks::TOGGLE_BOLD, &Args::new());
    assert_eq!(bold(&world, 0), [part("Title", false), part(" here", true)]);
    assert_eq!(
        world.doc().inherited_at(world.block(0), 2).unwrap().get(marks::key(marks::BOLD)),
        Some(&AttrValue::Bool(false))
    );
    // Toggled again it is bold as the title is, and says nothing.
    world.run(marks::TOGGLE_BOLD, &Args::new());
    assert_eq!(bold(&world, 0), [part("Title here", true)]);
    assert_eq!(world.doc().inherited_at(world.block(0), 2).unwrap().get(marks::key(marks::BOLD)), None);
    // Part plain and part bold picked together: all bold first.
    world.pick(0, 0, 5);
    world.run(marks::TOGGLE_BOLD, &Args::new());
    world.pick(0, 3, 8);
    world.run(marks::TOGGLE_BOLD, &Args::new());
    assert_eq!(bold(&world, 0), [part("Tit", false), part("le here", true)]);
    // In a paragraph it is as it was: bold says so, plain says nothing.
    world.pick(1, 0, 5);
    world.run(marks::TOGGLE_BOLD, &Args::new());
    assert_eq!(bold(&world, 1), [part("plain", true), part(" here", false)]);
    world.run(marks::TOGGLE_BOLD, &Args::new());
    assert_eq!(bold(&world, 1), [part("plain here", false)]);
    assert_eq!(world.doc().inherited_at(world.block(1), 2).unwrap().get(marks::key(marks::BOLD)), None);
    world.doc().check().unwrap();
}

#[test]
fn text_is_set_small_above_or_below_its_line() {
    let mut world = World::new(sheet(260, 2000));
    world.write(&["E = mc2 and H2O", "after"]);
    let geometry = world.pages.geometry();
    // The look of each stretch of the first block: its text, its size, how far above the line.
    let looks = |world: &World| -> Vec<(String, Au, Au)> {
        let prose = world.registry.prose(world.doc(), world.pages.geometry()).body;
        let Some(ed_api::inline::Piece::Text(passage)) = prose.first() else { panic!("a block of text") };
        passage.text.iter().map(|part| (part.text.to_string(), part.look.size, part.look.rise)).collect()
    };
    world.pick(0, 6, 7);
    world.run(marks::SET_RAISE, &Args::new().with("value", word(marks::SUPER)));
    world.pick(0, 13, 14);
    world.run(marks::SET_RAISE, &Args::new().with("value", word(marks::SUB)));
    let part = |text: &str, size: i32, rise: i32| (text.to_owned(), Au(size), Au(rise));
    let whole = pt(12).0;
    assert_eq!(
        looks(&world),
        [
            part("E = mc", whole, 0),
            part("2", whole * 2 / 3, whole / 3),
            part(" and H", whole, 0),
            part("2", whole * 2 / 3, -(whole / 6)),
            part("O", whole, 0)
        ]
    );
    // On the page the raised figure's glyph stands above the baseline of its line, the lowered one below.
    let pages = world.settle();
    let list = paint(&pages[0]);
    let mut tops: Vec<(Au, Au)> = Vec::new();
    for item in &list.items {
        if let Item::Glyphs { glyphs, y, size, .. } = item {
            for glyph in glyphs {
                tops.push((*size, y.plus(glyph.y)));
            }
        }
    }
    let line = tops.iter().find(|(size, _)| *size == pt(12)).unwrap().1;
    let small: Vec<Au> =
        tops.iter().filter(|(size, _)| *size == Au(whole * 2 / 3)).map(|(_, y)| *y).take(2).collect();
    assert_eq!(small, [line.minus(Au(whole / 3)), line.plus(Au(whole / 6))]);
    // Nothing said sets the text on its line again; what is neither is refused; brought from
    // elsewhere it is what it was.
    world.pick(0, 6, 7);
    world.run(marks::SET_RAISE, &Args::new());
    assert_eq!(looks(&world)[0], part("E = mc2 and H", whole, 0));
    let bad = world.try_run(marks::SET_RAISE, &Args::new().with("value", word("up")));
    assert_eq!(bad, Err(CommandError::BadArg(Arc::from("value"))));
    world.caret(1, 5);
    let content =
        brought(&[("n", int(1)), ("0.n", int(1)), ("0.0.text", word("1")), ("0.0.raise", word("super"))]);
    world.run(paste::PASTE, &content);
    let prose = world.registry.prose(world.doc(), geometry).body;
    let Some(ed_api::inline::Piece::Text(passage)) = prose.get(1) else { panic!("a block of text") };
    assert_eq!(passage.text.last().map(|part| part.look.rise), Some(Au(whole / 3)));
    world.doc().check().unwrap();
}

#[test]
fn a_block_has_a_colour_behind_it_and_lines_along_its_edges() {
    let mut world = World::new(sheet(260, 2000));
    world.write(&["plain", "boxed", "after"]);
    let geometry = world.pages.geometry();
    let (grey, red) = (0xEEEE_EEFF_i64, 0xCC00_00FF_i64);
    world.caret(1, 0);
    world.run(paragraph::SET_BLOCK_FILL, &Args::new().with("value", int(grey)));
    world.run(paragraph::SET_BLOCK_EDGES, &Args::new().with("value", word("tbs")).with("color", int(red)));
    // The fills of a colour drawn on the first page.
    let drawn = |world: &mut World, color: i64| -> Vec<ed_display::Rect> {
        let pages = world.settle();
        let fill = |item: &Item| match item {
            Item::Fill { rect, color: found } if i64::from(found.0) == color => Some(*rect),
            _ => None,
        };
        paint(&pages[0]).items.iter().filter_map(fill).collect()
    };
    let pages = world.settle();
    let found = pieces(&pages[0], &geometry);
    let (top, tall, left) = (found[1].y, found[1].text.para.height, found[0].x);
    // The colour is behind the whole block, across the text area.
    assert_eq!(drawn(&mut world, grey), [ed_display::Rect { x: left, y: top, width: pt(240), height: tall }]);
    // A line above it, one below it, one at the side its lines start at: none where they end.
    let thin = ed_api::inline::RULE;
    let lines = drawn(&mut world, red);
    assert_eq!(
        lines,
        [
            ed_display::Rect { x: left, y: top, width: pt(240), height: thin },
            ed_display::Rect { x: left, y: top.plus(tall).minus(thin), width: pt(240), height: thin },
            ed_display::Rect { x: left, y: top, width: thin, height: tall },
        ]
    );
    // Where lines start at the right, that side's line is at the right.
    world.run(paragraph::SET_DIRECTION, &Args::new().with("value", word("rtl")));
    let lines = drawn(&mut world, red);
    assert_eq!(lines[2].x, left.plus(pt(240)).minus(thin));
    world.run(paragraph::SET_DIRECTION, &Args::new());
    // Read as prose the block says both, for the files.
    let prose = world.registry.prose(world.doc(), geometry).body;
    let Some(ed_api::inline::Piece::Text(passage)) = prose.get(1) else { panic!("a block of text") };
    assert_eq!(passage.block.fill.map(|fill| i64::from(fill.0)), Some(grey));
    assert_eq!(passage.block.edges.map(|(color, which)| (i64::from(color.0), which)), Some((red, 1 | 2 | 4)));
    // No colour said, the lines are black; nothing said takes each away, and the colour with the lines.
    world.run(paragraph::SET_BLOCK_EDGES, &Args::new().with("value", word("e")));
    assert_eq!((drawn(&mut world, red).len(), world.attr(1, paragraph::EDGE_COLOR)), (0, None));
    world.run(paragraph::SET_BLOCK_EDGES, &Args::new().with("color", int(red)));
    assert_eq!((world.attr(1, paragraph::BLOCK_EDGES), world.attr(1, paragraph::EDGE_COLOR)), (None, None));
    world.run(paragraph::SET_BLOCK_FILL, &Args::new());
    assert_eq!(drawn(&mut world, grey), []);
    // What names no edges, or one twice, and what is no colour, is refused.
    let bad = |world: &mut World, name: &str, args: Args, arg: &str| {
        assert_eq!(world.try_run(name, &args), Err(CommandError::BadArg(Arc::from(arg))));
    };
    for said in ["", "x", "tt", "tbsex"] {
        bad(&mut world, paragraph::SET_BLOCK_EDGES, Args::new().with("value", word(said)), "value");
    }
    bad(
        &mut world,
        paragraph::SET_BLOCK_EDGES,
        Args::new().with("value", word("t")).with("color", int(-1)),
        "color",
    );
    bad(&mut world, paragraph::SET_BLOCK_FILL, Args::new().with("value", word("grey")), "value");
    world.doc().check().unwrap();
}

/// Content to put in, said as the command is told it: named values.
fn brought(pairs: &[(&str, AttrValue)]) -> Args {
    pairs.iter().fold(Args::new(), |args, (name, value)| args.with(name, value.clone()))
}

#[test]
fn content_brought_from_elsewhere_goes_in_with_its_looks_and_kinds() {
    let yes = AttrValue::Bool(true);
    let start = || {
        let mut world = World::new(sheet(260, 4000));
        world.write(&["hello world", "after"]);
        world
    };
    let looks =
        |world: &World| format!("{:?}", world.registry.prose(world.doc(), world.pages.geometry()).body);
    // One block of text goes into the caret's block, with its own looks and not those beside it.
    let mut world = start();
    world.pick(0, 0, 5);
    world.run(marks::TOGGLE_ITALIC, &Args::new());
    world.caret(0, 5);
    let one = brought(&[
        ("n", int(1)),
        ("0.n", int(2)),
        ("0.0.text", word(" big")),
        ("0.0.bold", yes.clone()),
        ("0.0.color", int(0xAA00_00FF)),
        ("0.1.text", word(" red")),
        ("0.1.link", word("https://example.com/a")),
    ]);
    world.run(paste::PASTE, &one);
    assert_eq!(
        (world.texts(), world.head()),
        (vec!["hello big red world".to_owned(), "after".to_owned()], (0, 13))
    );
    world.settle();
    let found = world.registry.landmarks(world.doc(), &world.pages);
    assert_eq!(found.links.len(), 1);
    let said = looks(&world);
    assert!(said.contains(r#"text: " big""#) && said.contains("bold: true"), "{said}");
    assert_eq!(
        said.matches("italic: true").count(),
        1,
        "what is brought is not slanted as the text before it"
    );
    // One step back takes all of it out.
    world.editor.undo().unwrap();
    assert_eq!(world.texts(), ["hello world", "after"]);
    // Several blocks: the first ends the caret's block, each other is a block of its own kind, and
    // what stood after the caret ends the last.
    let mut world = start();
    world.caret(0, 6);
    let several = brought(&[
        ("n", int(4)),
        ("0.n", int(1)),
        ("0.0.text", word("A")),
        ("1.kind", word("h")),
        ("1.level", int(2)),
        ("1.align", word("center")),
        ("1.n", int(1)),
        ("1.0.text", word("Title")),
        ("2.list", word("bullet")),
        ("2.depth", int(1)),
        ("2.dir", word("rtl")),
        ("2.n", int(1)),
        ("2.0.text", word("one")),
        ("3.kind", word("p")),
        ("3.n", int(1)),
        ("3.0.text", word("Z")),
    ]);
    world.run(paste::PASTE, &several);
    assert_eq!(world.texts(), ["hello A", "Title", "one", "Zworld", "after"]);
    assert_eq!(world.head(), (3, 1));
    let title = kind_id(&Name::new(heading::NODE));
    let kind_of = |world: &World, block: usize| world.doc().node(world.block(block)).unwrap().kind();
    assert_eq!([0, 1, 2, 3].map(|block| kind_of(&world, block) == title), [false, true, false, false]);
    assert_eq!(
        (world.attr(1, heading::LEVEL), world.attr(1, paragraph::ALIGN)),
        (Some(int(2)), Some(word("center")))
    );
    assert_eq!(world.attr(2, list::LIST), Some(word("bullet")));
    assert_eq!(
        (world.attr(2, list::LEVEL), world.attr(2, paragraph::DIRECTION)),
        (Some(int(1)), Some(word("rtl")))
    );
    // The block after an item of a list is no item, and no title's settings stay on a paragraph.
    assert_eq!(
        [world.attr(3, list::LIST), world.attr(3, list::LEVEL), world.attr(3, paragraph::DIRECTION)],
        [None, None, None]
    );
    assert_eq!([world.attr(3, heading::LEVEL), world.attr(2, paragraph::ALIGN)], [None, None]);
    world.doc().check().unwrap();
    world.settle();
    // An empty block takes the kind of what is brought; what is picked goes first.
    let mut world = start();
    world.caret(1, 5);
    world.run(editing::SPLIT_BLOCK, &Args::new());
    let headed = brought(&[
        ("n", int(1)),
        ("0.kind", word("h")),
        ("0.level", int(1)),
        ("0.n", int(1)),
        ("0.0.text", word("T")),
    ]);
    world.run(paste::PASTE, &headed);
    assert_eq!((world.texts()[2].as_str(), kind_of(&world, 2) == title), ("T", true));
    world.pick(0, 6, 11);
    world.run(paste::PASTE, &brought(&[("n", int(1)), ("0.n", int(1)), ("0.0.text", word("there"))]));
    assert_eq!(world.texts()[0], "hello there");
    assert_ne!(kind_of(&world, 0), title);
    // A title brought into a block with text is words in that block, which keeps its kind.
    world.caret(0, 5);
    world.run(paste::PASTE, &headed);
    assert_eq!(world.texts()[0], "helloT there");
    assert!(kind_of(&world, 0) != title, "a block with text keeps its kind");
    world.editor.undo().unwrap();
    // A picture is brought as a picture: where it is had from, how large, what it shows.
    world.caret(0, 5);
    let pictured = brought(&[
        ("n", int(1)),
        ("0.n", int(2)),
        ("0.0.image", word("/files/seal.png")),
        ("0.0.width", int(40 * 64)),
        ("0.0.height", int(20 * 64)),
        ("0.0.alt", word("The seal")),
        ("0.1.text", word("!")),
    ]);
    world.run(paste::PASTE, &pictured);
    assert_eq!(world.texts()[0], "hello\u{FFFC}! there");
    let found = world.registry.ask(&Name::new(image::IMAGES), world.doc(), &Args::new()).unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].said.get("src"), Some(&word("/files/seal.png")));
    assert_eq!(found[0].said.get("alt"), Some(&word("The seal")));
    world.editor.undo().unwrap();
    // A block with no text at all is an empty block.
    world.caret(0, 5);
    world.run(paste::PASTE, &brought(&[("n", int(3)), ("2.n", int(1)), ("2.0.text", word("!"))]));
    assert_eq!(world.texts()[..3], ["hello", "", "! there"]);
    world.editor.undo().unwrap();
    // A block brought may say the name it is known by, unless a block has that name already.
    world.caret(0, 5);
    let named = |second: &str| {
        brought(&[
            ("n", int(3)),
            ("1.n", int(1)),
            ("1.0.text", word("one")),
            ("1.ref", word("contents-0")),
            ("2.n", int(1)),
            ("2.0.text", word("two")),
            ("2.ref", word(second)),
        ])
    };
    world.run(paste::PASTE, &named("contents-0"));
    let refs: Vec<_> = (0..4).map(|at| world.attr(at, paragraph::REF)).collect();
    assert_eq!(refs, [None, Some(word("contents-0")), None, None]);
    world.editor.undo().unwrap();
    assert_eq!(world.try_run(paste::PASTE, &named("")), Err(CommandError::BadArg(Arc::from("2.ref"))));
    world.doc().check().unwrap();
}

#[test]
fn content_is_put_in_blocks_of_its_own_after_a_block_that_is_named() {
    let mut world = World::new(sheet(260, 4000));
    world.write(&["one", "two", "three"]);
    world.caret(1, 0);
    world.run(paragraph::SET_REF, &Args::new().with("value", word("second")));
    world.caret(2, 2);
    let content = |text: &str| {
        vec![
            ("n", int(2)),
            ("0.kind", word("h")),
            ("0.level", int(2)),
            ("0.n", int(1)),
            ("0.0.text", word(text)),
            ("1.list", word("bullet")),
            ("1.n", int(1)),
            ("1.0.text", word("a point")),
        ]
    };
    // After the block of that name: a title and an item, each a block, and the caret where it was.
    let mut after = content("Added");
    after.extend([("after", word("second")), ("ref", word("added"))]);
    world.run(paste::PASTE, &brought(&after));
    assert_eq!(world.texts(), ["one", "two", "Added", "a point", "three"]);
    assert_eq!(world.head(), (4, 2));
    let kind = |world: &World, block: usize| world.doc().node(world.block(block)).unwrap().kind();
    assert_eq!(kind(&world, 2), kind_id(&Name::new(heading::NODE)));
    assert_eq!(paragraph::find(world.doc(), "added"), Some(world.block(2)));
    // One step back takes all of it out.
    world.editor.undo().unwrap();
    assert_eq!(world.texts(), ["one", "two", "three"]);
    // After the last block, by `true`; after a block by its own id; with no caret anywhere.
    let mut last = content("Last");
    last.push(("after", AttrValue::Bool(true)));
    world.editor.select(None);
    world.run(paste::PASTE, &brought(&last));
    assert_eq!(world.texts(), ["one", "two", "three", "Last", "a point"]);
    let id = world.block(0).to_string();
    let mut first = content("First");
    first.push(("after", word(&id)));
    world.run(paste::PASTE, &brought(&first));
    assert_eq!(world.texts()[..3], ["one", "First", "a point"]);
    // A table alone leaves no empty block before it.
    let blocks = world.texts().len();
    let table = [
        ("n", int(1)),
        ("0.kind", word("table")),
        ("0.rows", int(1)),
        ("0.cols", int(1)),
        ("0.0.0.n", int(1)),
        ("0.0.0.0.n", int(1)),
        ("0.0.0.0.0.text", word("cell")),
        ("after", word("second")),
    ];
    world.run(paste::PASTE, &brought(&table));
    assert_eq!(world.texts().len(), blocks + 1, "{:?}", world.texts());
    // Words brought after a table are a block of their own: the block that stood there keeps
    // its words and the name it is known by.
    world.caret(world.texts().iter().position(|text| text == "three").unwrap(), 0);
    world.run(paragraph::SET_REF, &Args::new().with("value", word("third")));
    let mut mixed = table.to_vec();
    mixed[0] = ("n", int(2));
    mixed.extend([("1.n", int(1)), ("1.0.text", word("words"))]);
    let count = world.texts().len();
    world.run(paste::PASTE, &brought(&mixed));
    let texts = world.texts();
    assert_eq!(texts.len(), count + 2, "{texts:?}");
    let third = paragraph::find(world.doc(), "third").unwrap();
    assert_eq!(world.doc().text(third).unwrap(), "three");
    let at = texts.iter().position(|text| text == "words").unwrap();
    assert_eq!(texts[at - 1], "cell", "{texts:?}");
    // The document's last block is the last before the words of its notes; none of those is a
    // place to put content after.
    world.caret(0, 3);
    world.run(ed_product_clm::note::INSERT_NOTE, &Args::new().with("text", word("noted")));
    let mut last = content("At the end");
    last.push(("after", AttrValue::Bool(true)));
    world.run(paste::PASTE, &brought(&last));
    let texts = world.texts();
    let (end, note_at) = (
        texts.iter().position(|text| text == "At the end").unwrap(),
        texts.iter().position(|text| text == "noted").unwrap(),
    );
    assert!(end < note_at, "{texts:?}");
    let id = world.block(note_at).to_string();
    let mut among = content("x");
    among.push(("after", word(&id)));
    assert_eq!(
        world.try_run(paste::PASTE, &brought(&among)).err(),
        Some(CommandError::BadArg(Arc::from("after")))
    );
    // A block nobody knows, a name that is taken, and nothing to put: refused or nothing done.
    let bad = |name: &str| Some(CommandError::BadArg(Arc::from(name)));
    let mut nowhere = content("x");
    nowhere.push(("after", word("nobody")));
    assert_eq!(world.try_run(paste::PASTE, &brought(&nowhere)).err(), bad("after"));
    let mut taken = content("x");
    taken.extend([("after", word("second")), ("ref", word("second"))]);
    assert_eq!(world.try_run(paste::PASTE, &brought(&taken)).err(), bad("ref"));
    world.settle();
}

#[test]
fn a_table_brought_from_elsewhere_goes_in_after_the_carets_block() {
    let mut world = World::new(sheet(260, 4000));
    world.write(&["before", "after"]);
    world.caret(0, 3);
    let content = brought(&[
        ("n", int(3)),
        ("0.n", int(1)),
        ("0.0.text", word("x")),
        ("1.kind", word("table")),
        ("1.rows", int(2)),
        ("1.cols", int(2)),
        ("1.0.0.n", int(1)),
        ("1.0.0.0.n", int(1)),
        ("1.0.0.0.0.text", word("a")),
        ("1.0.0.0.0.bold", AttrValue::Bool(true)),
        ("1.0.1.n", int(2)),
        ("1.0.1.0.n", int(1)),
        ("1.0.1.0.0.text", word("b")),
        ("1.0.1.1.kind", word("h")),
        ("1.0.1.1.level", int(3)),
        ("1.0.1.1.n", int(1)),
        ("1.0.1.1.0.text", word("c")),
        ("1.1.0.n", int(0)),
        ("1.1.1.n", int(1)),
        ("1.1.1.0.n", int(1)),
        ("1.1.1.0.0.text", word("d")),
        ("2.n", int(1)),
        ("2.0.text", word("y")),
    ]);
    world.run(paste::PASTE, &content);
    // The text before the caret, then the table, then what is brought after it, then what stood
    // after the caret.
    assert_eq!(world.texts(), ["befx", "a", "b", "c", "", "d", "yore", "after"]);
    assert_eq!(world.head(), (6, 1));
    let cell_of = |world: &World, block: usize| world.doc().parent_of(world.block(block)).unwrap();
    assert_eq!(cell_of(&world, 2), cell_of(&world, 3), "two blocks of one cell");
    assert_ne!(cell_of(&world, 1), cell_of(&world, 2));
    assert_eq!(world.attr(3, heading::LEVEL), Some(int(3)));
    world.doc().check().unwrap();
    world.settle();
    world.editor.undo().unwrap();
    assert_eq!(world.texts(), ["before", "after"]);
    // At the end of a block, with nothing brought after it, the caret goes on after the table.
    world.caret(0, 6);
    let only = brought(&[
        ("n", int(1)),
        ("0.kind", word("table")),
        ("0.rows", int(1)),
        ("0.cols", int(1)),
        ("0.0.0.n", int(1)),
        ("0.0.0.0.n", int(1)),
        ("0.0.0.0.0.text", word("in")),
    ]);
    world.run(paste::PASTE, &only);
    assert_eq!(
        (world.texts(), world.head()),
        (vec!["before".to_owned(), "in".to_owned(), "after".to_owned()], (2, 0))
    );
    // What is brought after such a table is a block of its own, before the block that was there.
    world.editor.undo().unwrap();
    world.caret(0, 6);
    let mut more = only.clone();
    for (name, value) in [("n", int(2)), ("1.n", int(1)), ("1.0.text", word("tail"))] {
        more = more.with(name, value);
    }
    world.run(paste::PASTE, &more);
    assert_eq!(world.texts(), ["before", "in", "tail", "after"]);
    assert_eq!(world.head(), (2, 4));
    world.doc().check().unwrap();
}

#[test]
fn a_table_brought_with_cells_that_lie_over_others_has_them_so() {
    let mut world = World::new(sheet(260, 4000));
    world.write(&["before"]);
    world.caret(0, 6);
    // Two rows of three: the first cell lies over two columns, the last of the first row over two rows.
    let cell = |row: i64, col: i64, text: &str| {
        vec![
            (format!("0.{row}.{col}.n"), int(1)),
            (format!("0.{row}.{col}.0.n"), int(1)),
            (format!("0.{row}.{col}.0.0.text"), word(text)),
        ]
    };
    let mut pairs = vec![
        ("n".to_owned(), int(1)),
        ("0.kind".to_owned(), word("table")),
        ("0.rows".to_owned(), int(2)),
        ("0.cols".to_owned(), int(3)),
        ("0.0.0.cols".to_owned(), int(2)),
        ("0.0.1.n".to_owned(), int(0)),
        ("0.0.2.rows".to_owned(), int(2)),
        ("0.1.2.n".to_owned(), int(0)),
    ];
    for (row, col, text) in [(0, 0, "wide"), (0, 2, "tall"), (1, 0, "a"), (1, 1, "b")] {
        pairs.extend(cell(row, col, text));
    }
    let content = pairs.iter().fold(Args::new(), |args, (name, value)| args.with(name, value.clone()));
    world.run(paste::PASTE, &content);
    assert_eq!(world.texts(), ["before", "wide", "tall", "a", "b", ""]);
    // Four cells are shown; read as prose, the table says which lie over what.
    let shown = world.registry.ask(&Name::new(table::CELLS), world.doc(), &Args::new()).unwrap();
    assert_eq!(shown.len(), 4);
    let prose = world.registry.prose(world.doc(), world.pages.geometry()).body;
    let Some(ed_api::inline::Piece::Grid(grid)) = prose.get(1) else { panic!("a table: {prose:?}") };
    let spans: Vec<Vec<(usize, usize, usize)>> = grid
        .rows
        .iter()
        .map(|row| row.cells.iter().map(|cell| (cell.col, cell.cols, cell.rows)).collect())
        .collect();
    assert_eq!(spans, [vec![(0, 2, 1), (2, 1, 2)], vec![(0, 1, 1), (1, 1, 1)]]);
    world.doc().check().unwrap();
    world.settle();
    world.editor.undo().unwrap();
    assert_eq!(world.texts(), ["before"]);
    // A cell does not lie past the table's edge.
    let past = content.clone().with("0.0.2.cols", int(2));
    assert_eq!(world.try_run(paste::PASTE, &past), Err(CommandError::BadArg(Arc::from("0.0.2.cols"))));
    let below = content.with("0.1.0.rows", int(2));
    assert_eq!(world.try_run(paste::PASTE, &below), Err(CommandError::BadArg(Arc::from("0.1.0.rows"))));
    assert_eq!(world.texts(), ["before"]);
}

#[test]
fn cells_brought_to_a_table_are_written_into_its_cells() {
    let start = || {
        let mut world = World::new(sheet(260, 4000));
        world.write(&["before", "after"]);
        world.table(0, 3, 3);
        world.name_cells();
        world
    };
    let grid = |rows: &[&[&str]]| {
        let mut pairs = vec![
            ("n".to_owned(), int(1)),
            ("0.kind".to_owned(), word("table")),
            ("0.rows".to_owned(), int(rows.len() as i64)),
            ("0.cols".to_owned(), int(rows[0].len() as i64)),
        ];
        for (row, cells) in rows.iter().enumerate() {
            for (col, text) in cells.iter().enumerate() {
                let filled = i64::from(!text.is_empty());
                pairs.push((format!("0.{row}.{col}.n"), int(filled)));
                if filled == 1 {
                    pairs.push((format!("0.{row}.{col}.0.n"), int(1)));
                    pairs.push((format!("0.{row}.{col}.0.0.text"), word(text)));
                }
            }
        }
        pairs.iter().fold(Args::new(), |args, (name, value)| args.with(name, value.clone()))
    };
    // Two by two, brought to the middle cell: it and its neighbours to the right and below take
    // what is brought in place of what they held; no table is made inside a cell.
    let mut world = start();
    world.caret(5, 1);
    world.run(paste::PASTE, &grid(&[&["A", "B"], &["C", "D"]]));
    assert_eq!(world.texts(), ["before", "c1", "c2", "c3", "c4", "A", "B", "c7", "C", "D", "after"]);
    world.doc().check().unwrap();
    world.editor.undo().unwrap();
    assert_eq!(world.texts()[5], "c5", "one step back");
    // What would stand past the table's edge is left out; a cell brought empty empties its cell.
    world.caret(9, 0);
    world.run(paste::PASTE, &grid(&[&["", "X"], &["Y", "Z"]]));
    assert_eq!(world.texts(), ["before", "c1", "c2", "c3", "c4", "c5", "c6", "c7", "c8", "", "after"]);
    // With cells picked, the first of them is where the writing starts; a cell with two blocks is
    // one block again with what is brought.
    let mut world = start();
    world.caret(1, 2);
    world.run(editing::SPLIT_BLOCK, &Args::new());
    world.type_text("more");
    world.across((7, 0), (1, 0));
    world.run(paste::PASTE, &grid(&[&["new"]]));
    assert_eq!(world.texts()[..4], ["before", "new", "c2", "c3"]);
    // A table brought with something else, or to a block that is in no table, is a table of its own.
    let mut world = start();
    world.caret(0, 6);
    world.run(paste::PASTE, &grid(&[&["own"]]));
    assert_eq!(world.texts()[..3], ["before", "own", "c1"]);
    let mut world = start();
    world.caret(5, 2);
    let both = grid(&[&["in"]]).with("n", int(2)).with("1.n", int(1)).with("1.0.text", word("and words"));
    world.run(paste::PASTE, &both);
    // No table is made inside a cell: it goes after the table the caret is in, the words after it.
    assert_eq!(world.texts()[9..], ["c9", "in", "and words", "after"]);
    world.doc().check().unwrap();
    world.settle();
}

#[test]
fn a_field_brought_as_itself_is_a_field_again_with_a_name_of_its_own() {
    let mut world = World::new(sheet(260, 4000));
    world.write(&["Pay by ", "second"]);
    world.field(0, 7, "how", "Payment", "single");
    let set = Args::new()
        .with("id", word("how"))
        .with("choices", word("cash|card & more"))
        .with("party", word("buyer"));
    world.run(field::SET_FIELD, &set.with("value", word("cash")).with("required", AttrValue::Bool(true)));
    // What the field's plugin writes of it for a clipboard: the command that puts one in, and
    // what it is told — all but its name.
    let node = world.doc().node(world.block(0)).unwrap();
    let ed_api::model::Body::Inline(runs) = node.body() else { panic!("a block of text") };
    let held = runs.iter().filter(|run| run.is_live()).nth(1).unwrap();
    let look = world.registry.styles().text(held.props(), &ed_api::inline::TextStyle::default());
    let carried = look.object.unwrap().carried.unwrap().to_string();
    assert_eq!(
        carried,
        "insert-field?was=s:how&type=s:single&name=s:Payment&value=s:cash&party=s:buyer&choices=s:cash|card %26 more&width=i:3840&height=i:1280&required=b:1"
    );
    // Brought with words around it, it is a field again: the same in everything but its name.
    world.caret(1, 6);
    let content = brought(&[
        ("n", int(1)),
        ("0.n", int(3)),
        ("0.0.text", word(" and ")),
        ("0.1.object", word(&carried)),
        ("0.2.text", word("!")),
    ]);
    world.run(paste::PASTE, &content);
    assert_eq!(world.texts()[1], "second and \u{FFFC}!");
    let fields = world.registry.ask(&Name::new(field::FIELDS), world.doc(), &Args::new()).unwrap();
    assert_eq!(fields.len(), 2);
    let said = |at: usize, key: &str| fields[at].said.get(key).cloned();
    assert_ne!(said(0, "id"), said(1, "id"));
    for key in ["name", "type", "value", "party", "required", "choices"] {
        assert_eq!(said(0, key), said(1, key), "{key}");
    }
    assert_eq!(said(1, "choices"), Some(word("cash|card & more")));
    world.doc().check().unwrap();
    world.settle();
    world.editor.undo().unwrap();
    assert_eq!(world.texts()[1], "second", "one step back takes the words and the field");
    // Brought twice at once, the two have names of their own.
    let twice = brought(&[
        ("n", int(1)),
        ("0.n", int(2)),
        ("0.0.object", word(&carried)),
        ("0.1.object", word(&carried)),
    ]);
    world.run(paste::PASTE, &twice);
    let fields = world.registry.ask(&Name::new(field::FIELDS), world.doc(), &Args::new()).unwrap();
    let ids: std::collections::BTreeSet<_> =
        fields.iter().map(|told| format!("{:?}", told.said.get("id"))).collect();
    assert_eq!((fields.len(), ids.len()), (3, 3));
    // Taken out and brought again — cut and put elsewhere, its block written anew — it has the
    // name it had: no other field has it then.
    world.run(field::REMOVE_FIELD, &Args::new().with("id", word("how")));
    world.caret(1, 0);
    world.run(paste::PASTE, &brought(&[("n", int(1)), ("0.n", int(1)), ("0.0.object", word(&carried))]));
    let fields = world.registry.ask(&Name::new(field::FIELDS), world.doc(), &Args::new()).unwrap();
    let named: Vec<bool> = fields.iter().map(|told| told.said.get("id") == Some(&word("how"))).collect();
    assert_eq!((fields.len(), named.iter().filter(|is| **is).count()), (3, 1), "{named:?}");
    // Only what brings an object is run, and only as its plugin takes it: any other command, a
    // name said for it, a value that makes no sense — nothing goes in.
    let before = world.texts();
    let refused = |world: &mut World, object: &str, name: &str| {
        let content = brought(&[("n", int(1)), ("0.n", int(1)), ("0.0.object", word(object))]);
        assert_eq!(
            world.try_run(paste::PASTE, &content),
            Err(CommandError::BadArg(Arc::from(name))),
            "{object}"
        );
    };
    refused(&mut world, "remove-clause?id=s:c1", "0.0.object");
    refused(&mut world, "delete-table", "0.0.object");
    refused(&mut world, "insert-field?id=s:how&type=s:text", "0.0.object");
    refused(&mut world, "insert-field?type=text", "0.0.object");
    refused(&mut world, "insert-field?width=i:many", "0.0.object");
    refused(&mut world, "insert-field?type=x:text", "0.0.object");
    refused(&mut world, "insert-field?type=s:picture", "type");
    refused(&mut world, "insert-field?name=s:N", "type");
    let content = brought(&[("n", int(1)), ("0.n", int(1)), ("0.0.object", int(1))]);
    assert_eq!(world.try_run(paste::PASTE, &content), Err(CommandError::BadArg(Arc::from("0.0.object"))));
    assert_eq!(world.texts(), before);
}

#[test]
fn a_clause_brought_as_itself_is_a_clause_again_with_a_name_of_its_own() {
    let mut world = World::new(sheet(260, 4000));
    world.write(&["intro", "", "outro", ""]);
    world.clause(1, 0, "pay");
    world.type_text("Payment");
    world.caret(2, 0);
    world.type_text("Within thirty days.");
    world.run(editing::SPLIT_BLOCK, &Args::new());
    world.type_text("By transfer.");
    let set =
        Args::new().with("id", word("pay")).with("group", word("money & more")).with("variant", word("a"));
    world.run(
        clause::SET_CLAUSE,
        &set.with("optional", AttrValue::Bool(true)).with("numbered", AttrValue::Bool(false)),
    );
    assert_eq!(world.texts(), ["intro", "Payment", "Within thirty days.", "By transfer.", "outro", ""]);
    // What the clause's plugin writes of its blocks for a clipboard: the title says what the clause
    // is, the others only whose they are.
    let prose = world.registry.prose(world.doc(), world.pages.geometry());
    let carried: Vec<Option<String>> = prose
        .body
        .iter()
        .map(|piece| match piece {
            ed_api::inline::Piece::Text(passage) => passage.carried.as_ref().map(ToString::to_string),
            ed_api::inline::Piece::Grid(_) => None,
        })
        .collect();
    let title = "clause?of=s:pay&title=b:1&numbered=b:0&optional=b:1&group=s:money %26 more&variant=s:a";
    let body = "clause?of=s:pay";
    assert_eq!(
        carried,
        [None, Some(title.to_owned()), Some(body.to_owned()), Some(body.to_owned()), None, None]
    );
    // Brought between plain blocks, the clause is a clause again: the same in all but its name.
    let all =
        |world: &World| world.registry.ask(&Name::new(clause::CLAUSES), world.doc(), &Args::new()).unwrap();
    let whole = |title: &str, body: &str| {
        brought(&[
            ("n", int(5)),
            ("0.n", int(1)),
            ("0.0.text", word("x")),
            ("1.kind", word("h")),
            ("1.level", int(2)),
            ("1.block", word(title)),
            ("1.n", int(1)),
            ("1.0.text", word("Payment")),
            ("2.block", word(body)),
            ("2.n", int(1)),
            ("2.0.text", word("Within thirty days.")),
            ("3.block", word(body)),
            ("3.n", int(1)),
            ("3.0.text", word("By transfer.")),
            ("4.n", int(1)),
            ("4.0.text", word("y")),
        ])
    };
    world.caret(5, 0);
    world.run(paste::PASTE, &whole(title, body));
    assert_eq!(world.texts()[5..], ["x", "Payment", "Within thirty days.", "By transfer.", "y"]);
    let found = all(&world);
    assert_eq!(found.len(), 2);
    let said = |at: usize, key: &str| found[at].said.get(key).cloned();
    assert_ne!(said(0, "id"), said(1, "id"));
    for key in ["title", "text", "group", "variant", "optional", "numbered"] {
        assert_eq!(said(0, key), said(1, key), "{key}");
    }
    assert_eq!(said(1, "group"), Some(word("money & more")));
    assert_eq!(said(1, "text"), Some(word("Within thirty days.\nBy transfer.")));
    // The blocks around it are of no clause.
    let of = |world: &World, block: usize| {
        let node = world.doc().node(world.block(block)).unwrap();
        clause::clause_of(&node).map(ToString::to_string)
    };
    assert_eq!((of(&world, 5), of(&world, 9)), (None, None));
    assert_eq!(of(&world, 6), of(&world, 8));
    world.doc().check().unwrap();
    world.settle();
    world.editor.undo().unwrap();
    assert_eq!((world.texts().len(), all(&world).len()), (6, 1), "one step back takes the clause");
    // Twice at once: two clauses, each with its own blocks.
    let twice = brought(&[
        ("n", int(4)),
        ("0.block", word(title)),
        ("0.n", int(1)),
        ("0.0.text", word("One")),
        ("1.block", word(body)),
        ("2.block", word(title)),
        ("2.n", int(1)),
        ("2.0.text", word("Two")),
        ("3.block", word(body)),
    ]);
    world.caret(5, 0);
    world.run(paste::PASTE, &twice);
    assert_eq!(all(&world).len(), 3);
    assert_ne!(of(&world, 5), of(&world, 7));
    assert_eq!((of(&world, 5), of(&world, 7)), (of(&world, 6), of(&world, 8)));
    world.settle();
    world.editor.undo().unwrap();
    // Blocks whose title was not brought, or that say another clause than the title before them,
    // are plain blocks.
    let parts = brought(&[
        ("n", int(3)),
        ("0.block", word(body)),
        ("0.n", int(1)),
        ("0.0.text", word("alone")),
        ("1.block", word(title)),
        ("1.n", int(1)),
        ("1.0.text", word("Title")),
        ("2.block", word("clause?of=s:other")),
        ("2.n", int(1)),
        ("2.0.text", word("of another")),
    ]);
    world.caret(5, 0);
    world.run(paste::PASTE, &parts);
    assert_eq!((of(&world, 5), of(&world, 7)), (None, None));
    assert!(of(&world, 6).is_some());
    assert_eq!(all(&world).len(), 2);
    world.settle();
    world.editor.undo().unwrap();
    // A plain block ends the clause before it: what comes after is no part of that clause.
    let gap = brought(&[
        ("n", int(3)),
        ("0.block", word(title)),
        ("0.n", int(1)),
        ("0.0.text", word("Title")),
        ("1.n", int(1)),
        ("1.0.text", word("plain")),
        ("2.block", word(body)),
        ("2.n", int(1)),
        ("2.0.text", word("late")),
    ]);
    world.caret(5, 0);
    world.run(paste::PASTE, &gap);
    assert_eq!((of(&world, 5).is_some(), of(&world, 6), of(&world, 7)), (true, None, None));
    world.settle();
    world.editor.undo().unwrap();
    // Brought into a clause, the blocks are that clause's: there is no clause inside a clause.
    world.caret(3, 12);
    world.run(paste::PASTE, &whole(title, body));
    assert_eq!(all(&world).len(), 1);
    assert!((3..8).all(|block| of(&world, block).as_deref() == Some("pay")), "{:?}", world.texts());
    world.doc().check().unwrap();
    world.settle();
    world.editor.undo().unwrap();
    // A title that lands in a block with words of its own starts no clause.
    world.caret(4, 5);
    world.run(
        paste::PASTE,
        &brought(&[
            ("n", int(2)),
            ("0.block", word(title)),
            ("0.n", int(1)),
            ("0.0.text", word("T")),
            ("1.block", word(body)),
        ]),
    );
    assert_eq!(all(&world).len(), 1);
    world.settle();
    world.editor.undo().unwrap();
    // Only what is known to be carried so is read, and only as the clause's plugin takes it.
    let before = world.texts();
    world.caret(5, 0);
    let refused = |world: &mut World, block: AttrValue, name: &str| {
        let content = brought(&[("n", int(1)), ("0.block", block), ("0.n", int(1)), ("0.0.text", word("z"))]);
        assert_eq!(world.try_run(paste::PASTE, &content), Err(CommandError::BadArg(Arc::from(name))));
    };
    refused(&mut world, word("table?of=s:pay"), "0.block");
    refused(&mut world, word("clause?of=pay"), "0.block");
    refused(&mut world, word("clause?id=s:pay&title=b:1"), "0.block");
    refused(&mut world, int(1), "0.block");
    refused(&mut world, word("clause?of=s:pay&title=b:1&optional=s:yes"), "optional");
    refused(&mut world, word("clause?of=s:pay&title=b:1&group=s:a\tb"), "group");
    assert_eq!(world.texts(), before);
}

#[test]
fn the_columns_of_a_table_brought_are_as_wide_as_they_say() {
    let mut world = World::new(sheet(260, 4000));
    world.write(&["before", "after"]);
    // What is copied says how wide the columns say they are, and nothing for those that say nothing;
    // of a table copied in part, the columns that are copied.
    world.table(0, 2, 3);
    world.name_cells();
    world.caret(3, 0);
    world.run(table::SET_COLUMN_WIDTH, &Args::new().with("width", int(50 * 64)));
    let asked = |world: &World| {
        let picked = world.editor.selection().unwrap();
        let spans = ed_api::picked_spans(world.doc(), &picked, Some(&world.registry));
        let pieces = world.registry.prose_picked(world.doc(), &spans, world.pages.geometry());
        match pieces.as_slice() {
            [ed_api::inline::Piece::Grid(grid)] => Some((grid.asked.clone(), grid.columns.len())),
            _ => None,
        }
    };
    world.across((1, 0), (6, 2));
    assert_eq!(asked(&world), Some((vec![None, None, Some(pt(50))], 3)));
    world.caret(3, 0);
    world.run(table::PICK_COLUMN, &Args::new());
    assert_eq!(asked(&world), Some((vec![Some(pt(50))], 1)));
    world.caret(1, 0);
    world.run(table::PICK_ROW, &Args::new());
    assert_eq!(asked(&world), Some((vec![None, None, Some(pt(50))], 3)));
    world.across((2, 0), (5, 2));
    assert_eq!(asked(&world), Some((vec![None], 1)), "the middle column");
    world.across((2, 0), (2, 1));
    assert_eq!(asked(&world), None, "words in one cell are words");
    // Brought, a table's columns are as wide as they say: the first is a merged cell's in the
    // first row, so it is said in the second.
    let table = |widths: &[(&str, AttrValue)]| {
        let mut pairs = vec![
            ("n", int(1)),
            ("0.kind", word("table")),
            ("0.rows", int(2)),
            ("0.cols", int(3)),
            ("0.0.0.cols", int(2)),
        ];
        for name in ["0.0.0.n", "0.0.1.n", "0.0.2.n", "0.1.0.n", "0.1.1.n", "0.1.2.n"] {
            pairs.push((name, int(0)));
        }
        pairs.extend(widths.iter().cloned());
        brought(&pairs)
    };
    let last = world.texts().len() - 1;
    world.caret(last, 5);
    world.run(paste::PASTE, &table(&[("0.width.1", int(30 * 64)), ("0.width.2", int(80 * 64))]));
    let cells = world.registry.ask(&Name::new(table::CELLS), world.doc(), &Args::new()).unwrap();
    let said: Vec<(Option<AttrValue>, Option<AttrValue>, Option<AttrValue>)> = cells
        .iter()
        .filter(|cell| cell.said.get("table") == Some(&int(1)))
        .map(|cell| {
            (
                cell.said.get("row").cloned(),
                cell.said.get("col").cloned(),
                cell.said.get("width-said").cloned(),
            )
        })
        .collect();
    let at = |row: i64, col: i64, width: Option<i64>| (Some(int(row)), Some(int(col)), width.map(int));
    assert_eq!(
        said,
        [
            at(0, 0, None),
            at(0, 2, Some(80 * 64)),
            at(1, 0, None),
            at(1, 1, Some(30 * 64)),
            at(1, 2, Some(80 * 64))
        ]
    );
    world.doc().check().unwrap();
    world.settle();
    world.editor.undo().unwrap();
    assert_eq!(world.texts().len(), last + 1, "one step back takes the table and its widths");
    // A width that is no width is refused.
    let bad = |name: &str| Err(CommandError::BadArg(Arc::from(name)));
    assert_eq!(world.try_run(paste::PASTE, &table(&[("0.width.0", int(5))])), bad("0.width.0"));
    assert_eq!(world.try_run(paste::PASTE, &table(&[("0.width.2", int(2001 * 64))])), bad("0.width.2"));
    assert_eq!(world.try_run(paste::PASTE, &table(&[("0.width.1", word("wide"))])), bad("0.width.1"));
    assert_eq!(world.texts().len(), last + 1);
}

#[test]
fn another_wording_brought_with_its_looks_takes_the_place_of_a_clause_s() {
    let mut world = World::new(sheet(260, 4000));
    world.write(&["intro", "", "outro"]);
    world.clause(1, 0, "pay");
    world.type_text("Payment");
    world.caret(2, 0);
    world.type_text("old one");
    world.run(editing::SPLIT_BLOCK, &Args::new());
    world.type_text("old two");
    world.run(
        clause::SET_CLAUSE,
        &Args::new().with("id", word("pay")).with("optional", AttrValue::Bool(true)),
    );
    let before = world.texts();
    assert_eq!(before, ["intro", "Payment", "old one", "old two", "outro"]);
    // The new wording: words with a look and a field in a paragraph, then an item of a list.
    let wording = |extra: &[(&str, AttrValue)]| {
        let mut pairs = vec![
            ("n", int(2)),
            ("0.n", int(3)),
            ("0.0.text", word("Pay ")),
            ("0.1.text", word("now")),
            ("0.1.bold", AttrValue::Bool(true)),
            ("0.2.object", word("insert-field?type=s:text&name=s:Amount")),
            ("1.list", word("bullet")),
            ("1.n", int(1)),
            ("1.0.text", word("by transfer")),
        ];
        pairs.extend(extra.iter().cloned());
        brought(&pairs)
    };
    world.caret(0, 0);
    let named = [("id", word("pay")), ("title", word("Fees")), ("variant", word("b"))];
    world.run(paste::PUT_CLAUSE_WORDING, &wording(&named));
    assert_eq!(world.texts(), ["intro", "Fees", "Pay now\u{FFFC}", "by transfer", "outro"]);
    let all =
        |world: &World| world.registry.ask(&Name::new(clause::CLAUSES), world.doc(), &Args::new()).unwrap();
    let found = all(&world);
    assert_eq!(found.len(), 1);
    let said = |key: &str| found[0].said.get(key).cloned();
    assert_eq!(said("text"), Some(word("Pay now\u{FFFC}\nby transfer")));
    assert_eq!((said("variant"), said("optional")), (Some(word("b")), Some(AttrValue::Bool(true))));
    // The blocks are the clause's, with their looks and kinds; the field is a field; the caret is in the title.
    let node = |world: &World, block: usize| world.doc().node(world.block(block)).unwrap();
    let of = |world: &World, block: usize| clause::clause_of(&node(world, block)).map(ToString::to_string);
    assert_eq!([0, 1, 2, 3, 4].map(|block| of(&world, block).is_some()), [false, true, true, true, false]);
    assert_eq!(node(&world, 3).attr(attr_key(&Name::new(list::LIST))), Some(&word("bullet")));
    assert_eq!(world.registry.ask(&Name::new(field::FIELDS), world.doc(), &Args::new()).unwrap().len(), 1);
    let prose = format!("{:?}", world.registry.prose(world.doc(), world.pages.geometry()).body);
    assert_eq!(prose.matches("text: \"now\"").count(), 1, "the bold word is a stretch of its own");
    assert_eq!(world.head(), (1, 0));
    world.doc().check().unwrap();
    world.settle();
    world.editor.undo().unwrap();
    assert_eq!(world.texts(), before, "one step back brings the old wording");
    // Without a name, the caret's clause; in a clause that was left, the new wording is struck out too.
    world.run(
        clause::SET_CLAUSE,
        &Args::new().with("id", word("pay")).with("accepted", AttrValue::Bool(false)),
    );
    world.caret(3, 2);
    world.run(paste::PUT_CLAUSE_WORDING, &wording(&[]));
    assert_eq!(world.texts(), ["intro", "Payment", "Pay now\u{FFFC}", "by transfer", "outro"]);
    let struck = |world: &World, block: usize| {
        node(world, block).attr(attr_key(&Name::new(clause::LEFT_OUT))) == Some(&AttrValue::Bool(true))
    };
    assert_eq!([1, 2, 3, 4].map(|block| struck(&world, block)), [false, true, true, false]);
    world.doc().check().unwrap();
    world.settle();
    // Outside a clause there is nothing to do; content or a title that makes no sense is refused
    // and the clause is as it was.
    let kept = world.texts();
    world.caret(0, 0);
    assert_eq!(world.try_run(paste::PUT_CLAUSE_WORDING, &wording(&[])), Ok(Ran::NotApplicable));
    let unknown = wording(&[("id", word("nobody"))]);
    assert_eq!(world.try_run(paste::PUT_CLAUSE_WORDING, &unknown), Ok(Ran::NotApplicable));
    let bad = |name: &str| Err(CommandError::BadArg(Arc::from(name)));
    let nonsense = wording(&[("id", word("pay")), ("1.list", word("spiral"))]);
    assert_eq!(world.try_run(paste::PUT_CLAUSE_WORDING, &nonsense), bad("1.list"));
    let titled = wording(&[("id", word("pay")), ("title", word("a\tb"))]);
    assert_eq!(world.try_run(paste::PUT_CLAUSE_WORDING, &titled), bad("title"));
    assert_eq!(world.texts(), kept);
}

#[test]
fn a_table_brought_says_its_cells_colours_its_rows_heights_and_its_head() {
    let mut world = World::new(sheet(260, 4000));
    world.write(&["before", ""]);
    let table = |more: &[(&str, AttrValue)]| {
        let mut pairs =
            vec![("n", int(1)), ("0.kind", word("table")), ("0.rows", int(3)), ("0.cols", int(2))];
        for (row, col) in [(0, 0), (0, 1), (1, 0), (1, 1), (2, 0), (2, 1)] {
            let name: &'static str = Box::leak(format!("0.{row}.{col}.n").into_boxed_str());
            pairs.push((name, int(0)));
        }
        pairs.extend(more.iter().cloned());
        brought(&pairs)
    };
    world.caret(1, 0);
    let said = [
        ("0.0.1.fill", int(0xFFEE_00FF)),
        ("0.1.0.stand", word("middle")),
        ("0.2.1.stand", word("bottom")),
        ("0.height.1", int(i64::from(pt(40).0))),
        ("0.header", int(2)),
        ("0.whole", AttrValue::Bool(true)),
    ];
    world.run(paste::PASTE, &table(&said));
    let cell = |world: &World, block: usize, name: &str| {
        let cell = world.doc().parent_of(world.block(block)).unwrap();
        world.doc().node(cell).unwrap().attr(attr_key(&Name::new(name))).cloned()
    };
    // The six cells are the blocks after the first two, row by row.
    let fills: Vec<_> = (2..8).map(|block| cell(&world, block, table::FILL)).collect();
    assert_eq!(fills, [None, Some(int(0xFFEE_00FF)), None, None, None, None]);
    let stands: Vec<_> = (2..8).map(|block| cell(&world, block, table::ALIGN)).collect();
    assert_eq!(stands, [None, None, Some(word("middle")), None, None, Some(word("bottom"))]);
    let heights: Vec<_> = (2..8).map(|block| cell(&world, block, table::HEIGHT)).collect();
    let tall = Some(int(i64::from(pt(40).0)));
    assert_eq!(heights, [None, None, tall.clone(), tall, None, None]);
    let holder = world.doc().parent_of(world.doc().parent_of(world.block(2)).unwrap()).unwrap();
    let head = world.doc().node(holder).unwrap().attr(attr_key(&Name::new(table::HEADER))).cloned();
    assert_eq!(head, Some(int(2)));
    let whole = world.doc().node(holder).unwrap().attr(attr_key(&Name::new(table::ROWS_WHOLE))).cloned();
    assert_eq!(whole, Some(AttrValue::Bool(true)));
    world.doc().check().unwrap();
    world.settle();
    world.editor.undo().unwrap();
    assert_eq!(world.texts(), ["before", ""], "one step back takes the table with all it said");
    // What makes no sense is refused.
    let bad = |name: &str| Err(CommandError::BadArg(Arc::from(name)));
    assert_eq!(world.try_run(paste::PASTE, &table(&[("0.0.0.fill", int(-1))])), bad("0.0.0.fill"));
    assert_eq!(world.try_run(paste::PASTE, &table(&[("0.0.0.stand", word("top"))])), bad("0.0.0.stand"));
    assert_eq!(world.try_run(paste::PASTE, &table(&[("0.height.0", int(1))])), bad("0.height.0"));
    assert_eq!(world.try_run(paste::PASTE, &table(&[("0.header", int(4))])), bad("0.header"));
    assert_eq!(world.try_run(paste::PASTE, &table(&[("0.whole", int(1))])), bad("0.whole"));
    assert_eq!(world.texts(), ["before", ""]);
}

#[test]
fn content_that_makes_no_sense_is_refused_and_nothing_goes_in() {
    let mut world = World::new(sheet(260, 4000));
    world.write(&["text"]);
    world.caret(0, 2);
    let text = |more: &[(&str, AttrValue)]| {
        let mut pairs = vec![("n", int(1)), ("0.n", int(1)), ("0.0.text", word("x"))];
        pairs.extend(more.iter().cloned());
        brought(&pairs)
    };
    let refused = |world: &mut World, args: &Args, name: &str| {
        assert_eq!(world.try_run(paste::PASTE, args), Err(CommandError::BadArg(Arc::from(name))), "{name}");
        assert_eq!(world.texts(), ["text"]);
    };
    refused(&mut world, &Args::new(), "n");
    refused(&mut world, &brought(&[("n", int(-1))]), "n");
    refused(&mut world, &brought(&[("n", int(5001))]), "n");
    refused(&mut world, &brought(&[("n", word("1"))]), "n");
    refused(&mut world, &text(&[("0.kind", word("div"))]), "0.kind");
    refused(&mut world, &text(&[("0.kind", word("h"))]), "0.level");
    refused(&mut world, &text(&[("0.kind", word("h")), ("0.level", int(7))]), "0.level");
    refused(&mut world, &text(&[("0.list", word("stars"))]), "0.list");
    refused(&mut world, &text(&[("0.list", word("bullet")), ("0.depth", int(99))]), "0.depth");
    refused(&mut world, &text(&[("0.align", word("middle"))]), "0.align");
    refused(&mut world, &text(&[("0.dir", word("up"))]), "0.dir");
    refused(&mut world, &text(&[("0.0.text", word(""))]), "0.0.text");
    refused(&mut world, &text(&[("0.0.text", word("a\u{7}b"))]), "0.0.text");
    refused(&mut world, &text(&[("0.0.text", int(1))]), "0.0.text");
    refused(&mut world, &text(&[("0.0.link", word("javascript:alert(1)"))]), "0.0.link");
    refused(&mut world, &text(&[("0.0.bold", word("yes"))]), "0.0.bold");
    refused(&mut world, &text(&[("0.0.color", int(-1))]), "0.0.color");
    refused(&mut world, &text(&[("0.0.size", int(1))]), "0.0.size");
    refused(&mut world, &text(&[("0.0.font", word(""))]), "0.0.font");
    refused(&mut world, &text(&[("0.n", int(2))]), "0.1.text");
    let picture = |src: &str, width: i64| {
        brought(&[
            ("n", int(1)),
            ("0.n", int(1)),
            ("0.0.image", word(src)),
            ("0.0.width", int(width)),
            ("0.0.height", int(640)),
        ])
    };
    refused(&mut world, &picture("javascript:alert(1)", 640), "0.0.image");
    refused(&mut world, &picture("/files/a.png", 1), "0.0.image");
    refused(
        &mut world,
        &brought(&[("n", int(1)), ("0.n", int(1)), ("0.0.image", word("/files/a.png"))]),
        "0.0.image",
    );
    let wordy = picture("/files/a.png", 640).with("0.0.alt", word("two\nlines"));
    refused(&mut world, &wordy, "0.0.image");
    refused(&mut world, &text(&[("0.n", int(2001))]), "0.n");
    let table = |rows: i64, cols: i64| {
        brought(&[("n", int(1)), ("0.kind", word("table")), ("0.rows", int(rows)), ("0.cols", int(cols))])
    };
    refused(&mut world, &table(0, 1), "0.rows");
    refused(&mut world, &table(1, 21), "0.cols");
    refused(&mut world, &table(1, 1), "0.0.0.n");
    // A table in a table in a table is as deep as it goes.
    let mut nested = vec![("n".to_owned(), int(1))];
    let mut under = String::new();
    for _ in 0..4 {
        nested.push((format!("{under}0.kind"), word("table")));
        nested.push((format!("{under}0.rows"), int(1)));
        nested.push((format!("{under}0.cols"), int(1)));
        under = format!("{under}0.0.0.");
        nested.push((format!("{under}n"), int(1)));
    }
    let deep = nested.iter().fold(Args::new(), |args, (name, value)| args.with(name, value.clone()));
    refused(&mut world, &deep, "0.0.0.0.0.0.0.0.0.0.kind");
    // Nothing to put in is nothing done; a tab and a line's end inside text are text.
    assert_eq!(world.try_run(paste::PASTE, &brought(&[("n", int(0))])), Ok(Ran::NotApplicable));
    world.run(paste::PASTE, &text(&[("0.0.text", word("a\tb\nc"))]));
    assert_eq!(world.texts(), ["tea\tb\ncxt"]);
}

#[test]
fn the_tab_key_pushes_a_block_in_at_its_start_and_is_a_tab_inside_a_line() {
    use ed_product_clm::indent;
    let mut world = World::new(sheet(400, 4000));
    world.write(&["first block", "second", "third"]);
    let step = i64::from(indent::STEP.0);
    let pushed = |world: &World, block: usize| match world.attr(block, paragraph::INDENT_START) {
        Some(AttrValue::Int(far)) => far,
        _ => 0,
    };
    // At the start of a block the block goes a step in; with shift a step out, from anywhere in it.
    world.caret(0, 0);
    world.run(editing::TAB, &Args::new());
    world.run(editing::TAB, &Args::new());
    assert_eq!((pushed(&world, 0), world.texts()[0].as_str()), (2 * step, "first block"));
    world.caret(0, 5);
    world.run(editing::BACK_TAB, &Args::new());
    assert_eq!(pushed(&world, 0), step);
    // Inside a line the key writes a tab, and the block stays where it is.
    world.run(editing::TAB, &Args::new());
    assert_eq!((pushed(&world, 0), world.texts()[0].as_str()), (step, "first\t block"));
    // No further in than seven steps, no further out than the edge; out at the edge does nothing.
    world.caret(1, 0);
    for _ in 0..10 {
        world.run(editing::TAB, &Args::new());
    }
    assert_eq!(pushed(&world, 1), 7 * step);
    for _ in 0..7 {
        world.run(editing::BACK_TAB, &Args::new());
    }
    assert_eq!((pushed(&world, 1), world.attr(1, paragraph::INDENT_START)), (0, None));
    assert_eq!(world.try_run(editing::BACK_TAB, &Args::new()), Ok(Ran::NotApplicable));
    // Several blocks picked go together, titles too; a block set in by hand goes to the next step.
    world.caret(2, 0);
    world.run(heading::SET_HEADING, &Args::new().with("level", int(2)));
    world.run(paragraph::SET_INDENT, &Args::new().with(paragraph::INDENT_START, int(step + 100)));
    world.across((1, 2), (2, 3));
    world.run(editing::TAB, &Args::new());
    assert_eq!((pushed(&world, 1), pushed(&world, 2)), (step, 2 * step));
    world.across((1, 2), (2, 3));
    world.run(editing::BACK_TAB, &Args::new());
    assert_eq!((pushed(&world, 1), pushed(&world, 2)), (0, step));
    assert_eq!(world.texts()[1..], ["second", "third"], "what is picked is not written over");
    // An item of a list goes a level deeper, as before; in a table the caret goes to the next cell.
    world.caret(1, 0);
    world.run(list::TOGGLE_LIST, &Args::new().with("kind", word("decimal")));
    world.run(editing::TAB, &Args::new());
    assert_eq!((world.attr(1, list::LEVEL), pushed(&world, 1)), (Some(int(1)), 0));
    world.table(2, 1, 2);
    let cell = world.texts().len() - 2;
    world.caret(cell, 0);
    world.run(editing::TAB, &Args::new());
    assert_eq!((world.head(), pushed(&world, cell)), ((cell + 1, 0), 0));
    world.doc().check().unwrap();
    world.settle();
}

#[test]
fn a_row_and_a_column_are_made_once_more_and_moved_a_place() {
    let start = || {
        let mut world = World::new(sheet(260, 4000));
        world.write(&["before", "after"]);
        world.table(0, 3, 3);
        world.name_cells();
        world
    };
    let cells = |world: &World| -> String {
        let texts = world.texts();
        texts[1..texts.len() - 1].join(" ")
    };
    let back = || Args::new().with("before", AttrValue::Bool(true));
    // The caret's row once more under it, with what its cells hold and how they look.
    let mut world = start();
    world.pick(5, 0, 1);
    world.run(marks::TOGGLE_BOLD, &Args::new());
    world.caret(5, 1);
    world.run(table::SET_CELL_FILL, &Args::new().with("value", int(0x00FF_00FF)));
    world.run(table::DUPLICATE_ROW, &Args::new());
    assert_eq!(cells(&world), "c1 c2 c3 c4 c5 c6 c4 c5 c6 c7 c8 c9");
    assert_eq!(world.head(), (5, 1), "the caret stays in its row, and the copy is under it");
    let filled = |world: &World, block: usize| {
        let cell = world.doc().parent_of(world.block(block)).unwrap();
        world.doc().node(cell).unwrap().attr(attr_key(&Name::new(table::FILL))).is_some()
    };
    assert_eq!([5, 8, 7, 9].map(|block| filled(&world, block)), [true, true, false, false]);
    let prose = format!("{:?}", world.registry.prose(world.doc(), world.pages.geometry()).body);
    assert_eq!(prose.matches("bold: true").count(), 2, "the copy's first letter is bold as the first's");
    world.doc().check().unwrap();
    world.settle();
    world.editor.undo().unwrap();
    assert_eq!(cells(&world), "c1 c2 c3 c4 c5 c6 c7 c8 c9", "one step back");
    // A column the same way, beside the caret's.
    world.caret(5, 1);
    world.run(table::DUPLICATE_COLUMN, &Args::new());
    assert_eq!(cells(&world), "c1 c2 c2 c3 c4 c5 c5 c6 c7 c8 c8 c9");
    // A row moved a place down and back up; the caret stays in its cell; no further than the edges.
    let mut world = start();
    world.caret(5, 1);
    world.run(table::MOVE_ROW, &Args::new());
    assert_eq!((cells(&world), world.head()), ("c1 c2 c3 c7 c8 c9 c4 c5 c6".to_owned(), (8, 0)));
    assert_eq!(world.try_run(table::MOVE_ROW, &Args::new()), Ok(Ran::NotApplicable), "it is the last");
    world.run(table::MOVE_ROW, &back());
    assert_eq!(cells(&world), "c1 c2 c3 c4 c5 c6 c7 c8 c9", "one place back, not two");
    world.run(table::MOVE_ROW, &back());
    assert_eq!((cells(&world), world.head()), ("c4 c5 c6 c1 c2 c3 c7 c8 c9".to_owned(), (2, 0)));
    assert_eq!(world.try_run(table::MOVE_ROW, &back()), Ok(Ran::NotApplicable), "it is the first");
    // A column moved a place on and back.
    let mut world = start();
    world.caret(5, 1);
    world.run(table::MOVE_COLUMN, &Args::new());
    assert_eq!((cells(&world), world.head()), ("c1 c3 c2 c4 c6 c5 c7 c9 c8".to_owned(), (6, 0)));
    assert_eq!(world.try_run(table::MOVE_COLUMN, &Args::new()), Ok(Ran::NotApplicable));
    world.run(table::MOVE_COLUMN, &back());
    world.run(table::MOVE_COLUMN, &back());
    assert_eq!(cells(&world), "c2 c1 c3 c5 c4 c6 c8 c7 c9");
    assert_eq!(world.try_run(table::MOVE_COLUMN, &back()), Ok(Ran::NotApplicable));
    world.doc().check().unwrap();
    world.settle();
    // A row or a column with a cell that lies over others in it is neither made again nor moved;
    // the others are.
    let mut world = start();
    world.across((1, 0), (2, 1));
    world.run(table::MERGE_CELLS, &Args::new());
    world.caret(1, 0);
    for name in [table::DUPLICATE_ROW, table::DUPLICATE_COLUMN, table::MOVE_ROW, table::MOVE_COLUMN] {
        assert_eq!(world.try_run(name, &Args::new()), Ok(Ran::NotApplicable), "{name}");
    }
    let last = world.texts().len() - 2;
    world.caret(last, 0);
    world.run(table::DUPLICATE_ROW, &Args::new());
    assert!(cells(&world).ends_with("c7 c8 c9 c7 c8 c9"), "{}", cells(&world));
    // Outside a table there is nothing to do; what is no yes or no is refused.
    world.caret(0, 0);
    for name in [table::DUPLICATE_ROW, table::DUPLICATE_COLUMN, table::MOVE_ROW, table::MOVE_COLUMN] {
        assert_eq!(world.try_run(name, &Args::new()), Ok(Ran::NotApplicable), "{name}");
    }
    world.caret(last, 0);
    let bad = Err(CommandError::BadArg(Arc::from("before")));
    assert_eq!(world.try_run(table::MOVE_ROW, &Args::new().with("before", int(1))), bad);
    world.doc().check().unwrap();
}

#[test]
fn a_block_nobody_named_is_known_by_its_own_id() {
    let mut world = World::new(sheet(260, 2000));
    world.write(&["one", "two words", "three"]);
    let ask = |world: &World, args: &Args| {
        world.registry.ask(&Name::new(paragraph::BLOCKS), world.doc(), args).unwrap()
    };
    let all = ask(&world, &Args::new());
    let ids: Vec<String> = all.iter().map(|told| told.said.str("id").unwrap().to_owned()).collect();
    assert_eq!(ids.len(), 3);
    assert!(ids[0] != ids[1] && ids[1] != ids[2]);
    let second = world.block(1);
    assert_eq!(paragraph::find(world.doc(), &ids[1]), Some(second));
    // An id that is no block's — a made-up one, or a part of a table — finds nothing.
    assert_eq!(paragraph::find(world.doc(), "00000000-0000-7000-8000-000000000000"), None);
    assert_eq!(paragraph::find(world.doc(), &world.doc().root().id().to_string()), None);
    let only = ask(&world, &Args::new().with("ref", word(&ids[1])));
    assert_eq!(only.len(), 1);
    assert_eq!(only[0].said.str("text"), Ok("two words"));
    // No block takes for its name what is another block's id.
    world.caret(2, 0);
    let taken = Err(CommandError::BadArg(Arc::from("value")));
    assert_eq!(world.try_run(paragraph::SET_REF, &Args::new().with("value", word(&ids[0]))), taken);
    // The id stays the block's when text is written before it, and names it to the commands.
    world.caret(0, 0);
    world.run(editing::SPLIT_BLOCK, &Args::new());
    assert_eq!(paragraph::find(world.doc(), &ids[1]), Some(second));
    let named = Args::new().with("ref", word(&ids[1]));
    world.run(paragraph::PICK_BLOCK, &named);
    assert_eq!((world.kept(), world.head()), ((2, 0), (2, 9)));
    world.run(paragraph::PICK_BLOCK, &named.clone().with("from", int(4)).with("to", int(7)));
    assert_eq!((world.kept(), world.head()), ((2, 4), (2, 7)));
    world.run(paragraph::PICK_BLOCK, &named.clone().with("from", int(7)).with("to", int(4)));
    assert_eq!((world.kept(), world.head()), ((2, 4), (2, 7)));
    world.run(paragraph::PICK_BLOCK, &named.clone().with("from", int(3)));
    assert_eq!((world.kept(), world.head()), ((2, 3), (2, 3)));
    world.run(paragraph::PICK_BLOCK, &named.clone().with("from", int(2)).with("to", int(400)));
    assert_eq!((world.kept(), world.head()), ((2, 2), (2, 9)));
    let bad = Err(CommandError::BadArg(Arc::from("to")));
    assert_eq!(world.try_run(paragraph::PICK_BLOCK, &named.clone().with("to", word("x"))), bad);
    // What is picked is what the next command is about.
    world.run(paragraph::PICK_BLOCK, &named);
    world.run(heading::SET_HEADING, &Args::new().with("level", int(2)));
    assert_eq!(world.attr(2, heading::LEVEL), Some(int(2)));
    assert_eq!(world.attr(1, heading::LEVEL), None);
    world.run(paragraph::REMOVE_BLOCK, &named);
    assert_eq!(world.texts(), ["", "one", "three"]);
    world.doc().check().unwrap();
}

#[test]
fn a_field_its_writer_filled_is_words_in_its_line_that_go_on_over_lines_with_it() {
    let mut world = World::new(sheet(260, 2000));
    let long = format!("ab {LATIN} cd");
    world.write(&["ab  cd", "ab Saad cd", &long, "ab  cd", "ab  cd"]);
    let geometry = world.pages.geometry();
    let before = world.settle();
    let typed: Vec<_> =
        pieces(&before[0], &geometry).iter().map(|piece| Arc::clone(&piece.text.para)).collect();
    world.field(0, 3, "who", "Name", "text");
    world.fill("who", "Saad");
    let pages = world.settle();
    let found = pieces(&pages[0], &geometry);
    let para = &found[0].text.para;
    // Set as the same words typed out are, as tall, on one line, with no box, and a little room at
    // each side inside their colour. Its words stand between two marks that keep their own
    // direction, and show nothing.
    assert_eq!(&*para.text, "ab \u{2068}\u{a0}Saad\u{a0}\u{2069} cd");
    assert_eq!(para.rows.len(), 1);
    assert!(para.rows[0].line.width > typed[1].rows[0].line.width);
    assert_eq!(
        (para.rows[0].height, para.rows[0].baseline),
        (typed[1].rows[0].height, typed[1].rows[0].baseline)
    );
    // The colour of a filled field stands behind its words, as tall as the line.
    let list = paint(&pages[0]);
    let behind = boxes(&list);
    assert_eq!(behind.len(), 1);
    let (color, rect) = behind[0];
    assert_eq!((color, rect.height), (field::FILLED, para.rows[0].height));
    assert!(rect.width < pt(60) && rect.width > pt(10), "{rect:?}");
    // It is still one character of the text: a caret stands on each side of it and none inside.
    let node = world.block(0);
    let caret =
        |world: &World, offset: u64, affinity| world.pages.caret(Hit { node, offset, affinity }).unwrap().1.x;
    assert_eq!(caret(&world, 3, Affinity::After), rect.x);
    assert_eq!(caret(&world, 4, Affinity::Before), rect.x.plus(rect.width));
    assert!(caret(&world, 5, Affinity::Before) > rect.x.plus(rect.width));
    let step =
        |offset: u64, how| ed_layout::step(&pages[0], Hit { node, offset, affinity: Affinity::After }, how);
    assert_eq!(step(3, Go::Right), Some(ed_layout::Stepped::At(4, Affinity::Before)));
    assert_eq!(step(4, Go::Left), Some(ed_layout::Stepped::At(3, Affinity::After)));
    assert_eq!(step(2, Go::WordRight), Some(ed_layout::Stepped::At(3, Affinity::Before)));
    let hit = |x: Au| ed_layout::hit(&pages[0], x, rect.y.plus(pt(2))).unwrap();
    assert_eq!((hit(rect.x.plus(pt(1))).node, hit(rect.x.plus(pt(1))).offset), (node, 3));
    assert_eq!(hit(rect.x.plus(rect.width).minus(pt(1))).offset, 4);
    // A place inside the words is told as the nearer of the two sides of the one character
    // they stand for: three bytes of text come before them, a mark of three bytes and the room of
    // two start them.
    assert_eq!((para.units(3), para.units(4), para.units(7)), (3, 3, 3));
    assert_eq!((para.units(12), para.units(16), para.units(17), para.units(18)), (4, 4, 4, 5));
    assert_eq!((para.byte(3), para.byte(4), para.byte(5)), (Some(3), Some(17), Some(18)));
    // A press inside the words goes to the nearer side of them.
    let quarter = Au(rect.width.0 / 4);
    assert_eq!(hit(rect.x.plus(quarter)).offset, 3);
    assert_eq!(hit(rect.x.plus(rect.width).minus(quarter)).offset, 4);
    // Asked where it stands, it is where its words are; picked, they are covered.
    assert_eq!(world.pages.object(node, 3), Some((0, rect)));
    assert_eq!(ed_layout::cover(&pages[0], node, 3, 4), [rect]);
    // Long words go on over lines as the same words typed do.
    world.field(3, 3, "term", "Term", "text");
    world.fill("term", LATIN);
    let pages = world.settle();
    let found = pieces(&pages[0], &geometry);
    let flowing = &found[3].text.para;
    assert!(flowing.rows.len() > 2);
    assert_eq!(flowing.rows.len(), typed[2].rows.len());
    // Each line as tall and where the typed one is, as wide but for the room at the words' ends.
    for (row, like) in flowing.rows.iter().zip(&typed[2].rows) {
        assert_eq!((row.top, row.height), (like.top, like.height));
        assert!(row.line.width.0.abs_diff(like.line.width.0) < pt(6).0.unsigned_abs(), "{row:?} {like:?}");
    }
    let term = world.block(3);
    let covered = ed_layout::cover(&pages[0], term, 3, 4);
    assert_eq!(covered.len(), flowing.rows.len(), "{covered:?}");
    let first = world.pages.object(term, 3).unwrap().1;
    assert_eq!((first.y, first.height), (covered[0].y, covered[0].height), "where it starts");
    // The carets at its two sides stand on its first line and on its last.
    let side = |offset: u64, affinity| world.pages.caret(Hit { node: term, offset, affinity }).unwrap().1.y;
    assert_eq!(side(3, Affinity::After), covered[0].y);
    assert_eq!(side(4, Affinity::Before), covered.last().unwrap().y);
    world.check_carets();
    // A field a party fills, one that floats and one taller than a line are boxes of their size.
    let boxed = |world: &mut World, args: Args| {
        world.field(4, 3, "odd", "Odd", "text");
        world.run(field::SET_FIELD, &args.with("id", word("odd")).with("value", word("x")));
        let list = paint(&world.settle()[0]);
        let sixty = boxes(&list).iter().filter(|(_, rect)| rect.width == pt(60)).count();
        world.run(field::REMOVE_FIELD, &Args::new().with("id", word("odd")));
        sixty
    };
    assert_eq!(boxed(&mut world, Args::new()), 0);
    assert_eq!(boxed(&mut world, Args::new().with("party", word("p"))), 1);
    assert_eq!(boxed(&mut world, Args::new().with("x", int(640)).with("y", int(640))), 1);
    assert_eq!(boxed(&mut world, Args::new().with("height", int(i64::from(pt(40).0)))), 1);
    // A signature is drawn, whatever it was filled with: a box, and it says nothing of flowing.
    world.field(4, 3, "sign", "Sign", "signature");
    world.fill("sign", "typed");
    let list = paint(&world.settle()[0]);
    assert_eq!(boxes(&list).iter().filter(|(_, rect)| rect.width == pt(60)).count(), 1);
    let told = world.registry.ask(&Name::new(field::FIELDS), world.doc(), &Args::new()).unwrap();
    let flowing: Vec<&str> = told
        .iter()
        .filter(|field| field.said.get("flows").is_some())
        .map(|field| field.said.str("id").unwrap())
        .collect();
    assert_eq!(flowing, ["who", "term"]);
    world.run(field::REMOVE_FIELD, &Args::new().with("id", word("sign")));
    // Marks in the words that would steer the line's direction are not passed on: only the
    // editor's own two stand around them.
    world.fill("who", "a\u{2069}b\u{202E}c");
    let text = Arc::clone(&pieces(&world.settle()[0], &geometry)[0].text.para.text);
    assert_eq!(&*text, "ab \u{2068}\u{a0}a b c\u{a0}\u{2069} cd");
    world.fill("who", "Saad");
    // Emptied, it is a box that shows its name again; one step brings the words back.
    world.fill("who", "");
    let list = paint(&world.settle()[0]);
    assert_eq!(
        boxes(&list)[0],
        (field::EMPTY, ed_display::Rect { width: pt(60), height: Au(1097), ..boxes(&list)[0].1 })
    );
    world.editor.undo();
    assert_eq!(
        &*pieces(&world.settle()[0], &geometry)[0].text.para.text,
        "ab \u{2068}\u{a0}Saad\u{a0}\u{2069} cd"
    );
    world.doc().check().unwrap();
}

proptest! {
    #![proptest_config(ProptestConfig { cases: cases(64), failure_persistence: None, ..ProptestConfig::default() })]

    /// Fields filled with any words, anywhere in a line: every place of the text has a caret, a walk
    /// from the start goes on through every place to the end and back, and a press finds a place.
    #[test]
    fn carets_walk_past_fields_whose_words_flow(
        width in 150i32..400,
        base in 0usize..3,
        fields in prop::collection::vec((any::<Index>(), 0usize..6), 1..5),
    ) {
        let texts = [MIXED, LATIN, ARABIC];
        let values = ["Saad", "شركة المثال المحدودة", "Acme شركة Ltd", "12,500", LATIN, "x  y"];
        let mut world = World::new(sheet(width, 4000));
        world.write(&[texts[base]]);
        // A walk from one end of the text for as long as it stays in it: the places it stops at.
        let walk = |world: &World, pages: &[Page], how, from: u64| {
            let node = world.block(0);
            let mut seen = vec![from];
            let mut at = Hit { node, offset: from, affinity: Affinity::After };
            while let Some(ed_layout::Stepped::At(offset, affinity)) = ed_layout::step(&pages[0], at, how) {
                seen.push(offset);
                at = Hit { node, offset, affinity };
                if seen.len() > 5000 {
                    break;
                }
            }
            seen
        };
        let ways = |world: &World, pages: &[Page]| {
            let rtl = pieces(&pages[0], &world.pages.geometry())[0].text.para.rtl;
            if rtl { (Go::Left, Go::Right) } else { (Go::Right, Go::Left) }
        };
        for (number, (at, value)) in fields.iter().enumerate() {
            // A field goes in where a caret can stand.
            let pages = world.settle();
            let stops = walk(&world, &pages, ways(&world, &pages).0, 0);
            let offset = usize::try_from(stops[at.index(stops.len())]).unwrap();
            let id = format!("f{number}");
            world.field(0, offset, &id, "Name", "text");
            world.fill(&id, values[*value]);
        }
        let pages = world.settle();
        let node = world.block(0);
        let len = world.doc().text_len(node).unwrap();
        let (on, back) = ways(&world, &pages);
        let walk = |how, from: u64| walk(&world, &pages, how, from);
        let forward = walk(on, 0);
        prop_assert!(forward.windows(2).all(|pair| pair[0] < pair[1]), "{forward:?}");
        prop_assert_eq!(forward.last().copied(), Some(len));
        let backward = walk(back, len);
        prop_assert!(backward.windows(2).all(|pair| pair[0] > pair[1]), "{backward:?}");
        prop_assert_eq!(backward.last().copied(), Some(0));
        let mut there = backward.clone();
        there.reverse();
        prop_assert_eq!(&forward, &there);
        // Both sides of every field are places the walk stops at.
        let told = world.registry.ask(&Name::new(field::FIELDS), world.doc(), &Args::new()).unwrap();
        for field in &told {
            let (_, at) = field.at.unwrap();
            prop_assert!(forward.contains(&at) && forward.contains(&(at + 1)), "{at} {forward:?}");
            prop_assert!(world.pages.object(node, at).is_some());
        }
        for offset in &forward {
            for affinity in [Affinity::Before, Affinity::After] {
                let caret = world.pages.caret(Hit { node, offset: *offset, affinity });
                prop_assert!(caret.is_some(), "{offset}");
                let (page, rect) = caret.unwrap();
                let hit = ed_layout::hit(&world.pages.pages()[page], rect.x, rect.y.plus(Au(64)));
                prop_assert!(hit.is_some_and(|hit| hit.offset <= len));
            }
        }
        world.check_carets();
    }
}

#[test]
fn the_document_tells_the_families_its_text_is_set_in() {
    let mut world = World::new(sheet(260, 2000));
    world.write(&["plain words", "set in two families", "code"]);
    let fonts = |world: &World| {
        let told = world.registry.ask(&Name::new(marks::FONTS), world.doc(), &Args::new()).unwrap();
        let record = |told: &ed_api::Told| {
            (told.said.str("family").unwrap().to_owned(), told.said.int("letters").unwrap())
        };
        told.iter().map(record).collect::<Vec<_>>()
    };
    assert_eq!(fonts(&world), []);
    let family = |name: &str| Args::new().with("value", word(name));
    world.pick(1, 0, 6);
    world.run(marks::SET_FONT, &family("Amiri"));
    world.pick(1, 7, 13);
    world.run(marks::SET_FONT, &family("Cairo"));
    world.pick(0, 0, 5);
    world.run(marks::SET_FONT, &family("Cairo"));
    // Each once, in the order they are first met, with how many letters say it.
    assert_eq!(fonts(&world), [("Cairo".to_owned(), 11), ("Amiri".to_owned(), 6)]);
    // Text set as code is set in the family code is set in.
    world.pick(2, 0, 4);
    world.run(marks::TOGGLE_CODE, &Args::new());
    assert_eq!(fonts(&world).last(), Some(&(marks::CODE_FAMILY.to_owned(), 4)));
    // What is erased says nothing any more.
    world.pick(1, 0, 6);
    world.run(editing::DELETE_BACKWARD, &Args::new());
    assert_eq!(fonts(&world), [("Cairo".to_owned(), 11), (marks::CODE_FAMILY.to_owned(), 4)]);
}

#[test]
fn a_field_that_says_no_size_is_as_large_as_its_kind_usually_is() {
    let mut world = World::new(sheet(400, 2000));
    world.write(&["a", "b", "c", "d", "e"]);
    let kinds = ["text", "date", "signature", "stamp", "initials"];
    for (block, kind) in kinds.iter().enumerate() {
        world.caret(block, 1);
        let args = Args::new().with("id", word(kind)).with("name", word("N")).with("type", word(kind));
        world.run(field::INSERT_FIELD, &args);
    }
    let list = paint(&world.settle()[0]);
    let sizes: Vec<(i32, i32)> = boxes(&list).iter().map(|(_, rect)| (rect.width.0, rect.height.0)).collect();
    // Boxes of words are as tall as a line of their text; what is drawn into a box keeps its size.
    assert_eq!(sizes, [(9600, 1097), (4416, 1097), (12_000, 3840), (12_000, 3840), (6192, 2064)]);
    assert_eq!(field::usual(None), field::usual(Some("choice")));
    // A size it says is its size, whatever its kind.
    world.run(field::SET_FIELD, &Args::new().with("id", word("date")).with("width", int(6400)));
    let list = paint(&world.settle()[0]);
    assert_eq!(boxes(&list)[1].1.width.0, 6400);
}

#[test]
fn the_words_of_a_field_that_flows_keep_their_own_direction_in_a_line_from_the_right() {
    // A number with spaces, a name that ends in a full stop, words in brackets: in a line of
    // Arabic each reads as it was written, as it does in a box.
    for value in ["Acme Ltd.", "+966 50 123", "(KSA)"] {
        let drawn = |boxed: bool| {
            let mut world = World::new(sheet(400, 2000));
            world.write(&["السيد  المحترم"]);
            world.field(0, 6, "who", "Name", "text");
            if boxed {
                world.run(field::SET_FIELD, &Args::new().with("id", word("who")).with("party", word("p")));
            }
            world.fill("who", value);
            let pages = world.settle();
            let list = paint(&pages[0]);
            let behind = boxes(&list)[0].1;
            // The glyphs drawn over the field's colour, from the left, as how far each stands from the first.
            let mut glyphs: Vec<(Au, u32)> = Vec::new();
            for item in &list.items {
                if let Item::Glyphs { x, y, glyphs: run, .. } = item {
                    let within = *y > behind.y && *y < behind.y.plus(behind.height);
                    for glyph in run.iter().filter(|_| within) {
                        let at = x.plus(glyph.x);
                        if at >= behind.x && at < behind.x.plus(behind.width) {
                            glyphs.push((at, glyph.id));
                        }
                    }
                }
            }
            glyphs.sort();
            // The room at each side of words that flow is no letter of theirs.
            if !boxed && glyphs.len() > 2 {
                glyphs.pop();
                glyphs.remove(0);
            }
            let first = glyphs.first().map_or(Au::ZERO, |glyph| glyph.0);
            (glyphs.iter().map(|(at, id)| (at.minus(first), *id)).collect::<Vec<_>>(), world, pages, behind)
        };
        let (flowing, world, pages, behind) = drawn(false);
        let (boxed, ..) = drawn(true);
        assert!(
            flowing.len() >= value.chars().filter(|c| !c.is_whitespace()).count(),
            "{value}: {flowing:?}"
        );
        assert_eq!(flowing, boxed, "{value}");
        // In a line from the right, the side before the field is its right: a press on its right
        // half goes before it, on its left half after it, and each caret stands at that side.
        let node = world.block(0);
        let quarter = Au(behind.width.0 / 4);
        let press = |x: Au| ed_layout::hit(&pages[0], x, behind.y.plus(pt(2))).unwrap();
        let (right, left) =
            (press(behind.x.plus(behind.width).minus(quarter)), press(behind.x.plus(quarter)));
        assert_eq!((right.offset, left.offset), (6, 7), "{value}");
        let caret = |hit: Hit| world.pages.caret(Hit { node, ..hit }).unwrap().1.x;
        assert_eq!(caret(right), behind.x.plus(behind.width), "{value}");
        assert_eq!(caret(left), behind.x, "{value}");
    }
}

#[test]
fn the_ends_of_a_line_that_starts_or_ends_inside_a_field_s_words_are_on_that_line() {
    let cases = [
        ("ab ab ab ab ab ab ab ab ab ab ab ab ab  cd", 39usize, "xx yyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyy"),
        (
            "ab  cd cd cd cd cd cd cd cd cd cd cd cd cd cd cd cd cd",
            3usize,
            "yyyyyyyyyyyyyyyyyyyyyyyy xx xx xx xx xx xx xx xx xx xx xx xx xx xx xx xx xx xx",
        ),
    ];
    for (text, at, value) in cases {
        let mut world = World::new(sheet(260, 2000));
        world.write(&[text]);
        let geometry = world.pages.geometry();
        world.field(0, at, "term", "Term", "text");
        world.fill("term", value);
        let pages = world.settle();
        let node = world.block(0);
        let para = Arc::clone(&pieces(&pages[0], &geometry)[0].text.para);
        // A line ends inside the field's words, and the next begins inside them.
        let inside = |row: &ed_api::inline::Row| {
            let read = &para.text[..para.shaped.clusters[row.line.end - 1].end];
            read.matches('\u{2068}').count() > read.matches('\u{2069}').count()
        };
        assert!(para.rows.iter().any(inside), "the words go on over lines");
        let len = world.doc().text_len(node).unwrap();
        let line = |offset: u64, affinity| world.pages.caret(Hit { node, offset, affinity }).unwrap().1.y;
        // From every place of the text: the start and the end of its line are on its line, and
        // asking again from there stays there.
        for offset in 0..=len {
            for affinity in [Affinity::After, Affinity::Before] {
                let here = line(offset, affinity);
                for how in [Go::LineStart, Go::LineEnd] {
                    let from = Hit { node, offset, affinity };
                    let Some(ed_layout::Stepped::At(to, side)) = ed_layout::step(&pages[0], from, how) else {
                        panic!("{offset} {how:?}: out of the block");
                    };
                    assert_eq!(
                        line(to, side),
                        here,
                        "{text:?} from {offset} {affinity:?} {how:?} to {to} {side:?}"
                    );
                    let again = ed_layout::step(&pages[0], Hit { node, offset: to, affinity: side }, how);
                    assert_eq!(again, Some(ed_layout::Stepped::At(to, side)), "{offset} {how:?} twice");
                }
            }
        }
    }
}

/// What a view with nothing folded says is folded.
const NOTHING_FOLDED: [Arc<str>; 0] = [];

/// A view of "before", a clause `c1` titled "Title" whose body is "one" and "two", and "after":
/// blocks 0 to 4. The caret is at the very start.
fn looking_at_a_clause() -> View {
    let mut world = World::new(sheet(260, 2000));
    world.write(&["before", "", "after"]);
    world.clause(1, 0, "c1");
    world.type_text("Title");
    world.caret(2, 0);
    world.type_text("one");
    world.run(editing::SPLIT_BLOCK, &Args::new());
    world.type_text("two");
    assert_eq!(world.clause_of(), ["", "c1", "c1", "c1", ""]);
    world.caret(0, 0);
    let mut view = View::new(world.editor, world.pages);
    view.layout(usize::MAX);
    view
}

fn texts_of(view: &View) -> Vec<String> {
    let doc = view.editor().view();
    text_blocks(doc).into_iter().map(|block| doc.text(block).unwrap()).collect()
}

fn caret_to(view: &mut View, block: usize, offset: usize) {
    let args = Args::new().with("block", int(block as i64)).with("offset", int(offset as i64));
    view.run(&Name::new(CARET), &args).unwrap();
}

fn does(view: &mut View, name: &str, args: &Args) {
    let ran = view.run(&Name::new(name), args);
    assert!(matches!(ran, Ok(Ran::Sent(_) | Ran::Selected)), "{name}: {ran:?}");
}

/// The blocks that have a box on the first page, by their number, top to bottom.
fn on_the_page(view: &mut View) -> Vec<usize> {
    view.layout(usize::MAX);
    let page = &view.pages().pages()[0];
    let boxed = |block: &NodeId| ed_layout::frame(page, *block).is_some();
    blocks(view).iter().enumerate().filter(|(_, block)| boxed(block)).map(|(index, _)| index).collect()
}

fn drawn(view: &mut View) -> Vec<String> {
    view.layout(usize::MAX);
    view.pages().pages().iter().map(outline).collect()
}

#[test]
fn a_clause_folded_in_a_view_is_its_title_there_and_whole_in_the_document() {
    let mut view = looking_at_a_clause();
    let (whole, hash) = (drawn(&mut view), view.editor().view().state_hash());
    let top = |view: &View, block: usize| {
        ed_layout::frame(&view.pages().pages()[0], blocks(view)[block]).unwrap().y
    };
    let after_whole = top(&view, 4);
    // Nothing of an unknown name is folded; a clause is, once.
    assert!(!view.fold("nobody", true));
    assert!(view.fold("c1", true));
    assert!(!view.fold("c1", true), "it is folded already");
    assert_eq!(view.folded(), [Arc::from("c1")]);
    // The body is on no page and takes no room; the title stays, with the sheet's white over it.
    assert_eq!(on_the_page(&mut view), [0, 1, 4]);
    assert!(top(&view, 4) < after_whole, "what follows the clause closes up under its title");
    let title = ed_layout::frame(&view.pages().pages()[0], blocks(&view)[1]).unwrap();
    let veil = Item::Fill { rect: title, color: ed_engine::FAINT };
    assert!(view.show(0).unwrap().items.contains(&veil), "the title is set fainter");
    assert!(!view.pages().show(0).unwrap().items.contains(&veil), "in this view, not on the pages");
    // The document is what it was: a fold is this view's alone.
    assert_eq!(view.editor().view().state_hash(), hash);
    assert_eq!(texts_of(&view), ["before", "Title", "one", "two", "after"]);
    // Sideways, the caret goes from the title's end to the block after the clause and back.
    caret_to(&mut view, 1, 5);
    assert!(key(&mut view, Go::Right));
    assert_eq!(at(&view), (4, 0, Affinity::After));
    assert!(key(&mut view, Go::Left));
    assert_eq!(at(&view), (1, 5, Affinity::Before));
    // So it does by lines and by blocks.
    assert!(view.press(Motion::Down, false));
    assert_eq!(at(&view).0, 4);
    assert!(view.press(Motion::Up, false));
    assert_eq!(at(&view).0, 1);
    assert!(view.press(Motion::BlockDown, false));
    assert_eq!(at(&view), (4, 0, Affinity::After));
    assert!(view.press(Motion::BlockUp, false));
    assert_eq!(at(&view).0, 1);
    // No click lands in the body, wherever on the sheet it falls.
    for y in (0..400).step_by(3) {
        view.click(0, pt(60), pt(y), false);
        assert!(!view.folds_away(view.head().unwrap().node), "a click at {y} went into the fold");
    }
    // What is picked across the fold is everything between its ends: the document, not the view.
    caret_to(&mut view, 1, 5);
    assert!(view.press(Motion::Text(Go::Right), true));
    assert_eq!(view.picked_text(), "\none\ntwo\n");
    // Shown again, every page is as it was.
    assert!(view.fold("c1", false));
    assert_eq!(view.folded(), NOTHING_FOLDED);
    assert_eq!(view.show(0), view.pages().show(0));
    assert_eq!(drawn(&mut view), whole);
    assert!(!view.fold("c1", false));
}

#[test]
fn a_fold_takes_the_caret_out_and_the_ends_of_the_text_are_the_ends_shown() {
    let mut view = looking_at_a_clause();
    // The caret stood in the body: it goes to the end of the title.
    caret_to(&mut view, 3, 1);
    assert!(view.fold("c1", true));
    assert_eq!(at(&view), (1, 5, Affinity::Before));
    assert!(view.caret_box().is_some());
    // A clause folded at the very end of the text: the text ends at its title for the keys.
    assert!(view.fold("c1", false));
    caret_to(&mut view, 4, 5);
    for _ in 0..6 {
        does(&mut view, editing::DELETE_BACKWARD, &Args::new());
    }
    assert_eq!(texts_of(&view), ["before", "Title", "one", "two"]);
    assert!(view.fold("c1", true));
    assert!(view.press(Motion::DocStart, false));
    assert!(view.press(Motion::DocEnd, false));
    assert_eq!(at(&view), (1, 5, Affinity::Before));
    assert!(!view.press(Motion::BlockDown, false) && !key(&mut view, Go::Right), "nothing shown is after");
    // Words are looked for in all of the document; going to words inside a fold opens it.
    let wanted = ed_engine::Wanted { words: "two", ..ed_engine::Wanted::default() };
    assert_eq!(view.find(&wanted, Color(0xFFE0_66FF)), 1);
    assert_eq!(view.folded(), [Arc::from("c1")], "looking alone opens nothing");
    assert!(view.pick_found(0));
    assert_eq!(view.folded(), NOTHING_FOLDED);
    assert_eq!((at(&view).0, view.picked_text()), (3, "two".to_owned()));
    assert_eq!(on_the_page(&mut view), [0, 1, 2, 3]);
}

#[test]
fn what_the_user_does_to_a_folded_clause_opens_it_first() {
    let folded = || {
        let mut view = looking_at_a_clause();
        assert!(view.fold("c1", true));
        view
    };
    let erase = |view: &mut View, name: &str| does(view, name, &Args::new());
    // Writing in the title, before the clause and after it leaves it folded.
    let mut view = folded();
    for (block, offset) in [(1, 2), (0, 3), (4, 1)] {
        caret_to(&mut view, block, offset);
        does(&mut view, editing::INSERT_TEXT, &Args::new().with("text", word("x")));
    }
    assert_eq!(view.folded(), [Arc::from("c1")]);
    assert_eq!(on_the_page(&mut view), [0, 1, 4]);
    // Erasing backwards at the start of the block after the clause joins it to the last block of
    // the body: the clause is opened, and the caret stands where the two met.
    let mut view = folded();
    caret_to(&mut view, 4, 0);
    erase(&mut view, editing::DELETE_BACKWARD);
    assert_eq!(texts_of(&view), ["before", "Title", "one", "twoafter"]);
    assert_eq!(view.folded(), NOTHING_FOLDED);
    assert_eq!((on_the_page(&mut view), at(&view).0, at(&view).1), (vec![0, 1, 2, 3], 3, 3));
    // An empty block after the clause erased: the last block of the body is what it was, and the
    // caret now stands at its end — it is shown.
    let mut view = folded();
    caret_to(&mut view, 4, 0);
    for _ in 0..5 {
        erase(&mut view, editing::DELETE_FORWARD);
    }
    assert_eq!((texts_of(&view)[4].as_str(), view.folded().len()), ("", 1));
    erase(&mut view, editing::DELETE_BACKWARD);
    assert_eq!(texts_of(&view), ["before", "Title", "one", "two"]);
    assert_eq!(view.folded(), NOTHING_FOLDED);
    assert_eq!((at(&view), view.caret_box().is_some()), ((3, 3, Affinity::Before), true));
    // Erasing forwards at the end of the title pulls the first block of the body up into it.
    let mut view = folded();
    caret_to(&mut view, 1, 5);
    erase(&mut view, editing::DELETE_FORWARD);
    assert_eq!(texts_of(&view), ["before", "Titleone", "two", "after"]);
    assert_eq!(view.folded(), NOTHING_FOLDED);
    assert_eq!(on_the_page(&mut view), [0, 1, 2, 3]);
    // A step taken back that changes the body opens it too.
    assert!(view.fold("c1", true));
    assert!(view.write(Editor::undo).is_some());
    assert_eq!(texts_of(&view), ["before", "Title", "one", "two", "after"]);
    assert_eq!(view.folded(), NOTHING_FOLDED);
    // A new block asked for at the end of the title is the first of the body, with the caret.
    let mut view = folded();
    caret_to(&mut view, 1, 5);
    erase(&mut view, editing::SPLIT_BLOCK);
    assert_eq!(view.folded(), NOTHING_FOLDED);
    assert_eq!((at(&view).0, on_the_page(&mut view)), (2, vec![0, 1, 2, 3, 4, 5]));
    // What is picked across the clause and written over: the body went, and what is left of the
    // clause is shown.
    let mut view = folded();
    caret_to(&mut view, 1, 5);
    assert!(view.press(Motion::Text(Go::Right), true) && view.press(Motion::Text(Go::Right), true));
    does(&mut view, editing::INSERT_TEXT, &Args::new().with("text", word("!")));
    assert_eq!(texts_of(&view), ["before", "Title!fter"]);
    assert_eq!(view.folded(), NOTHING_FOLDED);
    // A command about the clause that changes its body opens it; one about its title alone does not.
    let mut view = folded();
    let named = || Args::new().with("id", word("c1"));
    does(&mut view, clause::SET_CLAUSE, &named().with("optional", AttrValue::Bool(true)));
    assert_eq!(view.folded(), [Arc::from("c1")]);
    does(&mut view, clause::SET_CLAUSE_WORDING, &named().with("text", word("One\nTwo\nThree")));
    assert_eq!(view.folded(), NOTHING_FOLDED);
    assert_eq!(on_the_page(&mut view), [0, 1, 2, 3, 4, 5]);
}

#[test]
fn a_fold_follows_what_comes_into_its_clause_and_goes_with_the_clause() {
    let mut view = looking_at_a_clause();
    assert!(view.fold("c1", true));
    // A command that only picks leaves the fold as it is, though it picks inside: the
    // application reads a folded clause so. No caret is shown; a key sets out from the title.
    does(&mut view, PICK, &Args::new().with("block", int(2)).with("from", int(0)).with("to", int(3)));
    assert_eq!((view.folded(), view.picked_text()), (vec![Arc::from("c1")], "one".to_owned()));
    assert!(view.caret_box().is_none());
    assert!(key(&mut view, Go::Right));
    assert_eq!(at(&view), (4, 0, Affinity::After));
    // A change that is not this user's — as one from the server is — adds a block to the
    // clause: the fold takes it in, and the pages do not show it.
    let block = blocks(&view)[3];
    view.edit(|editor| {
        let at = editor.view().anchor_at(block, 3, Side::After).unwrap();
        editor.select(Some(Selection { anchor: at, head: at }));
        editor.run(&Name::new(editing::SPLIT_BLOCK), &Args::new()).unwrap();
        editor.run(&Name::new(editing::INSERT_TEXT), &Args::new().with("text", word("three"))).unwrap();
    });
    assert_eq!(texts_of(&view), ["before", "Title", "one", "two", "three", "after"]);
    assert_eq!(view.folded(), [Arc::from("c1")]);
    assert_eq!(on_the_page(&mut view), [0, 1, 5]);
    assert!(view.folds_away(blocks(&view)[4]));
    // The caret is with the block it was put in, unseen; what the user writes next opens the fold.
    assert!(view.caret_box().is_none());
    does(&mut view, editing::INSERT_TEXT, &Args::new().with("text", word("!")));
    assert_eq!((texts_of(&view)[4].as_str(), view.folded().len()), ("three!", 0));
    assert_eq!(on_the_page(&mut view), [0, 1, 2, 3, 4, 5]);
    // The same change made by the user while the clause is folded opens it: nothing they put
    // into a clause goes out of their sight.
    assert!(view.fold("c1", true));
    let title = blocks(&view)[1];
    view.write(|editor| {
        let at = editor.view().anchor_at(title, 5, Side::After).unwrap();
        editor.select(Some(Selection { anchor: at, head: at }));
        editor.run(&Name::new(editing::SPLIT_BLOCK), &Args::new()).unwrap();
        editor.select(None);
    });
    assert_eq!(view.folded(), NOTHING_FOLDED);
    // A block that leaves the clause is shown; a clause that is no clause any more is no fold.
    assert!(view.fold("c1", true));
    view.edit(|editor| editor.run(&Name::new(clause::UNWRAP_CLAUSE), &Args::new().with("id", word("c1"))))
        .unwrap();
    assert_eq!(view.folded(), NOTHING_FOLDED);
    assert_eq!(on_the_page(&mut view).len(), blocks(&view).len());
    assert!(!view.fold("c1", true), "there is no such clause");
}

#[test]
fn a_clause_folded_inside_a_table_cell_makes_its_row_shorter() {
    let mut world = World::new(sheet(260, 2000));
    world.write(&["before"]);
    world.table(0, 1, 2);
    // The first cell holds a clause: its title and two blocks of body.
    world.clause(1, 0, "c1");
    world.type_text("Title");
    world.caret(2, 0);
    world.type_text("one");
    world.run(editing::SPLIT_BLOCK, &Args::new());
    world.type_text("two");
    assert_eq!(world.clause_of()[1..4], ["c1", "c1", "c1"]);
    world.caret(0, 0);
    let (registry, geometry) = (Arc::clone(&world.registry), world.pages.geometry());
    let mut view = View::new(world.editor, world.pages);
    let whole = drawn(&mut view);
    let tall = |view: &View| {
        let cell = view.editor().view().parent_of(blocks(view)[1]).unwrap();
        ed_layout::frame(&view.pages().pages()[0], cell).unwrap().height
    };
    let before = tall(&view);
    assert!(view.fold("c1", true));
    let folded = drawn(&mut view);
    assert!(tall(&view) < before, "the cell is as tall as the title alone");
    // What was kept of the table from before the fold is not what is shown: the pages are those
    // a layout from nothing gives with the same blocks left out.
    let mut fresh = Paginator::new(Arc::clone(registry.layouts()), Policy::default(), geometry);
    fresh.set_resources(Resources::new().with(book()));
    fresh.set_folded(view.pages().folded().clone());
    fresh.update(view.editor().view());
    assert!(fresh.run(usize::MAX));
    assert_eq!(folded, fresh.pages().iter().map(outline).collect::<Vec<_>>());
    assert!(view.fold("c1", false));
    assert_eq!(drawn(&mut view), whole);
}

#[test]
fn a_table_among_the_blocks_of_a_folded_clause_is_folded_with_them() {
    let mut world = World::new(sheet(260, 2000));
    world.write(&["before", "", "after"]);
    world.clause(1, 0, "c1");
    world.type_text("Title");
    world.caret(2, 0);
    world.type_text("one");
    world.run(editing::SPLIT_BLOCK, &Args::new());
    world.type_text("two");
    // A table made after the first block of the body, and one after the last: blocks 3–4 and 6–7.
    world.table(2, 1, 2);
    world.table(5, 1, 2);
    world.caret(3, 0);
    world.type_text("inside");
    world.caret(6, 0);
    world.type_text("trailing");
    assert_eq!(world.texts(), ["before", "Title", "one", "inside", "", "two", "trailing", "", "after"]);
    assert_eq!(world.clause_of(), ["", "c1", "c1", "", "", "c1", "", "", ""], "cells say no clause");
    world.caret(0, 0);
    let mut view = View::new(world.editor, world.pages);
    let whole = drawn(&mut view);
    let (inside, between) = (blocks(&view)[3], view.editor().view().parent_of(blocks(&view)[1]).unwrap());
    let table_of = |view: &View, cell_text: NodeId| {
        let doc = view.editor().view();
        let mut node = cell_text;
        while doc.parent_of(node) != Some(between) {
            node = doc.parent_of(node).unwrap();
        }
        node
    };
    let framed = |view: &mut View, node: NodeId| {
        view.layout(usize::MAX);
        ed_layout::frame(&view.pages().pages()[0], node).is_some()
    };
    let (first, second) = (table_of(&view, inside), table_of(&view, blocks(&view)[6]));
    assert!(view.fold("c1", true));
    // Both tables were made in the clause and say so: the one between two of its blocks and
    // the one after its last block are off the pages with them.
    let says =
        |view: &View, node: NodeId| clause::clause_of(&view.editor().view().node(node).unwrap()).cloned();
    assert_eq!((says(&view, first), says(&view, second)), (Some(Arc::from("c1")), Some(Arc::from("c1"))));
    assert_eq!(on_the_page(&mut view), [0, 1, 8]);
    assert!(!framed(&mut view, first) && !framed(&mut view, second));
    assert!(view.folds_away(inside) && view.folds_away(blocks(&view)[6]));
    // The caret passes over it, no click lands in it.
    caret_to(&mut view, 1, 5);
    assert!(key(&mut view, Go::Right));
    assert_eq!(at(&view).0, 8);
    assert!(key(&mut view, Go::Left));
    assert_eq!(at(&view), (1, 5, Affinity::Before));
    for y in (0..400).step_by(3) {
        view.click(0, pt(60), pt(y), false);
        assert!(!view.folds_away(view.head().unwrap().node), "a click at {y} went into the fold");
    }
    // What someone else writes in a cell of it leaves the clause folded.
    let write_in_cell = |editor: &mut Editor| {
        let at = editor.view().anchor_at(inside, 0, Side::Before).unwrap();
        editor.select(Some(Selection { anchor: at, head: at }));
        editor.run(&Name::new(editing::INSERT_TEXT), &Args::new().with("text", word("x"))).unwrap();
    };
    view.edit(write_in_cell);
    assert_eq!((texts_of(&view)[3].as_str(), view.folded().len()), ("xinside", 1));
    assert_eq!(on_the_page(&mut view), [0, 1, 8]);
    // What the user writes there opens it.
    view.write(write_in_cell);
    assert_eq!((texts_of(&view)[3].as_str(), view.folded().len()), ("xxinside", 0));
    assert!(framed(&mut view, first));
    // Words found in a cell of it open it too.
    assert!(view.fold("c1", true));
    let wanted = ed_engine::Wanted { words: "inside", ..ed_engine::Wanted::default() };
    assert_eq!(view.find(&wanted, Color(0xFFE0_66FF)), 1);
    assert!(view.pick_found(0));
    assert_eq!(view.folded(), NOTHING_FOLDED);
    // Folded and shown again, every page is as it was before anything was written.
    view.write(|editor| (editor.undo(), editor.undo()));
    assert!(view.fold("c1", true) && view.fold("c1", false));
    assert_eq!(drawn(&mut view), whole);
}

#[test]
fn a_folded_clause_ends_where_the_file_for_the_old_editor_ends_it() {
    let mut world = World::new(sheet(260, 2000));
    world.write(&["before", "", "", "after"]);
    world.clause(1, 0, "c1");
    world.type_text("First");
    world.caret(2, 0);
    world.type_text("one");
    world.run(editing::SPLIT_BLOCK, &Args::new());
    world.type_text("stray");
    world.run(editing::SPLIT_BLOCK, &Args::new());
    world.type_text("two");
    world.clause(5, 0, "c2");
    world.type_text("Second");
    world.caret(6, 0);
    world.type_text("three");
    assert_eq!(world.texts(), ["before", "First", "one", "stray", "two", "Second", "three", "after"]);
    let key = attr_key(&Name::new(clause::CLAUSE));
    let said = |doc: &Document, block: usize, value: Option<AttrValue>, n: u64| {
        let op = Op::SetAttr { op: id(7, 900 + n), node: text_blocks(doc)[block], key, value };
        doc.apply(&op).unwrap().0
    };
    let folded = |doc: &Document| -> Vec<String> {
        let fold = world.registry.fold(doc, "c1").unwrap();
        fold.left_out.iter().map(|node| doc.text(*node).unwrap()).collect()
    };
    assert_eq!(folded(world.doc()), ["one", "stray", "two"]);
    // A block of plain text among the clause's ends what stands among them; the blocks that say
    // the clause's name after it are the clause's still, and it is not.
    let apart = said(world.doc(), 3, None, 0);
    assert_eq!(folded(&apart), ["one", "two"]);
    // A clause inside the clause is folded with it, its title too.
    let within = said(world.doc(), 7, Some(word("c1")), 1);
    assert_eq!(folded(&within), ["one", "stray", "two", "Second", "three", "after"]);
    // Another title that says the same name is no part of the body: it stays to be seen.
    let twice = said(&said(world.doc(), 5, Some(word("c1")), 2), 6, Some(word("c1")), 3);
    assert_eq!(folded(&twice), ["one", "stray", "two", "three"]);
}

/// "before", a clause `c1` — "Title", "one", a table made after it, "two", a table made after
/// that — and "after": blocks 0 to 8, the cells being 3–4 and 6–7.
fn a_clause_with_tables() -> World {
    let mut world = World::new(sheet(260, 2000));
    world.write(&["before", "", "after"]);
    world.clause(1, 0, "c1");
    world.type_text("Title");
    world.caret(2, 0);
    world.type_text("one");
    world.run(editing::SPLIT_BLOCK, &Args::new());
    world.type_text("two");
    world.table(2, 1, 2);
    world.table(5, 1, 2);
    world.caret(3, 0);
    world.type_text("inside");
    world.caret(6, 0);
    world.type_text("last");
    assert_eq!(world.texts(), ["before", "Title", "one", "inside", "", "two", "last", "", "after"]);
    world
}

impl World {
    /// The tables that stand in the document itself, each with the clause it says.
    fn tables(&self) -> Vec<Option<String>> {
        let ed_model::Body::Blocks(children) = self.doc().root().body() else { panic!("blocks expected") };
        let live = children.iter().map(ed_model::Child::node).filter(|node| node.is_live());
        let grids = live.filter(|node| matches!(node.body(), ed_model::Body::Grid(_)));
        grids.map(|node| clause::clause_of(node).map(ToString::to_string)).collect()
    }

    fn left_out(&self) -> Vec<bool> {
        let marked = |block: usize| self.attr(block, clause::LEFT_OUT) == Some(AttrValue::Bool(true));
        (0..text_blocks(self.doc()).len()).map(marked).collect()
    }
}

#[test]
fn a_table_made_in_a_clause_is_the_clause_s_in_all_that_is_done_with_the_clause() {
    let mut world = a_clause_with_tables();
    let named = || Args::new().with("id", word("c1"));
    let c1 = || Some("c1".to_owned());
    // Both tables say the clause; one made after a block of no clause says none.
    assert_eq!(world.tables(), [c1(), c1()]);
    world.table(8, 1, 1);
    assert_eq!(world.tables(), [c1(), c1(), None]);
    world.editor.undo().unwrap();
    // The clause is told with all its words, a cell a line, from its first block of text to its last.
    let told = world.registry.ask(&Name::new(clause::CLAUSES), world.doc(), &named()).unwrap();
    let said = |name: &str| told[0].said.get(name).cloned();
    assert_eq!(said("text"), Some(word("one\ninside\n\ntwo\nlast\n")));
    assert_eq!(said("first"), Some(word(&world.block(2).to_string())));
    assert_eq!(
        said("last"),
        Some(word(&world.block(5).to_string())),
        "the last that stands in the body itself"
    );
    // Picked whole, the body ends after the table that stands last in it: at the start of the
    // block after. One that starts with a table is picked from the end of its title.
    world.run(clause::PICK_CLAUSE_BODY, &named());
    assert_eq!((world.kept(), world.head()), ((2, 0), (8, 0)));
    world.caret(2, 0);
    world.run(editing::DELETE_BACKWARD, &Args::new());
    world.table(1, 1, 1);
    assert_eq!(world.texts()[..3], ["before", "Titleone", ""]);
    world.run(clause::PICK_CLAUSE_BODY, &named());
    assert_eq!((world.kept(), world.head()), ((1, 8), (8, 0)));
    world.editor.undo().unwrap();
    world.editor.undo().unwrap();
    assert_eq!(world.texts(), ["before", "Title", "one", "inside", "", "two", "last", "", "after"]);
    // Left, every block of text of its body is struck out, those in the cells too; the title
    // says so of itself. What is made in it then is struck out at once.
    let left =
        |on: bool| named().with("optional", AttrValue::Bool(true)).with("accepted", AttrValue::Bool(on));
    world.run(clause::SET_CLAUSE, &left(false));
    assert_eq!(world.left_out(), [false, false, true, true, true, true, true, true, false]);
    let list = paint(&world.settle()[0]);
    let grey = glyph_runs(&list).iter().filter(|run| run.2 == clause::LEFT).count();
    assert_eq!(grey, 5, "the title, two blocks and two cells with words");
    world.table(5, 1, 1);
    assert_eq!(world.tables(), [c1(), c1(), c1()]);
    assert_eq!(world.left_out(), [false, false, true, true, true, true, true, true, true, false]);
    world.editor.undo().unwrap();
    // Taken after all, nothing is.
    world.run(clause::SET_CLAUSE, &left(true));
    assert!(world.left_out().iter().all(|marked| !marked));
    world.run(clause::SET_CLAUSE, &left(false));
    // Made plain blocks, the tables stay as tables of no clause, and nothing is struck out.
    world.run(clause::UNWRAP_CLAUSE, &named());
    assert_eq!(world.texts(), ["before", "Title", "one", "inside", "", "two", "last", "", "after"]);
    assert_eq!((world.tables(), world.clause_of().concat()), (vec![None, None], String::new()));
    assert!(world.left_out().iter().all(|marked| !marked));
    world.editor.undo().unwrap();
    // Another wording takes the place of all the clause held: the tables are of the old one.
    world.run(clause::SET_CLAUSE_WORDING, &named().with("text", word("A\nB\nC")));
    assert_eq!(
        (world.texts(), world.tables()),
        (["before", "Title", "A", "B", "C", "after"].map(String::from).to_vec(), vec![])
    );
    assert_eq!(world.left_out(), [false, false, true, true, true, false]);
    world.editor.undo().unwrap();
    assert_eq!(world.tables(), [c1(), c1()]);
    // Taken out, the clause goes with its tables.
    world.run(clause::REMOVE_CLAUSE, &named());
    assert_eq!((world.texts(), world.tables()), (["before", "after"].map(String::from).to_vec(), vec![]));
    world.doc().check().unwrap();
}

#[test]
fn a_wording_with_tables_is_the_clause_s_whole_and_a_table_that_stood_there_stays_its_own() {
    let mut world = a_clause_with_tables();
    world
        .run(clause::SET_CLAUSE, &Args::new().with("id", word("c1")).with("optional", AttrValue::Bool(true)));
    world.run(
        clause::SET_CLAUSE,
        &Args::new().with("id", word("c1")).with("accepted", AttrValue::Bool(false)),
    );
    // A wording of a table, words, and a table: it takes the place of all the clause held, and
    // all of it is the clause's — the words after its first table and the table at its end too.
    let cell = |block: usize, text: &str| -> Vec<(String, AttrValue)> {
        let at = |rest: &str| format!("{block}.0.0.{rest}");
        vec![
            (format!("{block}.kind"), word("table")),
            (format!("{block}.rows"), int(1)),
            (format!("{block}.cols"), int(1)),
            (at("n"), int(1)),
            (at("0.n"), int(1)),
            (at("0.0.text"), word(text)),
        ]
    };
    let mut said: Vec<(String, AttrValue)> = vec![("n".to_owned(), int(3)), ("id".to_owned(), word("c1"))];
    said.extend(cell(0, "first cell"));
    said.extend([("1.n".to_owned(), int(1)), ("1.0.text".to_owned(), word("words"))]);
    said.extend(cell(2, "last cell"));
    let mut args = Args::new();
    for (name, value) in said {
        args = args.with(&name, value);
    }
    world.run(paste::PUT_CLAUSE_WORDING, &args);
    assert_eq!(world.texts(), ["before", "Title", "first cell", "words", "last cell", "after"]);
    assert_eq!(world.tables(), [Some("c1".to_owned()), Some("c1".to_owned())]);
    assert_eq!(world.clause_of(), ["", "c1", "", "c1", "", ""]);
    let told = world.registry.ask(&Name::new(clause::CLAUSES), world.doc(), &Args::new()).unwrap();
    assert_eq!(told[0].said.get("text"), Some(&word("first cell\nwords\nlast cell")));
    // The clause was left: what was written is struck out with it, and the block after is not.
    assert_eq!(world.left_out(), [false, false, true, true, true, false]);
    // A table that stood after a block of no clause, and comes to stand after the clause's last
    // block when that block goes, is not the clause's — also when a row is added to it.
    let mut world = World::new(sheet(260, 2000));
    world.write(&["before", "", "", "after"]);
    world.clause(1, 0, "c1");
    world.type_text("Title");
    world.caret(2, 0);
    world.type_text("one");
    world.table(3, 1, 1);
    assert_eq!(
        (world.texts(), world.tables()),
        (["before", "Title", "one", "", "", "after"].map(String::from).to_vec(), vec![None])
    );
    world.caret(3, 0);
    world.run(editing::DELETE_BACKWARD, &Args::new());
    assert_eq!(world.texts(), ["before", "Title", "one", "", "after"]);
    world.caret(3, 0);
    world.run(table::ADD_ROW, &Args::new());
    assert_eq!(world.tables(), [None]);
    let fold = world.registry.fold(world.doc(), "c1").unwrap();
    assert_eq!(fold.left_out, [world.block(2)]);
}

/// The page a block's first line is on.
fn page_of(pages: &[Page], node: NodeId) -> usize {
    pages.iter().position(|page| ed_layout::frame(page, node).is_some()).unwrap()
}

fn sections_world() -> World {
    let mut world = World::new(sheet(260, 400));
    world.write(&["one", "two", "three", "four", "five"]);
    world
}

fn from_block(world: &World, from: usize, until: Option<usize>) -> Args {
    let args = Args::new().with("from", word(&world.block(from).to_string()));
    match until {
        Some(until) => args.with("until", word(&world.block(until).to_string())),
        None => args,
    }
}

#[test]
fn a_section_break_starts_a_page_on_its_own_sheet() {
    let mut world = sections_world();
    let wide = from_block(&world, 2, None)
        .with(document::PAGE_WIDTH, int(400 * 64))
        .with(document::PAGE_HEIGHT, int(260 * 64));
    world.run(document::SET_SECTION, &wide.with(document::MARGIN_START, int(30 * 64)));
    let pages = world.settle();
    assert_eq!(pages.len(), 2);
    assert_eq!(page_of(&pages, world.block(1)), 0);
    assert_eq!(page_of(&pages, world.block(2)), 1);
    assert_eq!(page_of(&pages, world.block(4)), 1);
    assert_eq!(pages[0].sheet, sheet(260, 400));
    assert_eq!(
        (pages[1].sheet.width, pages[1].sheet.height, pages[1].sheet.start),
        (pt(400), pt(260), pt(30))
    );
    assert_eq!(pages[1].section, Some(world.block(2)));
    // A click on the wide page finds the text where that page has it, past the narrow page's edge.
    let frame = ed_layout::frame(&pages[1], world.block(2)).unwrap();
    assert_eq!(frame.x, pt(30));
    assert_eq!(frame.width, pt(400 - 30 - 10));
    let hit = ed_layout::hit(&pages[1], pt(300), frame.y.plus(pt(2))).unwrap();
    assert_eq!(hit.node, world.block(2));
    // Taken back, the document is one sheet again.
    world.editor.undo().unwrap();
    let pages = world.settle();
    assert_eq!(pages.len(), 1);
    assert!(world.attr(2, document::SECTION).is_none());
    // A section that starts at the first block has the first page.
    world.run(
        document::SET_SECTION,
        &from_block(&world, 0, Some(1)).with(document::PAGE_WIDTH, int(300 * 64)),
    );
    let pages = world.settle();
    assert_eq!((pages.len(), pages[0].sheet.width, pages[1].sheet.width), (2, pt(300), pt(260)));
}

#[test]
fn set_section_for_one_page_gives_back_the_sheet_after_it() {
    let mut world = sections_world();
    world.run(document::SET_PAGE, &Args::new().with(document::MARGIN_TOP, int(20 * 64)));
    let wide = from_block(&world, 1, Some(3)).with(document::PAGE_WIDTH, int(500 * 64));
    world.run(document::SET_SECTION, &wide.with(document::PAGE_HEIGHT, int(300 * 64)));
    let pages = world.settle();
    assert_eq!(pages.len(), 3);
    let on = |world: &World, block| page_of(&pages, world.block(block));
    assert_eq!((on(&world, 0), on(&world, 1), on(&world, 2), on(&world, 3), on(&world, 4)), (0, 1, 1, 2, 2));
    assert_eq!((pages[1].sheet.width, pages[1].sheet.height, pages[1].sheet.top), (pt(500), pt(300), pt(20)));
    assert_eq!(pages[2].sheet, pages[0].sheet);
    assert_eq!(world.attr(3, document::SECTION), Some(AttrValue::Bool(true)));
    // Copied, the block that starts the section says so, for a page of this editor to read back.
    let prose = world.registry.prose(world.doc(), sheet(260, 400));
    let ed_api::inline::Piece::Text(second) = &prose.body[1] else { panic!("a paragraph") };
    let set = second.set.as_deref().unwrap_or_default();
    assert!(set.contains("section=1;page-width=32000;page-height=19200"), "{set}");
    // A margin set from the second section on holds there and after it, not before.
    world
        .run(document::SET_SECTION, &from_block(&world, 1, None).with(document::MARGIN_BOTTOM, int(40 * 64)));
    let pages = world.settle();
    let bottoms: Vec<Au> = pages.iter().map(|page| page.sheet.bottom).collect();
    assert_eq!(bottoms, [pt(10), pt(40), pt(40)]);
    // Against a block before the start, or the start itself, the command is refused.
    let wrong = from_block(&world, 3, Some(1)).with(document::MARGIN_TOP, int(0));
    assert!(world.try_run(document::SET_SECTION, &wrong).is_err());
}

#[test]
fn the_whole_document_takes_away_what_sections_said() {
    let mut world = sections_world();
    let wide = from_block(&world, 1, Some(3)).with(document::PAGE_WIDTH, int(500 * 64));
    world.run(document::SET_SECTION, &wide);
    assert_eq!(world.settle().len(), 3);
    world.run(document::SET_SECTION, &Args::new().with(document::PAGE_WIDTH, int(300 * 64)));
    let pages = world.settle();
    assert_eq!(pages.len(), 1);
    assert_eq!(pages[0].sheet.width, pt(300));
    assert!((0..5).all(|block| world.attr(block, document::SECTION).is_none()));
    assert!((0..5).all(|block| world.attr(block, document::PAGE_WIDTH).is_none()));
    // A break put in at the caret cuts the paragraph there and starts a page with its second half.
    world.caret(2, 2);
    world.run(document::INSERT_SECTION, &Args::new());
    assert_eq!(world.doc().text(world.block(2)).unwrap(), "th");
    assert_eq!(world.attr(3, document::SECTION), Some(AttrValue::Bool(true)));
    let pages = world.settle();
    assert_eq!(page_of(&pages, world.block(3)), 1);
    let id = word(&world.block(3).to_string());
    world.run(document::REMOVE_SECTION, &Args::new().with("id", id));
    assert_eq!(world.settle().len(), 1);
}

#[test]
fn page_numbers_restart_in_a_section_and_are_written_in_its_digits() {
    let mut world = World::new(sheet(260, 120));
    let long = "agreement ".repeat(40);
    world.write(&[&long, &long, &long, &long]);
    world.run(document::SET_SECTION, &Args::new().with(document::PAGE_NUMBERS, word("foot-center")));
    let restart = from_block(&world, 2, None).with(document::PAGE_NUMBER_START, int(1));
    world.run(document::SET_SECTION, &restart.with(document::PAGE_NUMBER_DIGITS, word("roman")));
    let pages = world.settle();
    let second = page_of(&pages, world.block(2));
    let shown: Vec<usize> = pages.iter().map(|page| page.shown).collect();
    let expected: Vec<usize> = (1..=second).chain(1..=pages.len() - second).collect();
    assert_eq!(shown, expected);
    // Each page draws its number: the section's pages more marks than the first's in Roman.
    let drawn = |page: usize| world.pages.show(page).unwrap().items.len() - paint(&pages[page]).items.len();
    assert!(drawn(0) > 0 && drawn(second) > 0);
    assert_eq!(ed_api::inline::numeral(14, ed_api::inline::Digits::Roman), "xiv");
    assert_eq!(ed_api::inline::numeral(2026, ed_api::inline::Digits::RomanUpper), "MMXXVI");
    assert_eq!(ed_api::inline::numeral(105, ed_api::inline::Digits::Arabic), "١٠٥");
    assert_eq!(ed_api::inline::numeral(0, ed_api::inline::Digits::Roman), "0");
    // A section that shows none leaves its pages without.
    world.run(document::SET_SECTION, &from_block(&world, 2, None).with(document::PAGE_NUMBERS, word("none")));
    let pages = world.settle();
    let second = page_of(&pages, world.block(2));
    assert_eq!(world.pages.show(second).unwrap().items.len(), paint(&pages[second]).items.len());
    // The question tells both sections.
    let told =
        world.editor.registry().ask(&Name::new(document::SECTIONS), world.doc(), &Args::new()).unwrap();
    assert_eq!(told.len(), 2);
    assert_eq!(told[1].of, Some(world.block(2)));
    assert_eq!(told[1].said.get(document::PAGE_NUMBERS), Some(&word("none")));
    assert_eq!(told[0].said.get(document::PAGE_NUMBERS), Some(&word("foot-center")));
    // Read as prose, each section starts at its block and says its numbers.
    let prose = world.registry.prose(world.doc(), sheet(260, 120));
    let starts: Vec<usize> = prose.sections.iter().map(|section| section.at).collect();
    assert_eq!(starts, [0, 2]);
    assert!(prose.sections[0].numbers.is_some() && prose.sections[1].numbers.is_none());
    assert_eq!(prose.sections[1].first_number, Some(1));
}

#[test]
fn parallel_columns_preserve_blocks_fields_and_one_step_undo() {
    let mut world = World::new(sheet(480, 800));
    world.write(&["شروط العقد", "Annual rent"]);
    world.field(0, 0, "tenant", "Tenant", "text");
    let before = world.texts();
    let first = world.block(0);
    let second = world.block(1);
    let args = Args::new().with("languages", word("ar en")).with("part", word("part-a"));
    world.run("split-languages", &args);
    assert_eq!(world.texts(), [before[0].as_str(), "", "", "Annual rent", ""]);
    assert_eq!((world.block(0), world.block(3)), (first, second));
    let cells = world.registry.ask(&Name::new("languages"), world.doc(), &Args::new()).unwrap();
    assert_eq!(cells.len(), 4);
    assert_eq!(cells[0].said.str("part"), Ok("part-a"));
    assert_eq!(cells[3].said.str("lang"), Ok("en"));
    assert_eq!(cells[3].said.str("text"), Ok("Annual rent"));
    let fields = world.registry.ask(&Name::new(field::FIELDS), world.doc(), &Args::new()).unwrap();
    assert_eq!(fields.len(), 1);
    assert_eq!(fields[0].said.str("id"), Ok("tenant"));
    world.settle();
    assert_eq!(world.try_run("split-languages", &args), Ok(Ran::NotApplicable));
    let keep = Args::new().with("table", word(cells[0].said.str("table").unwrap())).with("keep", word("ar"));
    world.run("unsplit-languages", &keep);
    assert_eq!(world.texts(), [before[0].as_str(), "Annual rent", ""]);
    assert!(world.doc().node(second).unwrap().is_live());
    let single = world.settle();
    assert_eq!(rules(&paint(&single[0])), []);
    world.editor.undo().unwrap();
    assert_eq!(world.texts(), [before[0].as_str(), "", "", "Annual rent", ""]);
    world.editor.undo().unwrap();
    assert_eq!(world.texts(), before);
    assert_eq!((world.block(0), world.block(1)), (first, second));
}

#[test]
fn language_rows_stack_or_hide_and_keep_translations_when_reordered() {
    let mut world = World::new(sheet(480, 800));
    world.write(&["عقد", "مدة العقد"]);
    world.run("split-languages", &Args::new().with("languages", word("ar en")));
    let original = world.block(0);
    world.caret(1, 0);
    world.type_text("Contract");
    let translation = world.block(1);
    world.field(1, 0, "client", "Client", "text");
    let ask = |w: &World| w.registry.ask(&Name::new("languages"), w.doc(), &Args::new()).unwrap();
    let cells = ask(&world);
    let target = Args::new().with("table", word(cells[0].said.str("table").unwrap()));
    let first = target.clone().with("cell", word(cells[0].said.str("cell").unwrap()));
    let shown = first.clone().with("show", word("ar"));
    world.run("set-row-show", &shown);
    let hidden = ask(&world);
    assert_eq!(hidden[1].said.get("hidden"), Some(&AttrValue::Bool(true)));
    assert_eq!(hidden[1].said.str("text"), Ok("\u{fffc}Contract"));
    let blocks = text_blocks(world.doc());
    assert!(blocks.contains(&original) && !blocks.contains(&translation));
    world.run("set-row-show", &first.with("show", word("all")));
    let pages = world.settle();
    let geometry = world.pages.geometry();
    let stacked = pieces(&pages[0], &geometry);
    assert!(stacked[1].y > stacked[0].y);
    assert_eq!(stacked[2].y, stacked[3].y);
    world.run("set-row-show", &target.clone().with("show", AttrValue::Null));
    world.run("set-languages", &target.clone().with("languages", word("en ar fr")).with("gap", word("lg")));
    assert_eq!(world.block(0), translation);
    assert_eq!(world.block(1), original);
    assert_eq!(world.texts()[2], "");
    assert_eq!(ask(&world).len(), 6);
    world.run("set-languages", &target.with("languages", word("en ar")).with("widths", word("narrow-start")));
    assert_eq!(ask(&world)[0].said.str("widths"), Ok("narrow-start"));
    assert_eq!(world.block(0), translation);
    world.editor.undo().unwrap();
    assert_eq!(ask(&world).len(), 6);
    world.editor.undo().unwrap();
    assert_eq!(world.block(0), original);
    assert_eq!(world.block(1), translation);
    world.settle();
}

#[test]
fn language_selection_expands_to_the_clause_and_spacing_changes_gutter_only() {
    let mut world = World::new(sheet(480, 800));
    world.write(&["intro", ""]);
    world.clause(1, 0, "contract");
    world.type_text("Payment");
    world.caret(2, 0);
    world.type_text("Terms");
    let first = world.block(1);
    let last = world.block(2);
    let name = word(&last.to_string());
    world.run(
        "split-languages",
        &Args::new().with("languages", word("en ar")).with("from", name.clone()).with("to", name),
    );
    let cells = world.registry.ask(&Name::new("languages"), world.doc(), &Args::new()).unwrap();
    assert_eq!(cells.len(), 2);
    assert_eq!(cells[0].said.str("text"), Ok("Payment\nTerms"));
    assert_eq!((world.block(1), world.block(2)), (first, last));
    assert_eq!(world.texts()[0], "intro");
    let small = world.settle();
    let x = pieces(&small[0], &world.pages.geometry())[3].x;
    world.run(
        "set-languages",
        &Args::new()
            .with("table", word(cells[0].said.str("table").unwrap()))
            .with("languages", word("en ar"))
            .with("gap", word("lg")),
    );
    let large = world.settle();
    assert_eq!(pieces(&large[0], &world.pages.geometry())[3].x, x.plus(pt(9)));
    assert!(world.try_run("split-languages", &Args::new().with("languages", word("ar ar"))).is_err());
}

#[test]
fn splitting_a_mixed_contract_pairs_runs_and_restores_both_languages() {
    let mut world = World::new(sheet(480, 800));
    world.write(&["الأول", "الثاني", "First", "Second", "الثالث", "Third"]);
    let original = world.texts();
    let args = Args::new().with("languages", word("ar en")).with("pair", AttrValue::Bool(true));
    world.run("split-languages", &args);
    assert_eq!(world.texts(), ["الأول", "First", "الثاني", "Second", "الثالث", "Third", ""]);
    let cells = world.registry.ask(&Name::new("languages"), world.doc(), &Args::new()).unwrap();
    let table = Args::new().with("table", word(cells[0].said.str("table").unwrap()));
    world.run("set-row-show", &table.clone().with("show", word("en")));
    assert_eq!(world.texts(), ["First", "Second", "Third", ""]);
    world.run("set-row-show", &table.with("show", AttrValue::Null));
    assert_eq!(world.texts(), ["الأول", "First", "الثاني", "Second", "الثالث", "Third", ""]);
    for _ in 0..3 {
        world.editor.undo().unwrap();
    }
    assert_eq!(world.texts(), original);
}

#[test]
fn a_page_relative_field_keeps_its_position_when_its_paragraph_moves() {
    let mut world = World::new(sheet(260, 2000));
    world.write(&["before", "anchor", "after"]);
    world.field(1, 4, "sign", "Sign", "signature");
    let set = |y| Args::new().with("id", word("sign")).with("x", int(640)).with("y", int(y));
    world.run(field::SET_FIELD, &set(6400).with("page-relative", AttrValue::Bool(true)));
    let place = |world: &mut World| {
        let rect = boxes(&paint(&world.settle()[0]))[0].1;
        (rect.x, rect.y)
    };
    assert_eq!(place(&mut world), (pt(10), pt(100)));
    world.caret(0, 0);
    world.run(editing::SPLIT_BLOCK, &Args::new());
    assert_eq!(place(&mut world), (pt(10), pt(100)));
    world.run(field::SET_FIELD, &set(9600));
    assert_eq!(place(&mut world), (pt(10), pt(150)));
    world.run(field::SET_FIELD, &set(9600).with("page-relative", AttrValue::Bool(false)));
    assert_ne!(place(&mut world).1, pt(150));
}

#[test]
fn a_field_assigned_to_a_sheet_stays_there_after_a_break_in_the_body() {
    let mut world = World::new(sheet(260, 500));
    world.write(&["before", "anchor", "after"]);
    world.field(1, 4, "sign", "Sign", "signature");
    let set = Args::new()
        .with("id", word("sign"))
        .with("x", int(640))
        .with("y", int(25600))
        .with("page-relative", AttrValue::Bool(true))
        .with("sheet-index", int(0));
    world.run(field::SET_FIELD, &set);
    world.caret(1, 0);
    world.run(paragraph::SET_KEEP, &Args::new().with(paragraph::PAGE_BREAK, AttrValue::Bool(true)));
    let pages = world.settle();
    assert_eq!(pages.len(), 2);
    assert_eq!(boxes(&paint(&pages[0])).len(), 1);
    assert_eq!(boxes(&paint(&pages[1])).len(), 0);
    let node = world.block(1);
    let (sheet, rect) = world.pages.object(node, 4).unwrap();
    assert_eq!((sheet, rect.x, rect.y), (0, pt(10), pt(400)));
    assert_eq!(world.pages.places().object(node, 4), Some((sheet, rect)));
    assert_eq!(world.pages.places().object_boxes(node, 4), vec![rect]);
    // Editable exports use a host on the requested page, while ordinary
    // prose and the source document keep their original anchor.
    let anchored = |prose: ed_api::inline::Prose| {
        prose
            .body
            .iter()
            .enumerate()
            .filter_map(|(i, p)| {
                let ed_api::inline::Piece::Text(p) = p else { return None };
                p.text
                    .iter()
                    .any(|s| s.look.object.as_ref().is_some_and(|o| o.sheet_index == Some(0)))
                    .then_some(i)
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(anchored(world.registry.prose_on_pages(world.doc(), &world.pages)), [0]);
    assert_eq!(anchored(world.registry.prose(world.doc(), world.pages.geometry())), [1]);
    world.run(field::REMOVE_FIELD, &Args::new().with("id", word("sign")));
    let pages = world.settle();
    assert!(pages.iter().all(|p| boxes(&paint(p)).is_empty()));
}

#[test]
fn the_paragraph_and_the_field_at_its_start_report_different_kinds_of_positions() {
    let mut world = World::new(sheet(260, 500));
    world.write(&["Text"]);
    world.field(0, 0, "initial", "Initial", "initials");
    let ask = |name| world.registry.ask(&Name::new(name), world.doc(), &Args::new()).unwrap();
    let fields = ask(field::FIELDS);
    let paragraphs = ask(paragraph::BLOCKS);
    assert_eq!(fields[0].at, paragraphs[0].at);
    assert!(fields[0].object);
    assert!(!paragraphs[0].object);
}

#[test]
fn an_overhanging_picture_can_be_written_in_page_coordinates_without_moving_inline_text() {
    use ed_api::inline::Piece;
    let mut world = World::new(sheet(260, 2000));
    world.write(&["a😀bc"]);
    let far = |points: i32| int(i64::from(pt(points).0));
    world.caret(0, 3);
    world.run(
        image::INSERT_IMAGE,
        &Args::new()
            .with("width", far(40))
            .with("height", far(20))
            .with("src", word("/stamp.png"))
            .with("x", far(-15))
            .with("y", far(8)),
    );
    world.settle();
    let anchor = |pieces: &[Piece]| {
        let Piece::Text(passage) = &pieces[0] else { panic!() };
        passage.text.iter().find_map(|run| run.look.object.clone()).unwrap()
    };
    let ordinary = world.registry.prose(world.doc(), world.pages.geometry());
    assert!(!anchor(&ordinary.body).page_relative);
    let projected = world.registry.prose_on_pages(world.doc(), &world.pages);
    let object = anchor(&projected.body);
    assert!(object.page_relative);
    let (page, rect) = world.pages.object(text_blocks(world.doc())[0], 3).unwrap();
    assert_eq!(object.sheet_index, Some(page));
    assert_eq!(object.float, Some((rect.x, rect.y)));
}

#[test]
fn typing_in_parallel_columns_reuses_the_same_numbers_but_a_list_edit_recounts() {
    let mut world = World::new(sheet(480, 800));
    world.write(&["شروط العقد", "Annual rent"]);
    world.run("split-languages", &Args::new().with("languages", word("ar en")).with("part", word("terms")));
    world.list(0, list::DECIMAL);
    world.settle();
    let first = world.block(0);
    let original = Arc::clone(&world.pages.labels()[&first]);
    world.caret(0, 0);
    world.type_text("نص ");
    world.settle();
    assert!(Arc::ptr_eq(&world.pages.labels()[&first], &original));
    world.list(0, list::BULLET);
    world.settle();
    assert_ne!(world.pages.labels().get(&first), Some(&original));
    assert_eq!(*world.pages.labels(), world.registry.layouts().labels(world.doc()));
}

#[test]
fn clause_queries_follow_title_order_and_keep_the_matching_body() {
    let mut world = World::new(sheet(480, 800));
    world.write(&["intro", ""]);
    world.clause(1, 0, "alpha");
    world.type_text("First written");
    world.caret(2, 0);
    world.type_text("Later body");
    world.clause(0, 1, "zulu");
    world.type_text("Earlier");
    world.caret(2, 0);
    world.type_text("Earlier body");
    let query = |args: &Args| world.registry.ask(&Name::new(clause::CLAUSES), world.doc(), args).unwrap();
    let all = query(&Args::new());
    assert_eq!(all.len(), 2);
    for (i, (id, body)) in [("zulu", "Earlier body"), ("alpha", "Later body")].into_iter().enumerate() {
        assert_eq!(all[i].said.str("id"), Ok(id));
        assert_eq!(all[i].said.str("text"), Ok(body));
        assert_eq!(query(&Args::new().with("id", word(id))), [all[i].clone()]);
    }
}

#[test]
fn field_geometry_answers_have_the_same_identity_and_no_private_payload() {
    let mut world = World::new(sheet(320, 600));
    world.write(&["First", "Second"]);
    world.field(0, 1, "one", "Sensitive name", "signature");
    world.field(1, 0, "two", "Recipient", "text");
    let query = |args: &Args| world.registry.ask(&Name::new(field::FIELDS), world.doc(), args).unwrap();
    let complete = query(&Args::new());
    let geometry = query(&Args::new().with("geometry", AttrValue::Bool(true)));
    assert_eq!(geometry.len(), 2);
    let versioned = Args::new().with("revision", AttrValue::Bool(true));
    let ordinary = query(&versioned);
    let compact = query(&versioned.with("geometry", AttrValue::Bool(true)));
    for (item, all) in compact.iter().zip(ordinary) {
        for name in ["revision", "floats", "flows", "id"] {
            assert_eq!(item.said.get(name), all.said.get(name));
        }
        assert!(item.said.get("name").is_none());
    }
    for (item, all) in geometry.iter().zip(complete) {
        assert_eq!(item.at, all.at);
        assert!(item.object);
        for name in ["id", "flows"] {
            assert_eq!(item.said.get(name), all.said.get(name));
        }
        assert!(item.said.iter().all(|(key, _)| matches!(key, "id" | "flows")));
    }
}

#[test]
fn paginated_word_prose_keeps_a_short_page_opening_together() {
    use ed_api::inline::{Piece, Prose};
    let mut world = World::new(sheet(260, 20 + 8 * 16));
    world.write(&["short"; 12]);
    world.settle();
    let second = (0..12).find(|i| world.pages.frame(world.block(*i)).unwrap().0 == 1).unwrap();
    let keeps = |prose: Prose| {
        prose
            .body
            .into_iter()
            .enumerate()
            .filter_map(|(i, p)| {
                let Piece::Text(p) = p else { return None };
                assert!(!p.block.rules.keep.break_before);
                p.block.rules.keep.with_next.then_some(i)
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(keeps(world.registry.prose_on_pages(world.doc(), &world.pages)), [second]);
    assert_eq!(keeps(world.registry.prose(world.doc(), world.pages.geometry())), [] as [usize; 0]);
}

#[test]
fn paginated_word_prose_anchors_an_illustration_on_a_table_only_sheet() {
    use ed_api::inline::Piece;
    let mut world = World::new(sheet(260, 20 + 6 * 16));
    world.write(&["before", "after"]);
    world.table(0, 1, 2);
    world.name_cells();
    let end = world.texts().len() - 1;
    world.field(end, 1, "mark", "Sign", "signature");
    world.run(
        field::SET_FIELD,
        &Args::new()
            .with("id", word("mark"))
            .with("x", int(640))
            .with("y", int(5000))
            .with("page-relative", AttrValue::Bool(true))
            .with("sheet-index", int(1)),
    );
    world.caret(0, 0);
    world.run(paragraph::SET_SPACING, &Args::new().with(paragraph::SPACE_AFTER, int(i64::from(pt(90).0))));
    for at in [3, end] {
        world.caret(at, 0);
        world.run(paragraph::SET_KEEP, &Args::new().with(paragraph::PAGE_BREAK, AttrValue::Bool(true)));
    }
    world.settle();
    assert_eq!(world.pages.frame(world.block(1)).unwrap().0, 1);
    assert!(world.pages.frame(world.block(end)).unwrap().0 > 1);
    let table_has_mark = |body: &[Piece]| {
        let Piece::Grid(grid) = &body[1] else { panic!("expected table") };
        let Piece::Text(p) = &grid.rows[0].cells[0].pieces[0] else { panic!("cell paragraph") };
        p.text.iter().any(|s| s.look.object.as_ref().is_some_and(|o| o.sheet_index == Some(1)))
    };
    assert!(table_has_mark(&world.registry.prose_on_pages(world.doc(), &world.pages).body));
    assert!(!table_has_mark(&world.registry.prose(world.doc(), world.pages.geometry()).body));
}

#[test]
fn word_can_group_the_opening_lines_only_when_the_last_sheet_has_room() {
    use ed_api::inline::Piece;
    for (count, expected) in [(20, vec![8, 9, 16]), (23, vec![8, 9, 16]), (24, vec![8, 16])] {
        let mut world = World::new(sheet(260, 20 + 8 * 16));
        world.write(&vec!["short"; count]);
        world.settle();
        let projected = world.registry.prose_on_pages(world.doc(), &world.pages);
        let kept = projected
            .body
            .iter()
            .enumerate()
            .filter_map(|(i, p)| {
                let Piece::Text(p) = p else { return None };
                p.block.rules.keep.with_next.then_some(i)
            })
            .collect::<Vec<_>>();
        assert_eq!(kept, expected);
    }
}

#[test]
fn word_keeps_a_continuation_with_the_next_paragraph_before_a_short_final_sheet() {
    use ed_api::inline::Piece;
    for (count, keep) in [(14, true), (17, false)] {
        let mut world = World::new(sheet(260, 20 + 8 * 16));
        let mut paragraphs = vec!["short"; count];
        paragraphs[6] = LATIN;
        world.write(&paragraphs);
        world.settle();
        assert_eq!(world.pages.places().frames(world.block(6)).len(), 2);
        let projected = world.registry.prose_on_pages(world.doc(), &world.pages);
        let Piece::Text(p) = &projected.body[6] else { panic!("expected text") };
        assert_eq!(p.block.rules.keep.with_next, keep);
    }
}

#[test]
fn word_projects_a_line_of_a_tall_font_as_tall_as_it_is_set_with_its_sizes_mixed_or_not() {
    use ed_api::inline::{Leading, Piece};
    for (to, expected) in [(4, Leading::Exact(pt(24))), (2, Leading::Exact(pt(24)))] {
        let mut world = World::new(sheet(260, 500));
        world.write(&["abcd"]);
        world.run(paragraph::SET_LINE_HEIGHT, &Args::new().with("of-size", int(1500)));
        world.pick(0, 0, to);
        world.run(marks::SET_FONT, &Args::new().with("value", word("amiri")));
        world.run(marks::SET_SIZE, &Args::new().with("value", int(i64::from(pt(16).0))));
        world.settle();
        let leading = |p: &Piece| {
            let Piece::Text(p) = p else { panic!("expected text") };
            p.block.leading
        };
        assert_eq!(leading(&world.registry.prose_on_pages(world.doc(), &world.pages).body[0]), expected);
        assert_eq!(
            leading(&world.registry.prose(world.doc(), world.pages.geometry()).body[0]),
            Leading::OfSize(1500)
        );
    }
}

#[test]
fn word_accounts_for_the_descender_below_a_tall_inline_picture() {
    use ed_api::inline::Piece;
    let mut world = World::new(sheet(260, 500));
    world.write(&["a b"]);
    world.picture(0, 1, 60, 48);
    world.run(paragraph::SET_LINE_HEIGHT, &Args::new().with("of-size", int(1500)));
    world.run(paragraph::SET_SPACING, &Args::new().with(paragraph::SPACE_BEFORE, int(i64::from(pt(12).0))));
    let pages = world.settle();
    let below = pieces(&pages[0], &world.pages.geometry())[0].text.para.shaped.strut.1;
    assert!(below > Au::ZERO);
    let gap = |p: &Piece| {
        let Piece::Text(p) = p else { panic!("expected text") };
        p.block.rules.space_before
    };
    assert_eq!(
        gap(&world.registry.prose_on_pages(world.doc(), &world.pages).body[0]),
        pt(12).minus(Au(below.0 / 2))
    );
    assert_eq!(gap(&world.registry.prose(world.doc(), world.pages.geometry()).body[0]), pt(12));
}

#[test]
fn word_links_a_rule_or_standalone_picture_only_at_a_natural_opening() {
    use ed_api::inline::Piece;
    for offset in [8, 9] {
        for picture in [false, true] {
            let mut world = World::new(sheet(260, 20 + 8 * 16));
            let mut lines = ["short"; 12];
            lines[offset] = "";
            world.write(&lines);
            if picture {
                world.picture(offset, 0, 20, 12);
            } else {
                world.caret(offset, 0);
                world.run(rule::INSERT_RULE, &Args::new());
                world.type_text("below");
            }
            world.settle();
            assert_eq!(world.pages.frame(world.block(offset)).unwrap().0, 1);
            let keeps = |p: &Piece| {
                let Piece::Text(p) = p else { panic!("expected passage") };
                assert!(!p.block.rules.keep.break_before);
                p.block.rules.keep.with_next
            };
            let paged = world.registry.prose_on_pages(world.doc(), &world.pages);
            assert_eq!(keeps(&paged.body[offset]), offset == 8);
            assert!(!keeps(&world.registry.prose(world.doc(), world.pages.geometry()).body[offset]));
        }
    }
}

fn fill_last_page(world: &mut World) {
    world.settle();
    assert_eq!(world.pages.pages().len(), 1);
    let mut sheet = world.pages.geometry();
    sheet.height = world.pages.pages()[0].body.size.block.plus(sheet.top).plus(sheet.bottom);
    world.pages.set_geometry(sheet);
    world.settle();
    assert_eq!(world.pages.pages().len(), 1);
}

#[test]
fn word_counts_the_border_and_merged_cell_padding_once_on_a_full_sheet() {
    use ed_api::inline::{Leading, Piece};
    let mut world = World::new(sheet(260, 1000));
    world.write(&["", "table"]);
    world.caret(0, 0);
    world.run(paragraph::SET_LINE_HEIGHT, &Args::new().with("of-size", int(1600)));
    world.run(rule::INSERT_RULE, &Args::new());
    world.table(2, 2, 3);
    world.across((3, 0), (7, 0));
    world.run(table::MERGE_CELLS, &Args::new());
    world.caret(3, 0);
    world.run(table::SET_ROW_HEIGHT, &Args::new().with("height", int(i64::from(pt(60).0))));
    fill_last_page(&mut world);
    let original = world.registry.prose(world.doc(), world.pages.geometry());
    let paged = world.registry.prose_on_pages(world.doc(), &world.pages);
    let Piece::Grid(grid) = &paged.body[3] else { panic!("expected table") };
    let Piece::Grid(before) = &original.body[3] else { panic!("expected table") };
    assert_eq!(before.rows[0].height, Some(pt(60)));
    let pad = grid.pad_down.minus(grid.rule_inset);
    assert!(pad > Au::ZERO);
    assert_eq!(grid.rows[0].height, Some(pt(60).minus(pad.times(2))));
    let Piece::Text(rule) = &paged.body[0] else { panic!("expected rule") };
    let Piece::Text(old) = &original.body[0] else { panic!("expected rule") };
    assert_eq!(old.block.leading, Leading::OfSize(1600));
    let height = world.pages.frame(world.block(0)).unwrap().1.height;
    assert_eq!(rule.block.leading, Leading::Exact(height.minus(Au(112))));
}

#[test]
fn word_preserves_the_depth_of_a_wrapped_paragraph_with_a_taller_first_word() {
    use ed_api::inline::{Leading, Piece};
    let mut world = World::new(sheet(260, 1000));
    world.write(&[LATIN]);
    world.run(paragraph::SET_LINE_HEIGHT, &Args::new().with("of-size", int(1500)));
    world.pick(0, 0, 3);
    world.run(marks::SET_FONT, &Args::new().with("value", word("amiri")));
    world.run(marks::SET_SIZE, &Args::new().with("value", int(i64::from(pt(13).0))));
    fill_last_page(&mut world);
    let projected = world.registry.prose_on_pages(world.doc(), &world.pages);
    let Piece::Text(p) = &projected.body[0] else { panic!("expected paragraph") };
    let geometry = world.pages.geometry();
    let page = &world.pages.pages()[0];
    let parts = pieces(page, &geometry);
    let para = &parts[0].text.para;
    assert!(para.rows.len() > 1);
    assert!(para.rows[0].height > para.rows[1].height);
    assert_eq!(p.block.leading, Leading::Exact(Au(para.height.0 / para.rows.len() as i32)));
}

#[test]
fn word_is_given_the_height_of_lines_that_are_all_as_tall() {
    use ed_api::inline::{Leading, Piece};
    // Lines of one size, a share of it shorter than its font asks: a reader would set them as its font asks.
    for (scale, size, rows) in [(1000, 12, LATIN), (1300, 15, LATIN), (1400, 15, "abcd")] {
        let mut world = World::new(sheet(260, 1000));
        world.write(&[rows]);
        world.run(paragraph::SET_LINE_HEIGHT, &Args::new().with("of-size", int(scale)));
        world.pick(0, 0, rows.len());
        world.run(marks::SET_FONT, &Args::new().with("value", word("amiri")));
        world.run(marks::SET_SIZE, &Args::new().with("value", int(i64::from(pt(size).0))));
        world.settle();
        let projected = world.registry.prose_on_pages(world.doc(), &world.pages);
        let Piece::Text(p) = &projected.body[0] else { panic!("expected paragraph") };
        let tall = Au(i32::try_from(i64::from(pt(size).0) * scale / 1000).unwrap());
        assert_eq!(p.block.leading, Leading::Exact(tall), "{scale} {size}");
    }
}

#[test]
fn word_is_given_the_height_of_lines_in_a_cell_that_are_all_as_tall() {
    use ed_api::inline::{Leading, Piece};
    let mut world = World::new(sheet(260, 1000));
    world.write(&["x"]);
    world.table(0, 1, 1);
    let cell = (0..world.texts().len()).find(|block| world.texts()[*block].is_empty()).unwrap();
    world.caret(cell, 0);
    world.type_text(LATIN);
    world.run(paragraph::SET_LINE_HEIGHT, &Args::new().with("of-size", int(1000)));
    world.pick(cell, 0, LATIN.len());
    world.run(marks::SET_FONT, &Args::new().with("value", word("amiri")));
    world.run(marks::SET_SIZE, &Args::new().with("value", int(i64::from(pt(12).0))));
    world.settle();
    let projected = world.registry.prose_on_pages(world.doc(), &world.pages);
    let grid =
        projected.body.iter().find_map(|piece| if let Piece::Grid(grid) = piece { Some(grid) } else { None });
    let Some(Piece::Text(p)) = grid.and_then(|grid| grid.rows[0].cells[0].pieces.first()) else {
        panic!("expected a paragraph in a cell")
    };
    assert_eq!(p.block.leading, Leading::Exact(pt(12)));
}

#[test]
fn word_is_given_a_box_in_the_middle_of_its_line_as_tall_as_it_stands_above_the_text_s_descent() {
    use ed_api::inline::Piece;
    // Word stands a box on the baseline under the text's descent; one the editor centres hangs lower.
    for (kind, lower) in [("signature", true), ("text", false)] {
        let mut world = World::new(sheet(260, 1000));
        world.write(&["Sign here: "]);
        world.caret(0, 11);
        let length = |points: i32| int(i64::from(pt(points).0));
        let args = Args::new().with("id", word("s")).with("name", word("Sign")).with("type", word(kind));
        world.run(field::INSERT_FIELD, &args.with("width", length(80)).with("height", length(40)));
        world.settle();
        let projected = world.registry.prose_on_pages(world.doc(), &world.pages);
        let Piece::Text(p) = &projected.body[0] else { panic!("expected paragraph") };
        let object = p.text.iter().find_map(|s| s.look.object.as_ref()).unwrap();
        assert_eq!(object.middle, lower, "{kind}");
        assert_eq!(object.height < pt(40), lower, "{kind} {object:?}");
        assert!(object.height > pt(30), "{kind} {object:?}");
    }
}

#[test]
fn word_is_given_the_height_of_larger_uniform_runs_on_a_short_ending() {
    use ed_api::inline::{Leading, Piece};
    for (scale, expected) in [(1300, Leading::Exact(Au(pt(15).0 * 13 / 10))), (1600, Leading::Exact(pt(24)))]
    {
        let mut world = World::new(sheet(260, 1000));
        world.write(&[LATIN]);
        world.run(paragraph::SET_LINE_HEIGHT, &Args::new().with("of-size", int(scale)));
        world.pick(0, 0, LATIN.len());
        world.run(marks::SET_SIZE, &Args::new().with("value", int(i64::from(pt(15).0))));
        world.settle();
        let projected = world.registry.prose_on_pages(world.doc(), &world.pages);
        let Piece::Text(p) = &projected.body[0] else { panic!("expected paragraph") };
        assert_eq!(p.block.leading, expected);
    }
}

#[test]
fn word_does_not_attach_an_opening_picture_to_a_table() {
    use ed_api::inline::Piece;
    let mut world = World::new(sheet(260, 20 + 8 * 16));
    world.write(&["a", "b", "c", "d", "e", "f", "g", "h", ""]);
    world.picture(8, 0, 20, 12);
    world.table(8, 1, 2);
    world.settle();
    let projected = world.registry.prose_on_pages(world.doc(), &world.pages);
    let Piece::Text(p) = &projected.body[8] else { panic!("expected picture") };
    assert!(matches!(projected.body[9], Piece::Grid(_)));
    assert!(!p.block.rules.keep.with_next);
}

#[test]
fn moving_objects_to_the_caret_preserves_their_properties() {
    let mut world = World::new(sheet(400, 2000));
    world.write(&["abcd", "نص"]);
    world.picture(0, 1, 50, 40);
    let image = || Args::new().with("index", int(0));
    world.run(image::SET_IMAGE_ALT, &image().with("value", word("Logo")));
    world.caret(0, 5);
    let moving = image().with("at-caret", AttrValue::Bool(true));
    world.run(image::SET_IMAGE_PLACE, &moving.with("x", int(120)).with("y", int(640)));
    assert_eq!(world.texts(), ["abcd\u{fffc}", "نص"]);
    let pictures = world.registry.ask(&Name::new(image::IMAGES), world.doc(), &Args::new()).unwrap();
    assert_eq!(pictures[0].said.str("alt"), Ok("Logo"));
    assert_eq!(pictures[0].said.get("floats"), Some(&AttrValue::Bool(true)));
    world.field(1, 1, "sig", "توقيع", "signature");
    world.caret(0, 2);
    world.run(
        field::SET_FIELD,
        &Args::new()
            .with("id", word("sig"))
            .with("at-caret", AttrValue::Bool(true))
            .with("x", AttrValue::Null)
            .with("y", AttrValue::Null),
    );
    assert_eq!(world.texts(), ["ab\u{fffc}cd\u{fffc}", "نص"]);
    let fields = world.registry.ask(&Name::new(field::FIELDS), world.doc(), &Args::new()).unwrap();
    assert_eq!(fields.len(), 1);
    assert_eq!(fields[0].said.str("id"), Ok("sig"));
    assert_eq!(fields[0].said.str("name"), Ok("توقيع"));
}

#[test]
fn a_short_answer_in_another_script_keeps_the_field_and_neighbouring_lines_still() {
    let mut world = World::new(sheet(480, 2000));
    world.write(&["قبل", "تاريخ الإصدار: ______", "بعد"]);
    world.field(1, 15, "answer", "نص", "text");
    world.run(
        field::SET_FIELD,
        &Args::new().with("id", word("answer")).with("party", word("p")).with("width", int(12000)),
    );
    let measure = |world: &mut World| {
        let pages = world.settle();
        let rect = boxes(&paint(&pages[0]))[0].1;
        let lines: Vec<_> = pieces(&pages[0], &world.pages.geometry())
            .iter()
            .map(|piece| (piece.y, piece.text.para.rows[0].baseline))
            .collect();
        (rect, lines)
    };
    let initial = measure(&mut world);
    for value in ["H", "Hello", "السلام", "2026", "عقد 42", ""] {
        world.fill("answer", value);
        assert_eq!(measure(&mut world), initial, "{value}");
    }
}

#[test]
fn parallel_passages_are_not_editable_as_table_cells() {
    let mut world = World::new(sheet(480, 800));
    world.write(&["البند الأول", "Annual rent"]);
    world.run("split-languages", &Args::new().with("languages", word("ar en")));
    world.caret(0, 1);
    let before = world.doc().state_hash();
    let cells = world.registry.ask(&Name::new(table::CELLS), world.doc(), &Args::new()).unwrap();
    assert_eq!(cells.len(), 4);
    assert!(cells.iter().all(|c| c.said.get("parallel") == Some(&AttrValue::Bool(true))));
    for command in [table::DELETE_TABLE, table::PICK_TABLE, "pick-row", "pick-column"] {
        assert_eq!(world.try_run(command, &Args::new()), Ok(Ran::NotApplicable), "{command}");
    }
    assert_eq!(world.doc().state_hash(), before);
    world.type_text("X");
    assert!(world.texts()[0].contains('X'));
}
