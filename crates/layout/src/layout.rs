//! What a kind of node must provide to be laid out, and what it is handed while doing so.

use core::any::Any;
use core::fmt;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use ed_model::{Body, Document, KindId, Node, NodeId};

use crate::cache::Cache;
use crate::flow;
use crate::fragment::Fragment;
use crate::resources::Resources;
use crate::token::Token;
use ed_base::{Au, Size};

/// The choices that change where things land. A document laid out twice under the same policy gives the
/// same pages.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Policy {
    pub version: u32,
    /// Between two blocks, use the larger of the two spaces instead of their sum.
    pub collapse_spacing: bool,
    /// The fewest lines of a paragraph left at the bottom of a page.
    pub orphans: u32,
    /// The fewest lines of a paragraph carried to the top of the next page.
    pub widows: u32,
    /// The height of the box that stands in for a node no plugin lays out.
    pub placeholder: Au,
}

impl Policy {
    /// The policy for a document whose pages end loosely: a line may stand alone at the foot of
    /// a page or at the head of the next.
    #[must_use]
    pub fn loosely(self) -> Self {
        Self { orphans: 1, widows: 1, ..self }
    }
}

impl Default for Policy {
    fn default() -> Self {
        Self { version: 1, collapse_spacing: false, orphans: 2, widows: 2, placeholder: Au::points(24) }
    }
}

/// The page a node is being placed on.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Paged {
    /// The height of a whole empty page body.
    pub full: Au,
    /// The height still free below what has been placed.
    pub left: Au,
    /// Nothing has been placed on this page before this node. Such a node must place something.
    pub at_start: bool,
}

/// Everything a node may know about where it is being laid out.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Space {
    pub inline: Au,
    /// `None` when the node is only being measured: it is then placed whole.
    pub page: Option<Paged>,
}

/// How good a place to end the page is. Later is better.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Appeal {
    LastResort,
    /// Separates things that asked to stay together.
    ViolatesKeep,
    /// Leaves too few lines of a paragraph on one side.
    ViolatesWidowsOrphans,
    Perfect,
    /// The document asks for a new page here.
    Forced,
}

/// What is left of a node after the part placed on this page.
#[derive(Clone, Debug)]
pub struct Rest {
    pub token: Arc<Token>,
    /// How good it is to end the page where this part ends.
    pub appeal: Appeal,
}

#[derive(Clone, Debug)]
pub enum Outcome {
    /// One fragment for this page. `rest` is `None` when the node is finished.
    Placed { fragment: Arc<Fragment>, rest: Option<Rest> },
    /// Nothing placed; the node wants to start on the next page. Not allowed at the start of a page.
    BreakBefore,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Keep {
    /// Stay on the same page as the block that follows.
    pub with_next: bool,
    /// Do not split across pages if it can be helped.
    pub together: bool,
    /// Start on a new page.
    pub break_before: bool,
}

/// What the block that holds a node needs to know about it. Read from the node alone.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Rules {
    pub keep: Keep,
    pub space_before: Au,
    pub space_after: Au,
}

/// The costly part of a node's layout, done once per content and width and kept. It must not depend on
/// where on a page the node lands.
pub trait Prepared: Any + Send + Sync + fmt::Debug {
    /// The height of the node placed whole.
    fn block_size(&self) -> Au;
    fn as_any(&self) -> &dyn Any;
}

/// The layout of one kind of node. Both steps read the node and what they are handed, nothing else.
pub trait BlockLayout: Send + Sync {
    fn rules(&self, node: &Node) -> Rules {
        let _ = node;
        Rules::default()
    }

    fn prepare(&self, node: &Arc<Node>, inline: Au, cx: &mut Cx<'_>) -> Arc<dyn Prepared>;

    /// Cut the part for this page out of what was prepared. Cheap.
    fn fragment(
        &self,
        node: &Arc<Node>,
        prepared: &dyn Prepared,
        space: &Space,
        resume: Option<&Token>,
        cx: &mut Cx<'_>,
    ) -> Outcome;
}

/// A node that lays its child nodes one under another.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Flow {
    /// Room left empty at the start and end of each line of children.
    pub start: Au,
    pub end: Au,
}

#[derive(Clone)]
pub enum Model {
    Flow(Flow),
    Block(Arc<dyn BlockLayout>),
}

impl fmt::Debug for Model {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Flow(flow) => flow.fmt(f),
            Self::Block(_) => f.write_str("Block"),
        }
    }
}

