//! The document read as prose: what plugins say so that a file of text — a Word file — can be written
//! from it, and the walk that gathers it.

use std::collections::BTreeMap;
use std::sync::Arc;

use ed_base::Au;
use ed_inline::{
    Base, BlockStyle, Change, End, Grid, Listed, Note, NoteMark, Passage, Piece, Prose, Stretch, TextStyle,
};
use ed_layout::{Geometry, Labels, Model};
use ed_model::{Body, Document, KindId, Node};

use crate::Registry;

/// Says what table a node is: handed the node, the room it has across, and what answers with the
/// prose inside a cell that has so much room. Which side the table starts at is not its to say.
pub type GridFn =
    dyn Fn(&Node, Au, &mut dyn FnMut(&Arc<Node>, Au) -> Vec<Piece>) -> Option<Grid> + Send + Sync;

/// Says what stretches of a document's text a plugin wants a colour laid behind, on everyone's pages:
/// each from one place to another, in a colour. No part of the document.
pub type OverFn = dyn Fn(&Document) -> Vec<Laid> + Send + Sync;

/// Says which of the children of one node are items of a list, and how each counts: handed the
/// shown children in order, as a labeller is, it answers with one for each or none.
pub type ListsFn = dyn Fn(&[Arc<Node>]) -> Vec<Option<ed_inline::Listed>> + Send + Sync;

/// Says what is picked between two blocks of text where that is not everything from the one to the
/// other in reading order: handed the blocks the two ends of what is picked stand in, the first in
/// reading order first, it answers with what is picked instead, or nothing.
pub type PicksFn = dyn Fn(&Document, ed_model::NodeId, ed_model::NodeId) -> Option<Picked> + Send + Sync;

/// What is picked where a plugin says: the blocks of text picked whole, in reading order, and the
/// nodes whose boxes show it on the pages — the cells of a table from one corner to another.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Picked {
    pub texts: Vec<ed_model::NodeId>,
    pub boxes: Vec<ed_model::NodeId>,
}

/// Says what a fold leaves out: handed the document and the name one user's view folds something
/// by — a clause's — it answers with what stays shown of it and what does not, or with nothing
/// where it knows no such thing. Asked again after every change, so that a fold follows what
/// comes into it and what goes.
pub type FoldsFn = dyn Fn(&Document, &str) -> Option<Fold> + Send + Sync;

/// What a fold is in the document as it stands: the blocks that stay shown, set fainter in the
/// view that folded it — a clause's title —, and the blocks that view leaves off its pages.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Fold {
    pub shown: Vec<ed_model::NodeId>,
    pub left_out: Vec<ed_model::NodeId>,
}

/// A question the registry answers itself, from what the plugins call titles: an outline of the
/// document — every title that has words, in reading order, with its `level` counted from one, its
/// `text`, and its `number` where it has one. Each record is about the title's start, so whoever
/// lays the document out adds the page it stands on and where.
pub const TITLES: &str = "titles";

/// A stretch of text a plugin wants a colour laid behind; `struck` draws a line through it too, as
/// through text that would be taken out. A stretch that starts where it ends is a mark at a place.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Laid {
    pub from: ed_model::Anchor,
    pub to: ed_model::Anchor,
    pub color: ed_display::Color,
    pub struck: bool,
}

/// Says what notes are written about stretches of a document's text: each from one place to another,
/// who wrote it, and its words.
pub type NotesFn =
    dyn Fn(&Document) -> Vec<(ed_model::Anchor, ed_model::Anchor, Arc<str>, Arc<str>)> + Send + Sync;

/// Says whether a node is a title, and of what level counted from one.
pub type TitleFn = dyn Fn(&Node) -> Option<u8> + Send + Sync;
/// What a block is, written out for a clipboard.
pub type CarriesFn = dyn Fn(&Node) -> Option<String> + Send + Sync;

/// Says where a stretch of text with these properties leads, if it leads somewhere.
pub type LinkFn = dyn Fn(&ed_model::Props) -> Option<Arc<str>> + Send + Sync;

/// Says where a section's pages show their numbers, in what words and digits: handed the document,
/// the block the section starts at (none for the document's own) and its sheet.
pub(crate) type NumbersFn =
    dyn Fn(&Document, Option<ed_model::NodeId>, &Geometry) -> Option<ed_inline::SectionNumbers> + Send + Sync;

/// Says what stands at the head and the foot of every page of a document on a sheet.
pub type EndsFn = dyn Fn(&Document, &Geometry) -> Vec<Ended> + Send + Sync;

/// Something that stands at one end of every page.
#[derive(Clone, Debug)]
pub struct Ended {
    /// At the head; otherwise at the foot.
    pub head: bool,
    /// How far from the sheet's edge.
    pub edge: Au,
    /// Not on the first page.
    pub skip_first: bool,
    /// The pages it stands on.
    pub pages: EndPages,
    /// The block the section it is of starts at; `None` for the document's own (ADR 0077).
    pub section: Option<ed_model::NodeId>,
    pub what: Stands,
}

/// The pages something at an end of pages stands on.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EndPages {
    Every,
    /// A section's first page only, in place of what stands on the others.
    First,
    /// Even pages only, where they have ends of their own.
    Even,
}

/// Says whether even pages have ends of their own.
pub(crate) type EvenFn = dyn Fn(&Document) -> bool + Send + Sync;

#[derive(Clone, Debug)]
pub enum Stands {
    /// The blocks inside a node of the document.
    Blocks(Arc<Node>),
    /// One block of text that is no node.
    Line(Box<Passage>),
}

/// What the plugins said about prose.
#[derive(Clone, Default)]
pub(crate) struct Said {
    /// The kinds laid out in lines of text, and the look each starts from.
    pub(crate) texts: BTreeMap<KindId, (TextStyle, BlockStyle)>,
    pub(crate) grids: BTreeMap<KindId, Arc<GridFn>>,
    pub(crate) titles: Vec<Arc<TitleFn>>,
    pub(crate) carries: Vec<Arc<CarriesFn>>,
    pub(crate) sets: Vec<Arc<CarriesFn>>,
    pub(crate) overs: Vec<Arc<OverFn>>,
    pub(crate) notes: Vec<Arc<NotesFn>>,
    pub(crate) links: Vec<Arc<LinkFn>>,
    pub(crate) ends: Vec<Arc<EndsFn>>,
    pub(crate) evens: Vec<Arc<EvenFn>>,
    pub(crate) numbers: Vec<Arc<NumbersFn>>,
    pub(crate) picks: Vec<Arc<PicksFn>>,
    pub(crate) folds: Vec<Arc<FoldsFn>>,
    pub(crate) lists: Vec<Arc<ListsFn>>,
}

/// Whether text starts at the right, read from its first character that has a direction.
pub fn starts_at_right(text: &str) -> bool {
    text.chars().find_map(ed_inline::strong).unwrap_or(false)
}

/// Where one block's text is cut besides where its look changes.
#[derive(Default)]
struct Cuts {
    /// What open suggestions did: from an offset to another, what, and who suggested it.
    changes: Vec<(u64, u64, Change, Arc<str>)>,
    /// Where notes' stretches start and end: the offset, whether it is an end, which note.
    marks: Vec<(u64, bool, usize)>,
}

struct Walk<'a> {
    pages: Option<&'a ed_layout::Paginator>,
    /// The lines of each block of text as they were set on the pages, for those in cells and at the ends of pages.
    cells: BTreeMap<ed_model::NodeId, Arc<ed_inline::Para>>,
    registry: &'a Registry,
    labels: Labels,
    rtl: bool,
    cuts: BTreeMap<ed_model::NodeId, Cuts>,
    /// Where only part of the document is read: the blocks of text read, each from where to where.
    only: Option<BTreeMap<ed_model::NodeId, (u64, u64)>>,
    /// Of the blocks read so, how many stand under each node above them: a node with fewer under
    /// it than there are is read together with something outside it.
    under: BTreeMap<ed_model::NodeId, usize>,
    /// The blocks sections start at, and where in what is read each was met.
    starts: std::collections::BTreeSet<ed_model::NodeId>,
    met: std::cell::RefCell<Vec<(ed_model::NodeId, usize)>>,
    /// What is set at the foot of pages: each sign's place, and the blocks of its words, by number.
    signs: BTreeMap<(ed_model::NodeId, u64), usize>,
    feet: BTreeMap<ed_model::NodeId, usize>,
    /// Where in what is read each of those blocks was met.
    footed: std::cell::RefCell<Vec<(usize, usize)>>,
}

/// A passage cut to the text from one place to another, counted in UTF-16 units: its label goes
/// unless it is read from its start, and its notes go.
fn cut(mut passage: Passage, from: u64, to: u64) -> Passage {
    let mut at = 0_u64;
    let mut kept = Vec::new();
    for stretch in passage.text {
        let mut text = String::new();
        for c in stretch.text.chars() {
            if at >= from && at < to {
                text.push(c);
            }
            at = at.saturating_add(u64::try_from(c.len_utf16()).unwrap_or(1));
        }
        if !text.is_empty() {
            kept.push(Stretch { text: Arc::from(text), ..stretch });
        }
    }
    passage.text = kept;
    passage.marks = Vec::new();
    if from > 0 {
        passage.label = None;
        passage.list = None;
    }
    passage
}

/// Of a grid read in part, what is read: nothing where no cell holds anything, what the cell holds
/// where only one does, and otherwise the grid's rows and columns from the first cell that holds
/// something to the last. A grid that has one cell and no more, read `with` something outside it,
/// is itself among what is read — not a part of a table but a whole one — and stays a grid.
fn part(mut grid: Grid, with: bool) -> Vec<Piece> {
    // The rows and columns the cells that hold something lie over.
    let mut edges: Option<(usize, usize, usize, usize)> = None;
    let mut holding = 0_usize;
    for (row, line) in grid.rows.iter().enumerate() {
        for cell in line.cells.iter().filter(|cell| !cell.pieces.is_empty()) {
            holding = holding.saturating_add(1);
            let last_row = row.saturating_add(cell.rows.saturating_sub(1));
            let last_col = cell.col.saturating_add(cell.cols.saturating_sub(1));
            edges = Some(match edges {
                None => (row, last_row, cell.col, last_col),
                Some((top, bottom, first, last)) => {
                    (top.min(row), bottom.max(last_row), first.min(cell.col), last.max(last_col))
                }
            });
        }
    }
    let Some((top, bottom, first, last)) = edges else {
        return Vec::new();
    };
    let whole = with && grid.rows.iter().map(|line| line.cells.len()).sum::<usize>() == 1;
    if holding == 1 && !whole {
        let cells = grid.rows.into_iter().flat_map(|line| line.cells);
        return cells.flat_map(|cell| cell.pieces).collect();
    }
    let (tall, wide) =
        (bottom.saturating_sub(top).saturating_add(1), last.saturating_sub(first).saturating_add(1));
    grid.rows = grid.rows.into_iter().skip(top).take(tall).collect();
    for (row, line) in grid.rows.iter_mut().enumerate() {
        line.cells.retain(|cell| (first..=last).contains(&cell.col));
        for cell in &mut line.cells {
            cell.col = cell.col.saturating_sub(first);
            cell.cols = cell.cols.min(wide.saturating_sub(cell.col));
            cell.rows = cell.rows.min(tall.saturating_sub(row));
        }
    }
    grid.columns = grid.columns.into_iter().skip(first).take(wide).collect();
    grid.asked = grid.asked.into_iter().skip(first).take(wide).collect();
    grid.header = grid.header.saturating_sub(top).min(tall);
    vec![Piece::Grid(grid)]
}