/// Says what the children of one node are labelled with, where a label depends on the children before:
/// the number of a list item. It is handed the shown children in order and answers with one label or
/// none for each. A label is given by what the children are and say of themselves — their kinds
/// and what they say by name — never by what they hold: where neither changed, the labels given
/// before are kept without asking again.
pub type LabelFn = dyn Fn(&[Arc<Node>]) -> Vec<Option<Arc<str>>> + Send + Sync;

/// Says of a table whether what its cells hold is labelled as part of what holds the table: each
/// cell of a row counting on from the same place, the row as far as its cell that went furthest.
pub type ThroughFn = dyn Fn(&Node) -> bool + Send + Sync;

/// Says what sheet a document asks for, given the sheet it would be laid out on otherwise.
pub type SheetFn = dyn Fn(&Document, crate::Geometry) -> crate::Geometry + Send + Sync;
/// Says where a document's sections start after its first — the blocks that break it into them,
/// in reading order — and the sheet and first page number each asks for, given the document's own
/// sheet. An entry for the root says the first page number of the document's own section.
pub type SectionsFn = dyn Fn(&Document, crate::Geometry) -> Vec<Section> + Send + Sync;

/// Where a section of a document starts, the sheet its pages are made on, and the number its first
/// page has where it does not go on from the page before.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Section {
    pub node: NodeId,
    pub geometry: crate::Geometry,
    pub first_number: Option<usize>,
}

/// How many columns the text of a document's pages is set in, and the room between two of them.
pub type ColumnsFn = dyn Fn(&Document) -> Option<(usize, Au)> + Send + Sync;
/// Whether a document's pages end loosely: see [`Policy::loosely`].
pub type LooseFn = dyn Fn(&Document) -> bool + Send + Sync;

/// Says how much room what stands on every page needs at the top of the sheet and at its bottom: the
/// text of a page starts no higher and ends no lower.
pub type RoomFn = dyn Fn(&Sheet<'_>) -> (Au, Au) + Send + Sync;

/// One page among the pages of a document, for whoever draws what stands on every page.
#[derive(Clone, Copy, Debug)]
pub struct Sheet<'a> {
    pub doc: &'a Document,
    pub resources: &'a Resources,
    pub geometry: crate::Geometry,
    /// The page's number, from 1, and how many pages are made so far.
    pub number: usize,
    pub pages: usize,
    /// The number the page shows, counted from where its section starts them again.
    pub shown: usize,
    /// The block its section starts at; `None` in the document's own section.
    pub section: Option<NodeId>,
    /// The page is the first of its section.
    pub first: bool,
    pub(crate) layouts: &'a Layouts,
    pub(crate) policy: &'a Policy,
    pub(crate) labels: &'a Labels,
}

impl Sheet<'_> {
    /// Lay a node of the document out whole at a width, as it would stand in no page: for what is
    /// drawn on every page, such as the blocks at its head. Nothing of this is kept; it is for nodes
    /// that are small.
    pub fn lay(&self, node: &Arc<Node>, inline: Au) -> Option<Arc<crate::Fragment>> {
        self.lay_with(node, inline, self.resources)
    }

    /// The same, with other things for layouts to read than the document's own: what the page being
    /// drawn adds, such as its number.
    pub fn lay_with(
        &self,
        node: &Arc<Node>,
        inline: Au,
        resources: &Resources,
    ) -> Option<Arc<crate::Fragment>> {
        let (mut cache, mut stats) = (Cache::default(), Stats::default());
        let mut cx = Cx {
            doc: self.doc,
            policy: self.policy,
            resources,
            labels: self.labels,
            layouts: self.layouts,
            cache: &mut cache,
            stats: &mut stats,
            examined: 0,
            intruding: Vec::new(),
            aside: &NONE_ASIDE,
            folded: &NONE_ASIDE,
            room_after: &NO_ROOM,
            breaks: &NONE_ASIDE,
        };
        match cx.place(node, &Space { inline, page: None }, None) {
            Outcome::Placed { fragment, .. } => Some(fragment),
            Outcome::BreakBefore => None,
        }
    }
}

/// Draws what stands on a page besides the document's content: the lines at its head and foot.
pub type FurnishFn = dyn Fn(&Sheet<'_>, &mut ed_display::List) + Send + Sync;

/// A part of the document that stands on a page outside its flow — the blocks at the head and the foot
/// of every page — laid out, with its corner's place on the sheet. Unlike what is only drawn there,
/// its text can be clicked, written in and picked.
#[derive(Clone, Debug)]
pub struct Stood {
    pub fragment: Arc<Fragment>,
    pub x: Au,
    pub y: Au,
}

/// No blocks set aside: what is laid out away from the pages' own flow leaves none out.
pub(crate) static NONE_ASIDE: std::collections::BTreeSet<NodeId> = std::collections::BTreeSet::new();
/// No room kept after any block.
pub(crate) static NO_ROOM: std::collections::BTreeMap<NodeId, Au> = std::collections::BTreeMap::new();

/// What stands on a sheet outside the flow.
pub type StandFn = dyn Fn(&Sheet<'_>) -> Vec<Stood> + Send + Sync;

/// Blocks of the document that are set at the foot of a page and not where they are in the
/// flow — the words of a note —: the place in the text they belong to, a sign in a block of
/// text at an offset in UTF-16 units, and the blocks. They stand on the page that sign is on.
#[derive(Clone, Debug)]
pub struct Aside {
    pub at: (NodeId, u64),
    pub nodes: Vec<Arc<Node>>,
}

/// Says which blocks of a document are set at the foot of pages, in the order they are read.
pub type AsideFn = dyn Fn(&Document) -> Vec<Aside> + Send + Sync;

/// The label of every node that has one.
pub type Labels = BTreeMap<NodeId, Arc<str>>;

/// The labels found under each node that holds blocks or cells, by where the node is kept: the
/// node itself is held, so that what is kept is of that very node and no other.
type Found = Arc<[(NodeId, Arc<str>)]>;
type Parts = BTreeMap<usize, (Arc<Node>, Found)>;

/// What a paginator keeps of the labels of the document it last saw, to find the next version's
/// without going through what did not change.
#[derive(Clone, Default)]
pub struct LabelsKept {
    parts: Parts,
    // A holder with numbering continued through a table needs the labels of
    // the entire subtree, not just the labels of its immediate children.
    continued: BTreeMap<NodeId, (Arc<Node>, Found)>,
    /// For each node that holds blocks: the node as it was last gone through, and the labels its
    /// own blocks were given.
    own: BTreeMap<NodeId, (Arc<Node>, Found)>,
}

impl core::fmt::Debug for LabelsKept {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("LabelsKept")
            .field("continued", &self.continued.len())
            .field("parts", &self.parts.len())
            .field("own", &self.own.len())
            .finish()
    }
}

/// The layout of every kind of node that has one.
#[derive(Clone, Default)]
pub struct Layouts {
    by_kind: BTreeMap<KindId, Model>,
    labellers: Vec<Arc<LabelFn>>,
    through: Vec<Arc<ThroughFn>>,
    sheets: Vec<Arc<SheetFn>>,
    sections: Vec<Arc<SectionsFn>>,
    columns: Vec<Arc<ColumnsFn>>,
    loose: Vec<Arc<LooseFn>>,
    furniture: Vec<Arc<FurnishFn>>,
    stands: Vec<Arc<StandFn>>,
    asides: Vec<Arc<AsideFn>>,
    rooms: Vec<Arc<RoomFn>>,
    /// The attribute by which a node says that it is not shown.
    hidden: Option<ed_model::AttrKey>,
}

impl fmt::Debug for Layouts {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Layouts")
            .field("by_kind", &self.by_kind)
            .field("labellers", &self.labellers.len())
            .field("through", &self.through.len())
            .field("sheets", &self.sheets.len())
            .field("sections", &self.sections.len())
            .field("columns", &self.columns.len())
            .field("loose", &self.loose.len())
            .field("furniture", &self.furniture.len())
            .field("stands", &self.stands.len())
            .field("asides", &self.asides.len())
            .field("rooms", &self.rooms.len())
            .field("hidden", &self.hidden)
            .finish()
    }
}

impl Layouts {
    pub fn new() -> Self {
        Self::default()
    }

    /// `false` if the kind already had a layout; the first one stays.
    pub fn insert(&mut self, kind: KindId, model: Model) -> bool {
        if self.by_kind.contains_key(&kind) {
            return false;
        }
        self.by_kind.insert(kind, model);
        true
    }

    pub fn get(&self, kind: KindId) -> Option<&Model> {
        self.by_kind.get(&kind)
    }

    /// Name the attribute by which a node says that it is there but not shown. A flow leaves such a
    /// child out.
    pub fn hide_by(&mut self, attr: ed_model::AttrKey) {
        self.hidden = Some(attr);
    }

    /// Whether a node says that it is not shown.
    pub fn hides(&self, node: &Node) -> bool {
        self.hidden.is_some_and(|attr| node.attr(attr) == Some(&ed_model::AttrValue::Bool(true)))
    }

    /// Add something drawn on every page besides its content.
    pub fn furnish(&mut self, furnish: Arc<FurnishFn>) {
        self.furniture.push(furnish);
    }

    pub fn stand(&mut self, stand: Arc<StandFn>) {
        self.stands.push(stand);
    }