/// What the open suggestions and the notes of a document do to its blocks of text, and the notes.
fn review(registry: &Registry, doc: &Document) -> (BTreeMap<ed_model::NodeId, Cuts>, Vec<Note>) {
    use ed_model::{Anchor, Proposed, Side, Status};
    let mut cuts: BTreeMap<ed_model::NodeId, Cuts> = BTreeMap::new();
    for (_, suggestion) in doc.suggestions().filter(|(_, found)| found.status == Status::Open) {
        let who: Arc<str> = match &suggestion.data {
            Some(ed_model::AttrValue::Str(who)) => Arc::clone(who),
            _ => Arc::from(""),
        };
        let mut cover = |elems: &ed_base::IdRangeSet, change: Change| {
            for range in elems.iter() {
                for (piece, _) in doc.char_props(range) {
                    let first = ed_base::ElemId::new(piece.actor, piece.start).ok();
                    let at = first.and_then(|first| doc.anchor_offset(&Anchor::Elem(first, Side::Before)));
                    if let Some(at) = at.filter(|at| at.on_live_text) {
                        let to = at.offset.saturating_add(piece.len());
                        let block = cuts.entry(at.container).or_default();
                        block.changes.push((at.offset, to, change, Arc::clone(&who)));
                    }
                }
            }
        };
        cover(&suggestion.inserted(), Change::Written);
        for proposed in &suggestion.proposed {
            if let Proposed::Delete(elems) = proposed {
                cover(elems, Change::TakenOut);
            }
        }
    }
    let mut notes = Vec::new();
    for (start, end, who, text) in registry.said().notes.iter().flat_map(|notes| notes(doc)) {
        let (Some(from), Some(to)) = (doc.anchor_offset(&start), doc.anchor_offset(&end)) else { continue };
        cuts.entry(from.container).or_default().marks.push((from.offset, false, notes.len()));
        cuts.entry(to.container).or_default().marks.push((to.offset, true, notes.len()));
        notes.push(Note { who, text });
    }
    (cuts, notes)
}

/// A page anchor in an editable file needs a body paragraph on that page.
/// Prefer a paragraph near the middle of the body. On sheets without one,
/// the Word writer can lift a drawing from the first cell to a table's host.
#[derive(Default)]
struct Hosts(BTreeMap<usize, SheetHosts>);

struct SheetHosts {
    top: Au,
    height: Au,
    table: Option<usize>,
    paragraphs: Vec<(Au, usize)>,
}

impl SheetHosts {
    fn nearest(&self, y: Au) -> Option<usize> {
        // Bias the host toward the artwork without following it all the
        // way into a margin where small reflows can move it to another page.
        let third = self.height.0.max(0).div_euclid(3);
        let target = self.top.plus(Au(y.minus(self.top).0.clamp(third, third.saturating_mul(2)))).0;
        // A paragraph beyond a large table can be close to the target
        // but too near the page edge to survive reflow.
        let middle = self.top.plus(Au(self.height.0.div_euclid(2)));
        let radius = self.height.0.max(0).div_euclid(4).cast_unsigned();
        self.paragraphs
            .iter()
            .min_by_key(|(at, _)| (at.0.abs_diff(middle.0) > radius, at.0.abs_diff(target)))
            .map(|(_, i)| *i)
            .or(self.table)
    }
}

fn table_host(grid: &mut Grid) -> Option<&mut Passage> {
    if grid.columns.is_empty() {
        return None;
    }
    let first = grid.rows.first_mut()?.cells.first_mut()?.pieces.first_mut()?;
    let Piece::Text(p) = first else { return None };
    p.marks.is_empty().then_some(p)
}

fn can_host(p: &Passage) -> bool {
    p.text.iter().any(|s| s.look.object.is_none() && s.change.is_none())
}

fn illustration(p: &Passage) -> bool {
    p.text.iter().all(|s| s.change.is_none())
        && (p.block.ruled.is_some()
            || p.text.iter().any(|s| {
                s.look
                    .object
                    .as_ref()
                    .is_some_and(|o| o.float.is_none() && matches!(o.shown, ed_inline::Shown::Picture(_)))
            }))
}

/// Native page breaks are soft. A Word reader can reclaim enough room
/// for a short paragraph to creep back across the break. Link nearby
/// paragraphs only where there is space to absorb reflow before the
/// next explicit break, without introducing any additional hard breaks.
struct Placement<'a> {
    para: Option<&'a ed_inline::Para>,
    illustration: bool,
    index: usize,
    start: usize,
    end: usize,
    top: Au,
    bottom: Au,
}

fn project_paragraph(
    here: &Placement<'_>,
    p: &mut Passage,
    used: Au,
    available: Au,
    last: usize,
    single_column: bool,
) {
    let tight = single_column && available.minus(used).times(10) <= available;
    let Some(para) = here.para else { return };
    let short = single_column
        && here.end.saturating_add(1) >= last
        && para.rows.first().is_some_and(|line| {
            used <= line.height.times(2) || here.end == last && used.times(3) <= available
        });
    if !here.illustration {
        project_spacing(p, para);
        if here.start == here.end && (tight || short) {
            project_lines(p, para, tight);
        }
    } else if tight
        && p.block.ruled.is_some()
        && p.text.is_empty()
        && let Some(row) = para.rows.first()
        && matches!(p.block.leading, ed_inline::Leading::OfSize(_))
    {
        // Word adds a 3/4 pt border and 1 pt clearance above the empty line.
        p.block.leading = ed_inline::Leading::Exact(row.height.minus(Au(112)).max(Au::points(1)));
    }
}

fn project_pages(
    pages: &[ed_layout::Page],
    body: &mut [Piece],
    placements: &BTreeMap<usize, Placement<'_>>,
    single_column: bool,
) {
    let Some(mut last) = pages.len().checked_sub(1) else { return };
    let mut next: Option<&Placement> = None;
    for here in placements.values().rev() {
        let following = next.replace(here);
        let Some(piece) = body.get_mut(here.index) else { continue };
        let Some(final_page) = pages.get(last) else { continue };
        let used = final_page.body.size.block;
        let available = final_page.sheet.body().block;
        let spare = available.minus(used);
        let Piece::Text(p) = piece else {
            if let Piece::Grid(grid) = piece
                && single_column
                && here.start == last
            {
                project_minimums(grid, spare);
            }
            continue;
        };
        project_paragraph(here, p, used, available, last, single_column);
        if !single_column {
            continue;
        }
        if p.block.rules.keep.break_before {
            last = here.start.saturating_sub(1);
            next = None;
            continue;
        }
        let Some(after) = following else { continue };
        // Only prose can follow a standalone picture or rule. Carrying
        // a whole table forward with it can displace the end of a page.
        if here.end == 0
            || after.illustration
            || (here.illustration && after.para.is_none())
            || here.index.checked_add(1) != Some(after.index)
            || here.end != after.start
            || after.start != after.end
        {
            continue;
        }
        let Some(page) = pages.get(here.end) else { continue };
        let height = page.sheet.body().block;
        let top = page.sheet.top;
        if after.bottom > top.plus(Au(height.0.div_euclid(2))) {
            continue;
        }
        if here.start == here.end && here.top == top {
            p.block.rules.keep.with_next = true;
            continue;
        }
        if here.illustration || here.end >= last || here.bottom > top.plus(Au(height.0.div_euclid(3))) {
            continue;
        }
        let fits = if here.start == here.end {
            // On a full page the following paragraph can still split.
            // Only the first block and its trailing gap have to move.
            let pair = after.bottom.minus(here.top);
            pair <= spare
                || (height.minus(page.body.size.block) <= pair && after.top.minus(here.top) <= spare)
        } else {
            // Losing a continuation line can suppress the following gap
            // and pull a short final page back onto the preceding one.
            here.end.checked_add(1) == Some(last) && used.times(3) <= available
        };
        p.block.rules.keep.with_next |= fits;
    }
}

// A reader includes the text descender under an inline drawing. Native
// layout shares that extra height above and below its baseline. Account
// for the first half in the available gap, leaving the drawing free to grow.
/// The lines of each block of text on the pages, from the first page it is on.
fn cell_paras(pages: &ed_layout::Paginator) -> BTreeMap<ed_model::NodeId, Arc<ed_inline::Para>> {
    let mut found = BTreeMap::new();
    for page in pages.pages() {
        for (fragment, _) in ed_layout::boxes_of_page(page) {
            let piece =
                fragment.payload.as_ref().and_then(|v| v.as_any().downcast_ref::<ed_inline::TextPiece>());
            if let Some(piece) = piece {
                found.entry(fragment.node).or_insert_with(|| Arc::clone(&piece.para));
            }
        }
    }
    found
}

fn project_spacing(p: &mut Passage, para: &ed_inline::Para) {
    // Word stands an object on the baseline over the text's descent; one centred in its line hangs lower.
    for stretch in &mut p.text {
        if let Some(o) = &mut stretch.look.object
            && o.float.is_none()
            && o.middle
        {
            let under = Au(o.height.0.div_euclid(2).saturating_sub(stretch.look.size.0.div_euclid(4)).max(0));
            o.height = o.height.minus(under.min(para.shaped.strut.1));
        }
    }
    if !matches!(p.block.leading, ed_inline::Leading::OfSize(_)) {
        return;
    }
    let Some(row) = para.rows.first() else { return };
    let lead = row.height;
    let size = row.line.size;
    if row.line.tall == lead
        && para.rows.len() == 1
        && lead >= size.times(2)
        && p.text.iter().any(|s| {
            s.look
                .object
                .as_ref()
                .is_some_and(|o| o.float.is_none() && matches!(o.shown, ed_inline::Shown::Picture(_)))
        })
    {
        let below = para.shaped.strut.1;
        p.block.rules.space_before = p.block.rules.space_before.minus(Au(below.0.div_euclid(2)));
    }
    // Lines all as tall are written so, exactly: Word would make them as tall as its font's own metrics ask.
    if para.rows.iter().all(|r| r.height == lead && r.line.tall == Au::ZERO)
        && p.text.iter().all(|s| match &s.look.object {
            Some(o) => o.float.is_some() || matches!(o.shown, ed_inline::Shown::Boxed { .. }),
            None => s.look.rise == Au::ZERO,
        })
    {
        p.block.leading = ed_inline::Leading::Exact(lead);
    }
}

// A merged cell spanning both axes retains its native cell margins.
// Readers can add both margins outside the minimum height of its row.
// Account for them once if they would displace the end of the section.
fn project_minimums(grid: &mut Grid, spare: Au) {
    let margins = grid.pad_down.minus(grid.rule_inset).times(2);
    if margins <= spare || margins <= Au::ZERO {
        return;
    }
    for row in &mut grid.rows {
        if let Some(height) = row.height
            && height > margins
            && row.cells.iter().any(|c| c.rows > 1 && c.cols > 1)
        {
            row.height = Some(height.minus(margins));
        }
    }
}

// A reader sets one line height for the entire paragraph. Preserve the
// measured total on crowded sheets with an oversized lead-in. At a short
// ending, preserve the measured line minimum even if the paragraph's
// default font is smaller than the text in it.
fn project_lines(p: &mut Passage, para: &ed_inline::Para, tight: bool) {
    use ed_inline::Leading;
    let Leading::OfSize(scale) = p.block.leading else { return };
    let Some(first) = para.rows.first() else { return };
    if para.rows.len() < 2
        || p.look.size <= Au::ZERO
        || p.text.iter().any(|s| {
            s.change.is_some()
                || s.look.rise != Au::ZERO
                || s.look.object.as_ref().is_some_and(|o| o.float.is_none())
        })
    {
        return;
    }
    let Some(size) = para.rows.iter().map(|row| row.line.size).max() else { return };
    let count = i32::try_from(para.rows.len()).unwrap_or(i32::MAX);
    let mean = Au(para.height.0.div_euclid(count));
    if tight {
        if mean.times(3) >= size.times(4)
            && first.height > mean
            && para.rows.iter().any(|row| row.line.ascent.plus(row.line.descent) > row.height)
        {
            p.block.leading = Leading::Exact(mean);
        }
    } else if para.rows.iter().all(|row| row.height == mean)
        && p.text.iter().all(|s| s.look.object.is_some() || s.look.size == size)
    {
        // The writer already emits exact spacing when the paragraph
        // default accommodates every run at one and a half em.
        let nominal = i64::from(p.look.size.0).saturating_mul(i64::from(scale)).div_euclid(1000);
        if scale >= 1500 && nominal.saturating_mul(2) >= i64::from(size.0).saturating_mul(3) {
            return;
        }
        let measured = i64::from(mean.0).saturating_mul(1000).div_euclid(i64::from(p.look.size.0));
        if measured > i64::from(scale) {
            p.block.leading = if mean.times(2) >= size.times(3) {
                Leading::Exact(mean)
            } else {
                Leading::OfSize(u32::try_from(measured).unwrap_or(scale))
            };
        }
    }
}