    /// Add a say in which blocks are set at the foot of pages.
    pub fn aside(&mut self, aside: Arc<AsideFn>) {
        self.asides.push(aside);
    }

    /// The blocks of a document that are set at the foot of pages, with where each belongs.
    pub fn asides(&self, doc: &Document) -> Vec<Aside> {
        self.asides.iter().flat_map(|aside| aside(doc)).collect()
    }

    /// The parts of the document that stand on a sheet outside the flow.
    pub fn stood(&self, sheet: &Sheet<'_>) -> Vec<Stood> {
        self.stands.iter().flat_map(|stand| stand(sheet)).collect()
    }

    /// Draw what stands on a page besides its content, after it.
    pub fn furniture(&self, sheet: &Sheet<'_>, list: &mut ed_display::List) {
        for furnish in &self.furniture {
            furnish(sheet, list);
        }
    }

    /// Add a say in how much room what stands on every page needs at the top and the bottom.
    pub fn room(&mut self, room: Arc<RoomFn>) {
        self.rooms.push(room);
    }

    /// The sheet with margins at the top and the bottom no smaller than what stands on every page
    /// needs, as far as that leaves the text the room every sheet has.
    pub(crate) fn with_room(&self, sheet: &Sheet<'_>) -> crate::Geometry {
        let mut geometry = sheet.geometry;
        let (mut top, mut bottom) = (geometry.top, geometry.bottom);
        for room in &self.rooms {
            let (above, below) = room(sheet);
            (top, bottom) = (top.max(above), bottom.max(below));
        }
        // The text keeps a third of the sheet at least, whatever is asked for.
        let most = Au(geometry.height.0.saturating_sub(geometry.height.0.div_euclid(3)));
        if top.plus(bottom) <= most {
            (geometry.top, geometry.bottom) = (top, bottom);
        }
        geometry
    }

    /// Add a say in the sheet a document is laid out on. Each is handed what the one before it gave.
    pub fn sheet(&mut self, sheet: Arc<SheetFn>) {
        self.sheets.push(sheet);
    }

    /// Add a say in where a document's sections start and what sheet each asks for.
    pub fn section(&mut self, sections: Arc<SectionsFn>) {
        self.sections.push(sections);
    }

    /// Where a document's sections start after its first, in reading order, and what each asks
    /// for, `sheet` being the document's own; an entry for the root is about the first section.
    pub fn sections(&self, doc: &Document, sheet: crate::Geometry) -> Vec<Section> {
        self.sections.iter().flat_map(|sections| sections(doc, sheet)).collect()
    }

    /// Add a say in how many columns a document's text is set in. The first that says so is heard.
    pub fn column(&mut self, columns: Arc<ColumnsFn>) {
        self.columns.push(columns);
    }

    /// Add a say in whether a document's pages end loosely. Any that says so is heard.
    pub fn loose(&mut self, loose: Arc<LooseFn>) {
        self.loose.push(loose);
    }

    /// Whether the document's pages end loosely: see [`Policy::loosely`].
    pub fn ends_loosely(&self, doc: &Document) -> bool {
        self.loose.iter().any(|loose| loose(doc))
    }

    /// How many columns the text of a document's pages is set in and the room between two: one
    /// column where nobody says, never fewer than one nor more than eight.
    pub fn columns(&self, doc: &Document) -> (usize, Au) {
        let said = self.columns.iter().find_map(|columns| columns(doc));
        said.map_or((1, Au::ZERO), |(count, gap)| (count.clamp(1, 8), gap.max(Au::ZERO)))
    }

    /// The sheet a document is laid out on, `otherwise` being the one for a document that says nothing.
    pub fn geometry(&self, doc: &Document, otherwise: crate::Geometry) -> crate::Geometry {
        self.sheets.iter().fold(otherwise, |geometry, sheet| sheet(doc, geometry))
    }

    /// Add a say in what nodes are labelled with. Where two give a node a label, the first one's stands.
    pub fn label(&mut self, labeller: Arc<LabelFn>) {
        self.labellers.push(labeller);
    }

    /// Add a say in which tables are labelled through: see [`ThroughFn`].
    pub fn label_through(&mut self, through: Arc<ThroughFn>) {
        self.through.push(through);
    }

    /// Whether a node is a table whose cells are labelled as part of what holds it.
    fn labelled_through(&self, node: &Node) -> bool {
        matches!(node.body(), Body::Grid(_)) && self.through.iter().any(|through| through(node))
    }