impl Hosts {
    fn collect(
        pages: &ed_layout::Paginator,
        candidates: Vec<(ed_model::NodeId, usize)>,
        body: &mut [Piece],
        single_column: bool,
    ) -> Self {
        let by_node: BTreeMap<_, _> = candidates.into_iter().collect();
        let mut hosts = Self::default();
        let mut placements = BTreeMap::<usize, Placement>::new();
        // Visit each page once. Only top-level passages and tables from
        // the prose walk can host artwork or contribute a page hint.
        for (number, page) in pages.pages().iter().enumerate() {
            for (fragment, rect) in ed_layout::boxes_of_page(page) {
                let Some(&index) = by_node.get(&fragment.node) else { continue };
                let bottom = rect.y.plus(rect.height);
                if let Some(previous) = placements.get_mut(&index) {
                    if previous.end != number {
                        previous.end = number;
                        previous.top = rect.y;
                        previous.bottom = bottom;
                    }
                    continue;
                }
                let para = fragment
                    .payload
                    .as_ref()
                    .and_then(|v| v.as_any().downcast_ref::<ed_inline::TextPiece>())
                    .map(|piece| piece.para.as_ref());
                let illustration = matches!(body.get(index), Some(Piece::Text(p)) if !can_host(p));
                placements.insert(
                    index,
                    Placement { index, start: number, end: number, top: rect.y, bottom, para, illustration },
                );
                if illustration {
                    continue;
                }
                let sheet = hosts.0.entry(number).or_insert_with(|| SheetHosts {
                    top: page.sheet.top,
                    height: page.sheet.body().block,
                    paragraphs: Vec::new(),
                    table: None,
                });
                match body.get_mut(index) {
                    Some(Piece::Text(_)) => {
                        sheet.paragraphs.push((rect.y.plus(Au(rect.height.0.div_euclid(2))), index));
                    }
                    Some(Piece::Grid(grid)) if sheet.table.is_none() => {
                        if table_host(grid).is_some() {
                            sheet.table = Some(index);
                        }
                    }
                    _ => {}
                }
            }
        }
        project_pages(pages.pages(), body, &placements, single_column);
        hosts
    }

    fn gather(&self, pieces: &mut [Piece], moved: &mut BTreeMap<usize, Vec<Stretch>>) {
        for piece in pieces {
            match piece {
                Piece::Grid(grid) => {
                    for cell in grid.rows.iter_mut().flat_map(|row| &mut row.cells) {
                        self.gather(&mut cell.pieces, moved);
                    }
                }
                // A comment's endpoints count stretches. Leave annotated
                // passages and open changes in their original order.
                Piece::Text(p) if p.marks.is_empty() => p.text.retain(|run| {
                    if run.change.is_none()
                        && let Some(object) = &run.look.object
                        && object.page_relative
                        && let Some((_, y)) = object.float
                        && !object.wrap
                        && let Some(sheet) = object.sheet_index.and_then(|i| self.0.get(&i))
                        && let Some(host) = sheet.nearest(y)
                    {
                        moved.entry(host).or_default().push(run.clone());
                        return false;
                    }
                    true
                }),
                Piece::Text(_) => {}
            }
        }
    }

    fn attach(&self, body: &mut [Piece]) {
        if self.0.is_empty() {
            return;
        }
        let mut moved = BTreeMap::new();
        self.gather(body, &mut moved);
        for (index, runs) in moved {
            let host = match body.get_mut(index) {
                Some(Piece::Text(p)) => Some(p.as_mut()),
                Some(Piece::Grid(grid)) => table_host(grid),
                None => None,
            };
            if let Some(p) = host {
                p.text.extend(runs);
            }
        }
    }
}

impl Walk<'_> {
    fn passage(&self, node: &Node, text: &TextStyle, block: &BlockStyle, room: Au) -> Passage {
        let styles = self.registry.styles();
        let block = styles.block(node, *block);
        let start = styles.node_text(node, text);
        let mut found: Vec<Stretch> = Vec::new();
        let mut marks: Vec<NoteMark> = Vec::new();
        let mut whole = String::new();
        let uncut = Cuts::default();
        let cuts = self.cuts.get(&node.id()).unwrap_or(&uncut);
        // Where the text is cut whatever its look: where a suggestion's stretch or a note's starts or
        // ends. Counted in UTF-16 units from the block's start.
        let mut edges: Vec<u64> = cuts.changes.iter().flat_map(|(from, to, ..)| [*from, *to]).collect();
        edges.extend(cuts.marks.iter().map(|(at, ..)| *at));
        let signs = self.signs.range((node.id(), 0)..=(node.id(), u64::MAX));
        edges.extend(signs.flat_map(|((_, at), _)| [*at, at.saturating_add(1)]));
        edges.sort_unstable();
        edges.dedup();
        let marks_at = |at: u64, before: usize, marks: &mut Vec<NoteMark>| {
            // Ends before starts: a note that ends where another starts does not lie over it.
            for wanted in [true, false] {
                let here = cuts.marks.iter().filter(|(place, end, _)| *place == at && *end == wanted);
                marks.extend(here.map(|(_, end, note)| NoteMark { before, note: *note, end: *end }));
            }
        };
        let mut at = 0_u64;
        if let Body::Inline(runs) = node.body() {
            for run in runs.iter().filter(|run| run.is_live() && !run.text().is_empty()) {
                let mut look = styles.text(run.props(), &start);
                if let Some(pages) = self.pages
                    && let Some(object) = &mut look.object
                    && !object.page_relative
                    && !object.wrap
                    && let Some((x, _)) = object.float
                    && (x < Au::ZERO || x.plus(object.width) > room)
                    && let Some((page, rect)) = pages.object(node.id(), at)
                {
                    object.float = Some((rect.x, rect.y));
                    object.page_relative = true;
                    object.sheet_index = Some(page);
                }
                let link = self.registry.said().links.iter().find_map(|link| link(run.props()));
                whole.push_str(run.text());
                // The run in pieces, cut at every edge that falls inside it.
                let mut piece = String::new();
                let mut from = at;
                let flush = |piece: &mut String, from: u64, found: &mut Vec<Stretch>| {
                    if piece.is_empty() {
                        return;
                    }
                    let change = cuts.changes.iter().find(|(start, end, ..)| *start <= from && from < *end);
                    let change = change.map(|(_, _, change, who)| (*change, Arc::clone(who)));
                    let foot = self.signs.get(&(node.id(), from)).copied();
                    // Where a suggestion's stretch starts or ends is an edge: text is cut there.
                    let joins = |last: &Stretch| {
                        last.look == look
                            && last.link == link
                            && !edges.contains(&from)
                            && last.foot.is_none()
                    };
                    match found.last_mut() {
                        Some(last) if joins(last) => last.text = Arc::from(format!("{}{piece}", last.text)),
                        _ => found.push(Stretch {
                            text: Arc::from(piece.as_str()),
                            look: look.clone(),
                            link: link.clone(),
                            change,
                            foot,
                        }),
                    }
                    piece.clear();
                };
                for c in run.text().chars() {
                    if edges.contains(&at) && at != from {
                        flush(&mut piece, from, &mut found);
                        from = at;
                    }
                    if piece.is_empty() {
                        marks_at(at, found.len(), &mut marks);
                    }
                    piece.push(c);
                    at = at.saturating_add(u64::try_from(c.len_utf16()).unwrap_or(1));
                }
                flush(&mut piece, from, &mut found);
            }
        }
        // What starts or ends after the last character.
        marks_at(at, found.len(), &mut marks);
        let rtl = match block.base {
            Base::Rtl => true,
            Base::Ltr => false,
            Base::Auto => starts_at_right(&whole),
        };
        let label = self.labels.get(&node.id()).cloned();
        let title = self.registry.said().titles.iter().find_map(|title| title(node));
        let carried = self.registry.said().carries.iter().find_map(|carries| carries(node)).map(Arc::new);
        // Every plugin's say, one after another.
        let said: Vec<String> = self.registry.said().sets.iter().filter_map(|sets| sets(node)).collect();
        let set = (!said.is_empty()).then(|| Arc::from(said.join(";")));
        Passage { block, rtl, room, look: start, label, list: None, title, carried, set, marks, text: found }
    }

    fn children(&self, node: &Node, room: Au) -> Vec<Piece> {
        let mut found = Vec::new();
        self.append_children(node, room, &mut found, None);
        found
    }

    fn append_children(
        &self,
        node: &Node,
        room: Au,
        found: &mut Vec<Piece>,
        mut hosts: Option<&mut Vec<(ed_model::NodeId, usize)>>,
    ) {
        if let Body::Blocks(children) = node.body() {
            let layouts = self.registry.layouts();
            let shown: Vec<Arc<Node>> = children
                .iter()
                .map(ed_model::Child::node)
                .filter(|child| child.is_live() && !layouts.hides(child))
                .cloned()
                .collect();
            // Which of them are items of a list: where two plugins say, the first one's word stands.
            let mut listed: Vec<Option<Listed>> = vec![None; shown.len()];
            for lists in &self.registry.said().lists {
                for (slot, said) in listed.iter_mut().zip(lists(&shown)) {
                    *slot = slot.or(said);
                }
            }
            for (child, listed) in shown.iter().zip(listed) {
                self.node(child, room, listed, found, hosts.as_deref_mut());
            }
        }
    }

    fn node(
        &self,
        node: &Arc<Node>,
        room: Au,
        listed: Option<Listed>,
        found: &mut Vec<Piece>,
        hosts: Option<&mut Vec<(ed_model::NodeId, usize)>>,
    ) {
        let layouts = self.registry.layouts();
        if !node.is_live() || layouts.hides(node) {
            return;
        }
        if self.starts.contains(&node.id()) {
            self.met.borrow_mut().push((node.id(), found.len()));
        }
        if let Some(number) = self.feet.get(&node.id()) {
            self.footed.borrow_mut().push((*number, found.len()));
        }
        if let Some((text, block)) = self.registry.said().texts.get(&node.kind()) {
            let whole = || Passage { list: listed, ..self.passage(node, text, block, room) };
            match self.only.as_ref().map(|only| only.get(&node.id())) {
                None => {
                    let mut passage = whole();
                    if hosts.is_none()
                        && let Some(para) = self.cells.get(&node.id())
                    {
                        project_spacing(&mut passage, para);
                    }
                    if let Some(hosts) = hosts
                        && passage.marks.is_empty()
                        && (can_host(&passage) || illustration(&passage))
                    {
                        hosts.push((node.id(), found.len()));
                    }
                    found.push(Piece::text(passage));
                }
                Some(Some((from, to))) => found.push(Piece::text(cut(whole(), *from, *to))),
                Some(None) => {}
            }
            return;
        }
        if let Some(grid) = self.registry.said().grids.get(&node.kind()) {
            let mut inside = |cell: &Arc<Node>, room: Au| self.children(cell, room);
            if let Some(grid) = grid(node, room, &mut inside) {
                // A table that starts at the other side than its page starts at the left on a page
                // that starts at the right, and the other way round.
                let grid = Grid { rtl: self.rtl != grid.rtl, ..grid };
                // Read in part, a grid is the cells that are read.
                if let Some(only) = &self.only {
                    let inside = self.under.get(&node.id()).copied().unwrap_or(0);
                    found.extend(part(grid, inside < only.len()));
                } else {
                    if let Some(hosts) = hosts {
                        hosts.push((node.id(), found.len()));
                    }
                    found.push(Piece::Grid(grid));
                }
            }
            return;
        }
        let room = match layouts.get(node.kind()) {
            Some(Model::Flow(flow)) => room.minus(flow.start).minus(flow.end),
            _ => room,
        };
        self.append_children(node, room, found, hosts);
    }
}

/// Where on the pages the things stand that a file of pages keeps besides what it draws.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Landmarks {
    /// Each box of text that leads somewhere: its page, the box, the address.
    pub links: Vec<(usize, ed_display::Rect, Arc<str>)>,
    /// Each title in reading order: its level, its words, its page and how far down it stands.
    pub titles: Vec<(u8, String, usize, Au)>,
}