    /// The shown children of a node.
    fn shown(node: &Node) -> Vec<Arc<Node>> {
        match node.body() {
            Body::Blocks(children) => children
                .iter()
                .map(|child| Arc::clone(child.node()))
                .filter(|child| child.is_live())
                .collect(),
            _ => Vec::new(),
        }
    }

    /// The shown cells of a table, row by row.
    fn rows_of(node: &Node) -> Vec<Vec<Arc<Node>>> {
        let Body::Grid(grid) = node.body() else { return Vec::new() };
        let cols: Vec<_> = grid.cols().filter(|col| col.is_live()).map(ed_model::Line::id).collect();
        grid.rows()
            .filter(|row| row.is_live())
            .map(|row| cols.iter().filter_map(|col| grid.cell(row.id(), *col).map(Arc::clone)).collect())
            .collect()
    }

    /// What every labeller gives a list of blocks, the first one's standing where two give one.
    fn given(&self, shown: &[Arc<Node>]) -> Vec<Option<Arc<str>>> {
        let mut given: Vec<Option<Arc<str>>> = vec![None; shown.len()];
        for labeller in &self.labellers {
            for (slot, label) in given.iter_mut().zip(labeller(shown)) {
                if slot.is_none() {
                    *slot = label;
                }
            }
        }
        given
    }

    /// The blocks a list stands for when labels are counted: a table labelled through is, row by
    /// row, the blocks of its cell that was given the most labels.
    fn counted(&self, shown: &[Arc<Node>]) -> Vec<Arc<Node>> {
        let mut out = Vec::new();
        for child in shown {
            if !self.labelled_through(child) {
                out.push(Arc::clone(child));
                continue;
            }
            for row in Self::rows_of(child) {
                let base = out.len();
                let mut best: Option<(usize, Vec<Arc<Node>>)> = None;
                for cell in &row {
                    let mut list = out.clone();
                    list.extend(self.counted(&Self::shown(cell)));
                    let many = self.given(&list).iter().skip(base).filter(|label| label.is_some()).count();
                    if best.as_ref().is_none_or(|(most, _)| many > *most) {
                        best = Some((many, list.split_off(base)));
                    }
                }
                out.extend(best.map(|(_, blocks)| blocks).unwrap_or_default());
            }
        }
        out
    }

    /// Label each cell against the same preceding blocks. Carry the winning column of
    /// each row forward so later tables do not recount this table from the start.
    fn labels_through(
        &self,
        table: &Node,
        before: &mut Vec<Arc<Node>>,
        kept: &LabelsKept,
        used: &mut LabelsKept,
    ) -> Vec<(NodeId, Arc<str>)> {
        let mut found = Vec::new();
        for row in Self::rows_of(table) {
            let base = before.len();
            let mut best: Option<(usize, Vec<Arc<Node>>)> = None;
            for cell in &row {
                let own = Self::shown(cell);
                let mut list = before.clone();
                list.extend(own.iter().cloned());
                let given = self.given(&list);
                let mine: BTreeMap<NodeId, Arc<str>> = list
                    .iter()
                    .zip(&given)
                    .skip(base)
                    .filter_map(|(node, label)| Some((node.id(), Arc::clone(label.as_ref()?))))
                    .collect();
                found.extend(
                    own.iter().filter_map(|node| Some((node.id(), Arc::clone(mine.get(&node.id())?)))),
                );
                for child in own.iter().filter(|child| !matches!(child.body(), Body::Leaf | Body::Inline(_)))
                {
                    found.extend(self.labels_under(child, kept, used).iter().cloned());
                }
                let (many, blocks) = if own.iter().any(|child| self.labelled_through(child)) {
                    list.truncate(base);
                    list.extend(self.counted(&own));
                    let many = self.given(&list).iter().skip(base).filter(|label| label.is_some()).count();
                    (many, list.split_off(base))
                } else {
                    (mine.len(), own)
                };
                if best.as_ref().is_none_or(|(most, _)| many > *most) {
                    best = Some((many, blocks));
                }
            }
            before.extend(best.map(|(_, blocks)| blocks).unwrap_or_default());
        }
        found
    }

    /// The labels of a whole document. Costs nothing when nobody labels anything.
    /// The labels of a whole document, made from what was kept of the labels of an earlier version
    /// of it: a part of the document that is the very same as it was — a table nobody wrote in — is
    /// not gone through again. What is kept afterwards is what this version used.
    pub fn labels_from(&self, doc: &Document, kept: &mut LabelsKept) -> Labels {
        let mut labels = Labels::new();
        if self.labellers.is_empty() {
            return labels;
        }
        let mut used = LabelsKept::default();
        for (node, label) in self.labels_under(doc.root(), kept, &mut used).iter() {
            labels.entry(*node).or_insert_with(|| Arc::clone(label));
        }
        *kept = used;
        labels
    }

    fn same_block(was: &Arc<Node>, now: &Arc<Node>) -> bool {
        Arc::ptr_eq(was, now)
            || (was.id() == now.id()
                && was.kind() == now.kind()
                && was
                    .attrs()
                    .map(|(key, value, _)| (key, value))
                    .eq(now.attrs().map(|(key, value, _)| (key, value))))
    }

    // LabelFn reads block kinds and properties. A text edit replaces the
    // ancestors too, so descend through changed paths and skip shared parts.
    fn same_labelling(&self, was: &Arc<Node>, now: &Arc<Node>) -> bool {
        if Arc::ptr_eq(was, now) {
            return true;
        }
        if !Self::same_block(was, now) || was.is_live() != now.is_live() {
            return false;
        }
        match (was.body(), now.body()) {
            (Body::Inline(_), Body::Inline(_)) | (Body::Leaf, Body::Leaf) => true,
            (Body::Blocks(left), Body::Blocks(right)) => {
                let mut before = left.iter();
                right.iter().all(|child| {
                    before.next().is_some_and(|old| self.same_labelling(old.node(), child.node()))
                }) && before.next().is_none()
            }
            (Body::Grid(_), Body::Grid(_)) => {
                if self.labelled_through(was) != self.labelled_through(now) {
                    return false;
                }
                let old = Self::rows_of(was);
                let new = Self::rows_of(now);
                old.len() == new.len()
                    && old.iter().zip(&new).all(|(a, b)| {
                        a.len() == b.len() && a.iter().zip(b).all(|(x, y)| self.same_labelling(x, y))
                    })
            }
            _ => false,
        }
    }

    /// The labels of a node's own blocks: those it had when it was last gone through, where its
    /// blocks are the same in number, each the same block of the same kind saying the same of
    /// itself — a label is given by what blocks are and say, never by what they hold — and
    /// otherwise what the plugins give now.
    fn own_labels(&self, node: &Node, shown: &[Arc<Node>], kept: &LabelsKept) -> Found {
        if let Some((before, found)) = kept.own.get(&node.id())
            && let Body::Blocks(children) = before.body()
        {
            let mut old = children.iter().map(ed_model::Child::node).filter(|child| child.is_live());
            let same = shown.iter().all(|now| old.next().is_some_and(|was| Self::same_block(was, now)))
                && old.next().is_none();
            if same {
                return Arc::clone(found);
            }
        }
        shown.iter().zip(self.given(shown)).filter_map(|(child, label)| Some((child.id(), label?))).collect()
    }

    /// The labels of everything under a node, in the order they are found. A node that holds
    /// blocks or cells and is the same as one gone through before has the labels found then.
    fn labels_under(
        &self,
        node: &Arc<Node>,
        kept: &LabelsKept,
        used: &mut LabelsKept,
    ) -> Arc<[(NodeId, Arc<str>)]> {
        let key = Arc::as_ptr(node) as usize;
        if let Some((same, found)) = kept.parts.get(&key).filter(|(same, _)| Arc::ptr_eq(same, node)) {
            used.parts.insert(key, (Arc::clone(same), Arc::clone(found)));
            // What it gave its own blocks is kept with it, for when something under it changes.
            if let Some(own) = kept.own.get(&node.id()) {
                used.own.insert(node.id(), own.clone());
            }
            return Arc::clone(found);
        }
        let mut found: Vec<(NodeId, Arc<str>)> = Vec::new();
        let inner: Vec<Arc<Node>> = match node.body() {
            Body::Leaf | Body::Inline(_) => return Arc::from(found),
            Body::Blocks(children) => {
                let shown: Vec<Arc<Node>> = children
                    .iter()
                    .map(|child| Arc::clone(child.node()))
                    .filter(|child| child.is_live())
                    .collect();
                if let Some((before, labels)) = kept.continued.get(&node.id())
                    && self.same_labelling(before, node)
                {
                    used.continued.insert(node.id(), (Arc::clone(node), Arc::clone(labels)));
                    return Arc::clone(labels);
                }
                if shown.iter().any(|child| self.labelled_through(child)) {
                    // What a table labelled through holds counts in its holder's labels: nothing
                    // kept of the holder's own blocks alone is right for it.
                    let mut counted = Vec::with_capacity(shown.len());
                    let mut cells = Vec::new();
                    for child in &shown {
                        if self.labelled_through(child) {
                            cells.extend(self.labels_through(child, &mut counted, kept, used));
                        } else {
                            counted.push(Arc::clone(child));
                        }
                    }
                    let ids: BTreeSet<NodeId> = shown.iter().map(|child| child.id()).collect();
                    let given = self.given(&counted);
                    found.extend(
                        counted
                            .iter()
                            .zip(given)
                            .filter(|(child, _)| ids.contains(&child.id()))
                            .filter_map(|(child, label)| Some((child.id(), label?))),
                    );
                    found.extend(cells);
                    let rest: Vec<Arc<Node>> =
                        shown.into_iter().filter(|child| !self.labelled_through(child)).collect();
                    for child in
                        rest.iter().filter(|child| !matches!(child.body(), Body::Leaf | Body::Inline(_)))
                    {
                        found.extend(self.labels_under(child, kept, used).iter().cloned());
                    }
                    let labels: Found = Arc::from(found);
                    used.continued.insert(node.id(), (Arc::clone(node), Arc::clone(&labels)));
                    return labels;
                }
                let own = self.own_labels(node, &shown, kept);
                found.extend(own.iter().cloned());
                used.own.insert(node.id(), (Arc::clone(node), own));
                shown
            }
            Body::Grid(grid) => {
                let mut cells = Vec::new();
                for row in grid.rows().filter(|row| row.is_live()) {
                    for col in grid.cols().filter(|col| col.is_live()) {
                        cells.extend(grid.cell(row.id(), col.id()).map(Arc::clone));
                    }
                }
                cells
            }
        };
        // Text holds nothing that is labelled: only what holds blocks or cells is gone into.
        for child in inner.iter().filter(|child| !matches!(child.body(), Body::Leaf | Body::Inline(_))) {
            found.extend(self.labels_under(child, kept, used).iter().cloned());
        }
        let found: Arc<[(NodeId, Arc<str>)]> = Arc::from(found);
        used.parts.insert(key, (Arc::clone(node), Arc::clone(&found)));
        found
    }