impl Registry {
    /// The links and the titles of a document where they stand on its pages, as the plugins say
    /// which text leads somewhere and which blocks are titles. What stands on a page not made yet
    /// is left out.
    pub fn landmarks(&self, doc: &Document, pages: &ed_layout::Paginator) -> Landmarks {
        let mut found = Landmarks::default();
        for id in crate::text_nodes(doc) {
            let Some(node) = doc.node(id) else { continue };
            if let Some(level) = self.said().titles.iter().find_map(|title| title(&node)) {
                let text = doc.text(id).unwrap_or_default();
                if let Some((page, frame)) = pages.frame(id).filter(|_| !text.trim().is_empty()) {
                    found.titles.push((level, text, page, frame.y));
                }
            }
            let Body::Inline(runs) = node.body() else { continue };
            // Runs side by side that lead to one address are one stretch.
            let mut stretches: Vec<(u64, u64, Arc<str>)> = Vec::new();
            let mut at = 0_u64;
            for run in runs.iter().filter(|run| run.is_live()) {
                let end = at.saturating_add(u64::try_from(run.text().encode_utf16().count()).unwrap_or(0));
                if let Some(address) = self.said().links.iter().find_map(|link| link(run.props())) {
                    match stretches.last_mut() {
                        Some((_, last, known)) if *last == at && *known == address => *last = end,
                        _ => stretches.push((at, end, address)),
                    }
                }
                at = end;
            }
            for (from, to, address) in stretches {
                for number in pages.pages_of(id) {
                    let Some(page) = pages.pages().get(number) else { continue };
                    for rect in ed_layout::cover(page, id, from, to) {
                        found.links.push((number, rect, Arc::clone(&address)));
                    }
                }
            }
        }
        found
    }

    /// The answer to [`TITLES`]: every title with words in it, in reading order.
    pub(crate) fn titles(&self, doc: &Document, labels: Option<&Labels>) -> Vec<crate::Told> {
        let computed;
        let labels = if let Some(known) = labels {
            known
        } else {
            computed = self.layouts().labels(doc);
            &computed
        };
        let mut found = Vec::new();
        for node in crate::text_blocks(doc) {
            let id = node.id();
            let Some(level) = self.said().titles.iter().find_map(|title| title(&node)) else { continue };
            let text = doc.text(id).unwrap_or_default();
            if text.trim().is_empty() {
                continue;
            }
            let word = |text: &str| ed_model::AttrValue::Str(Arc::from(text));
            let mut said = crate::Args::new()
                .with("level", ed_model::AttrValue::Int(i64::from(level)))
                .with("text", word(&text));
            if let Some(number) = labels.get(&id) {
                said = said.with("number", word(number));
            }
            found.push(crate::Told { object: false, said, at: Some((id, 0)), of: None });
        }
        found
    }

    /// What is picked between two blocks of text, the first in reading order first, where a plugin
    /// says it is not everything between them.
    pub fn picked(&self, doc: &Document, first: ed_model::NodeId, last: ed_model::NodeId) -> Option<Picked> {
        self.said().picks.iter().find_map(|picks| picks(doc, first, last))
    }

    /// What the fold of a name leaves out of a view and what it keeps shown, as the first plugin
    /// that knows the name says. `None` where nothing of that name can be folded.
    pub fn fold(&self, doc: &Document, name: &str) -> Option<Fold> {
        self.said().folds.iter().find_map(|folds| folds(doc, name))
    }

    /// What the plugins want laid behind the document's text: each stretch and its colour.
    pub fn laid_over(&self, doc: &Document) -> Vec<Laid> {
        self.said().overs.iter().flat_map(|over| over(doc)).collect()
    }

    /// What is picked of a document as prose, for whoever copies it: the blocks of text the
    /// stretches reach into, each cut to its stretch, and the grids any of them stands in — a
    /// cell none of them stands in is empty. What suggestions did and what notes are about is
    /// not told: the text is read as it reads now.
    pub fn prose_picked(
        &self,
        doc: &Document,
        spans: &[(ed_model::NodeId, u64, u64)],
        otherwise: Geometry,
    ) -> Vec<Piece> {
        let sheet = self.layouts().geometry(doc, otherwise);
        let only: BTreeMap<_, _> = spans.iter().map(|(node, from, to)| (*node, (*from, *to))).collect();
        let mut under: BTreeMap<ed_model::NodeId, usize> = BTreeMap::new();
        for block in only.keys() {
            let mut above = doc.parent_of(*block);
            while let Some(node) = above {
                let count = under.entry(node).or_default();
                *count = count.saturating_add(1);
                above = doc.parent_of(node);
            }
        }
        let labels = self.layouts().labels(doc);
        let cuts = BTreeMap::new();
        let walk = Walk {
            pages: None,
            cells: BTreeMap::new(),
            registry: self,
            labels,
            rtl: sheet.rtl,
            cuts,
            only: Some(only),
            under,
            starts: std::collections::BTreeSet::default(),
            met: std::cell::RefCell::default(),
            signs: BTreeMap::new(),
            feet: BTreeMap::new(),
            footed: std::cell::RefCell::default(),
        };
        let mut body = Vec::new();
        // The blocks at the head and the foot of pages are no part of the document's flow: what is
        // picked in them is read from them.
        let inside = spans.first().map(|(node, ..)| crate::text_nodes_around(doc, *node));
        let flows = inside.is_some_and(|around| around == crate::text_nodes(doc));
        if flows {
            walk.node(doc.root(), sheet.body().inline, None, &mut body, None);
        } else {
            for ended in self.said().ends.iter().flat_map(|ends| ends(doc, &sheet)) {
                if let Stands::Blocks(node) = ended.what {
                    body.extend(walk.children(&node, sheet.body().inline));
                }
            }
        }
        body
    }

    /// The document as prose, on the sheet it asks for; what it does not say about its sheet is as on
    /// `otherwise`.
    pub fn prose(&self, doc: &Document, otherwise: Geometry) -> Prose {
        self.read_prose(doc, otherwise, None)
    }

    /// Project overhanging objects onto the page for readers that clip them to
    /// the column or table cell. Page-pinned objects are attached to a body
    /// paragraph on their sheet. Short page openings can stay with their
    /// neighbour. The projection reads line spacing from the settled layout.
    /// Supply the completed pages of this document.
    pub fn prose_on_pages(&self, doc: &Document, pages: &ed_layout::Paginator) -> Prose {
        self.read_prose(doc, pages.geometry(), Some(pages))
    }