    pub fn labels(&self, doc: &Document) -> Labels {
        self.labels_from(doc, &mut LabelsKept::default())
    }

    pub fn rules(&self, node: &Node) -> Rules {
        match self.by_kind.get(&node.kind()) {
            Some(Model::Block(layout)) => layout.rules(node),
            _ => Rules::default(),
        }
    }
}

/// How much work a layout pass did.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Stats {
    /// Pages laid out, not counting pages taken over unchanged.
    pub pages: u64,
    /// Times a node's costly step ran.
    pub prepared: u64,
    /// Times a node was asked for one page's part.
    pub fragmented: u64,
    /// Times a node was placed whole from what was kept.
    pub reused: u64,
    /// Times what stands outside the flow on a page — its head, its foot — was set.
    pub stood: u64,
}

/// Handed to a layout while it works.
pub struct Cx<'a> {
    pub doc: &'a Document,
    pub policy: &'a Policy,
    /// What layouts read besides the document: fonts and the like.
    pub resources: &'a Resources,
    pub(crate) labels: &'a Labels,
    pub(crate) layouts: &'a Layouts,
    pub(crate) cache: &'a mut Cache,
    pub(crate) stats: &'a mut Stats,
    /// The last node, counted in reading order, that was looked at.
    pub(crate) examined: u64,
    /// Room the node being laid out keeps its text out of, from what floats out of the nodes
    /// before it under the same holder: counted from the node's own box.
    pub(crate) intruding: Vec<crate::Kept>,
    /// The blocks that are set at the foot of pages: a flow leaves them out.
    pub(crate) aside: &'a std::collections::BTreeSet<NodeId>,
    /// The blocks one user's view has folded away: a flow leaves them out and gives them no room.
    pub(crate) folded: &'a std::collections::BTreeSet<NodeId>,
    /// Room one user's view keeps after blocks: added to the room after each.
    pub(crate) room_after: &'a std::collections::BTreeMap<NodeId, Au>,
    /// The blocks a section starts at: each starts a new page.
    pub(crate) breaks: &'a std::collections::BTreeSet<NodeId>,
}

impl fmt::Debug for Cx<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Cx").field("examined", &self.examined).finish_non_exhaustive()
    }
}

struct Placeholder;

impl crate::fragment::Payload for Placeholder {
    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl fmt::Debug for Placeholder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Placeholder")
    }
}