    fn read_prose(&self, doc: &Document, otherwise: Geometry, pages: Option<&ed_layout::Paginator>) -> Prose {
        let sheet = self.layouts().geometry(doc, otherwise);
        let (cuts, notes) = review(self, doc);
        let labels = self.layouts().labels(doc);
        let said = self.layouts().sections(doc, sheet);
        let starts =
            said.iter().map(|section| section.node).filter(|node| *node != doc.root().id()).collect();
        // What is set at the foot of pages, as long as its words are blocks of the document's own.
        let asides = self.layouts().asides(doc);
        let own = |node: &Arc<Node>| doc.parent_of(node.id()) == Some(doc.root().id());
        let (mut signs, mut feet) = (BTreeMap::new(), BTreeMap::new());
        for (number, aside) in asides.iter().filter(|aside| aside.nodes.iter().all(own)).enumerate() {
            signs.insert(aside.at, number);
            feet.extend(aside.nodes.iter().map(|node| (node.id(), number)));
        }
        let mut walk = Walk {
            pages,
            cells: pages.map(cell_paras).unwrap_or_default(),
            registry: self,
            labels,
            rtl: sheet.rtl,
            cuts,
            only: None,
            under: BTreeMap::new(),
            starts,
            met: std::cell::RefCell::default(),
            signs,
            feet,
            footed: std::cell::RefCell::default(),
        };
        // In columns, the room a block's lines have is a column's.
        let columns = self.layouts().columns(doc);
        let (count, gap) = (i32::try_from(columns.0).unwrap_or(1).max(1), columns.1);
        let whole = sheet.body().inline;
        let room =
            Au(whole.minus(Au(gap.0.saturating_mul(count.saturating_sub(1)))).0.div_euclid(count)).max(Au(1));
        let mut body = Vec::new();
        let mut candidates = Vec::new();
        walk.node(doc.root(), room, None, &mut body, pages.map(|_| &mut candidates));
        if let Some(pages) = pages {
            Hosts::collect(pages, candidates, &mut body, count == 1).attach(&mut body);
        }
        walk.pages = None;
        // What stands at the ends of pages has the whole width of the text.
        let room = whole;
        let (mut head, mut foot): (Option<End>, Option<End>) = (None, None);
        let (starts, mut sections) = self.prose_sections(doc, &said, &walk.met.borrow());
        for ended in self.said().ends.iter().flat_map(|ends| ends(doc, &sheet)) {
            let pieces = match ended.what {
                Stands::Blocks(node) => walk.children(&node, room),
                Stands::Line(passage) => vec![Piece::text(*passage)],
            };
            // A section's own: on that section, where it is one of the prose's.
            if let Some(section) = ended.section {
                let Some(at) = starts.iter().position(|start| *start == Some(section)) else { continue };
                let Some(own) = sections.get_mut(at) else { continue };
                let end = if ended.head { &mut own.head } else { &mut own.foot };
                let end = end.get_or_insert_with(ed_inline::OwnEnd::default);
                let slot = match ended.pages {
                    EndPages::First => &mut end.first,
                    EndPages::Even => &mut end.even,
                    EndPages::Every => {
                        end.edge = Some(ended.edge);
                        end.skip_first |= ended.skip_first;
                        &mut end.every
                    }
                };
                slot.get_or_insert_with(Vec::new).extend(pieces);
                continue;
            }
            let end = if ended.head { &mut head } else { &mut foot };
            // An end there was nothing of yet stands as far from the edge as its first part says.
            let end = end.get_or_insert_with(|| End {
                edge: ended.edge,
                skip_first: false,
                pieces: Vec::new(),
                first: None,
                even: None,
            });
            match ended.pages {
                EndPages::First => end.first.get_or_insert_with(Vec::new).extend(pieces),
                EndPages::Even => end.even.get_or_insert_with(Vec::new).extend(pieces),
                EndPages::Every => {
                    end.skip_first |= ended.skip_first;
                    end.pieces.extend(pieces);
                }
            }
        }
        let mut footnotes = vec![Vec::new(); walk.signs.len()];
        for (number, at) in walk.footed.take() {
            if let Some(words) = footnotes.get_mut(number) {
                words.push(at);
            }
        }
        Prose {
            footnotes,
            sheet,
            body,
            notes,
            head,
            foot,
            even_pages: self.said().evens.iter().any(|even| even(doc)),
            columns,
            sections,
            loose_ends: self.layouts().ends_loosely(doc),
        }
    }

    /// The sections of a document as prose: none where it is one section that shows no numbers.
    fn prose_sections(
        &self,
        doc: &Document,
        said: &[ed_layout::Section],
        met: &[(ed_model::NodeId, usize)],
    ) -> (Vec<Option<ed_model::NodeId>>, Vec<ed_inline::ProseSection>) {
        let numbers = |node: Option<ed_model::NodeId>, sheet: &Geometry| {
            self.said().numbers.iter().find_map(|numbers| numbers(doc, node, sheet))
        };
        let root = doc.root().id();
        let mut found: Vec<ed_inline::ProseSection> = Vec::new();
        let mut starts = Vec::new();
        for section in said {
            let node = (section.node != root).then_some(section.node);
            let at = match node {
                None => 0,
                Some(node) => match met.iter().find(|(id, _)| *id == node) {
                    Some((_, at)) => *at,
                    None => continue,
                },
            };
            let numbers = numbers(node, &section.geometry);
            starts.push(node);
            found.push(ed_inline::ProseSection {
                at,
                sheet: section.geometry,
                first_number: section.first_number,
                numbers,
                head: None,
                foot: None,
            });
        }
        let alone = found.len() == 1
            && found.iter().all(|section| section.numbers.is_none() && section.first_number.is_none());
        if alone { (Vec::new(), Vec::new()) } else { (starts, found) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_margin_anchor_prefers_its_side_of_the_sheet_but_avoids_its_edges() {
        let sheet = SheetHosts {
            top: Au::ZERO,
            height: Au(900),
            table: None,
            paragraphs: vec![(Au(50), 1), (Au(315), 2), (Au(455), 3), (Au(580), 4), (Au(850), 5)],
        };
        assert_eq!(sheet.nearest(Au(5)), Some(2));
        assert_eq!(sheet.nearest(Au(430)), Some(3));
        assert_eq!(sheet.nearest(Au(855)), Some(4));
        // A deep footer leaves less usable text area than the physical sheet.
        let inset = SheetHosts { top: Au(60), height: Au(600), table: Some(6), ..sheet };
        assert_eq!(inset.nearest(Au(855)), Some(3));
        let across_table = SheetHosts {
            top: Au(60),
            height: Au(420),
            table: None,
            paragraphs: vec![(Au(185), 1), (Au(457), 2)],
        };
        assert_eq!(across_table.nearest(Au(510)), Some(1));
    }
}