impl Cx<'_> {
    /// What a node is labelled with: the number of a list item. Not part of what `prepare` may read: a
    /// label changes when other nodes do, and only the cheap step is done again then.
    pub fn label(&self, node: NodeId) -> Option<&Arc<str>> {
        self.labels.get(&node)
    }

    /// Lay out any node: one part for this page, or the whole of it when `space` has no page.
    pub fn place(&mut self, node: &Arc<Node>, space: &Space, resume: Option<&Token>) -> Outcome {
        self.node(node, space, resume, None)
    }

    /// Room the node being laid out keeps its text out of: what floats out of the nodes before
    /// it, counted from the left edge of this node's box and down from its top.
    pub fn kept_out(&self) -> &[crate::Kept] {
        &self.intruding
    }

    /// The height of a node placed whole at this width.
    pub fn measure(&mut self, node: &Arc<Node>, inline: Au) -> Au {
        match self.place(node, &Space { inline, page: None }, None) {
            Outcome::Placed { fragment, .. } => fragment.size.block,
            Outcome::BreakBefore => Au::ZERO,
        }
    }

    /// `ordinal` is the node's count in reading order when the pages should remember how far they looked.
    pub(crate) fn node(
        &mut self,
        node: &Arc<Node>,
        space: &Space,
        resume: Option<&Token>,
        ordinal: Option<u64>,
    ) -> Outcome {
        let resume = resume.filter(|token| token.node == node.id());
        match self.layouts.get(node.kind()) {
            Some(Model::Flow(spec)) => flow::run(self, node, *spec, space, resume, ordinal),
            Some(Model::Block(layout)) => {
                let layout = Arc::clone(layout);
                self.block(&*layout, node, space, resume)
            }
            None => self.placeholder(node, space),
        }
    }

    fn block(
        &mut self,
        layout: &dyn BlockLayout,
        node: &Arc<Node>,
        space: &Space,
        resume: Option<&Token>,
    ) -> Outcome {
        // A node that carries on from an earlier page is laid out as it was there: keeping out
        // of the room it kept out of when it was started, or its lines would be other lines.
        if let Some(kept) = resume.map(|token| token.kept.clone()) {
            self.intruding = kept;
        }
        // What is kept for a node holds for its content and for the room it must keep out of.
        let mix = |hash: u128, value: Au| {
            hash.wrapping_mul(0x0000_0100_0000_01B3).wrapping_add(u128::from(value.0.cast_unsigned()))
        };
        let hash = self.intruding.iter().fold(node.content_hash(), |hash, kept| {
            [kept.left, kept.right, kept.top, kept.bottom].into_iter().fold(hash ^ 0x9E37_79B9, mix)
        });
        let id = node.id();
        let label = self.labels.get(&id).cloned();
        let (prepared, whole) = if let Some(hit) = self.cache.get(id, hash, space.inline, label.as_ref()) {
            hit
        } else {
            let prepared = layout.prepare(node, space.inline, self);
            self.stats.prepared = self.stats.prepared.saturating_add(1);
            self.cache.put(id, hash, space.inline, Arc::clone(&prepared));
            (prepared, None)
        };
        let fits = space.page.is_none_or(|page| prepared.block_size() <= page.left);
        if resume.is_some() || !fits {
            self.stats.fragmented = self.stats.fragmented.saturating_add(1);
            let outcome = layout.fragment(node, &*prepared, space, resume, self);
            // Where it stops, it notes the room it kept out of for the page that carries on.
            return match outcome {
                Outcome::Placed { fragment, rest: Some(rest) } if !self.intruding.is_empty() => {
                    let token = rest.token.keeping(self.intruding.clone());
                    Outcome::Placed { fragment, rest: Some(Rest { token, appeal: rest.appeal }) }
                }
                other => other,
            };
        }
        // Placed whole, a node looks the same wherever on the page it lands.
        if let Some(fragment) = whole {
            self.stats.reused = self.stats.reused.saturating_add(1);
            return Outcome::Placed { fragment, rest: None };
        }
        self.stats.fragmented = self.stats.fragmented.saturating_add(1);
        let measure = Space { inline: space.inline, page: None };
        let outcome = layout.fragment(node, &*prepared, &measure, None, self);
        if let Outcome::Placed { fragment, rest: None } = &outcome {
            self.cache.set_whole(id, hash, space.inline, label, fragment);
        }
        outcome
    }

    /// A node no plugin lays out: a box of a fixed height that is never split.
    fn placeholder(&self, node: &Node, space: &Space) -> Outcome {
        let block = self.policy.placeholder;
        if space.page.is_some_and(|page| !page.at_start && block > page.left) {
            return Outcome::BreakBefore;
        }
        let fragment = Fragment {
            node: node.id(),
            size: Size { inline: space.inline, block },
            children: Vec::new(),
            payload: Some(Arc::new(Placeholder)),
            continues: false,
            more: false,
        };
        Outcome::Placed { fragment: Arc::new(fragment), rest: None }
    }
}
