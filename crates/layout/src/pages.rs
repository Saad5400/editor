//! Pages made one after another, and after an edit only the pages the edit can have changed.

use core::fmt;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use ed_model::{Body, Document, NodeId};

use crate::cache::Cache;
use crate::fragment::Fragment;
use crate::layout::{Cx, Labels, Layouts, Model, Outcome, Paged, Policy, Space, Stats};
use crate::resources::Resources;
use crate::token::{Part, Token};
use ed_base::{Au, Size};

/// The sheet and its margins. `start` and `end` are the margins at the two ends of a line.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Geometry {
    pub width: Au,
    pub height: Au,
    pub top: Au,
    pub bottom: Au,
    pub start: Au,
    pub end: Au,
    /// Lines start at the right edge of the sheet.
    pub rtl: bool,
}

impl Geometry {
    /// The room inside the margins.
    pub fn body(&self) -> Size {
        Size {
            inline: self.width.minus(self.start).minus(self.end),
            block: self.height.minus(self.top).minus(self.bottom),
        }
    }
}

/// Where things stand on the pages, asked for many at a time (`Paginator::places`): what
/// `Paginator::caret`, `object` and `frame` answer, without making a page's boxes again for
/// every question about it.
pub struct Places<'a> {
    pages: &'a Paginator,
    boxes: std::collections::BTreeMap<usize, crate::Boxes<'a>>,
}

impl fmt::Debug for Places<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Places").field("pages", &self.boxes.len()).finish_non_exhaustive()
    }
}

impl<'a> Places<'a> {
    /// What `find` says of the first page, among those a node may be on, where it says something.
    fn first<R>(
        &mut self,
        node: NodeId,
        find: impl Fn(&[(&'a Fragment, ed_display::Rect)]) -> Option<R>,
    ) -> Option<(usize, R)> {
        let pages = self.pages;
        pages.pages_of(node).find_map(|number| {
            let page = pages.pages.get(number)?;
            let boxes = self.boxes.entry(number).or_insert_with(|| crate::boxes_of_page(page));
            Some((number, find(boxes)?))
        })
    }

    /// As [`Paginator::caret`].
    pub fn caret(&mut self, at: crate::paint::Hit) -> Option<(usize, ed_display::Rect)> {
        self.first(at.node, |boxes| crate::caret_in(boxes, at))
    }

    /// As [`Paginator::object`].
    pub fn object(&mut self, node: NodeId, offset: u64) -> Option<(usize, ed_display::Rect)> {
        self.pages
            .fixed
            .get(&(node, offset))
            .copied()
            .or_else(|| self.first(node, |boxes| crate::object_in(boxes, node, offset)))
    }

    /// Every box of the object at an offset of a node's text, on the first page it has one on.
    pub fn object_boxes(&mut self, node: NodeId, offset: u64) -> Vec<ed_display::Rect> {
        if let Some((_, rect)) = self.pages.fixed.get(&(node, offset)) {
            return vec![*rect];
        }
        let found = self.first(node, |boxes| {
            let all = crate::paint::objects_in(boxes, node, offset);
            (!all.is_empty()).then_some(all)
        });
        found.map_or_else(Vec::new, |(_, all)| all)
    }

    /// As [`Paginator::frame`].
    pub fn frame(&mut self, node: NodeId) -> Option<(usize, ed_display::Rect)> {
        self.first(node, |boxes| crate::frame_in(boxes, node))
    }

    /// The box of each part of a node, on every page made that holds one, in their order.
    pub fn frames(&mut self, node: NodeId) -> Vec<(usize, ed_display::Rect)> {
        let pages = self.pages;
        pages
            .pages_of(node)
            .filter_map(|number| {
                let page = pages.pages.get(number)?;
                let boxes = self.boxes.entry(number).or_insert_with(|| crate::boxes_of_page(page));
                Some((number, crate::frame_in(boxes, node)?))
            })
            .collect()
    }
}

/// One laid-out page. It depends on the place it starts from and on the content it looked at, and on
/// nothing else.
#[derive(Clone, Debug)]
pub struct Page {
    pub body: Arc<Fragment>,
    // Originals are cached with the laid-out fragment. Destinations are assigned after reflow.
    attached: Vec<crate::SheetObject>,
    pub(crate) pinned: Vec<crate::SheetObject>,
    /// What stands on the page outside the flow: the blocks at its head and its foot.
    pub stood: Vec<crate::layout::Stood>,
    /// What is set at this page's foot and not where it is in the flow: the words of the notes
    /// whose numbers the page shows.
    pub notes: Vec<crate::layout::Stood>,
    /// How many pages the document was taken to have when that was set: it may name their number.
    /// Nought where it must be set again whatever their number.
    stood_for: usize,
    /// The sheet the page is made on: its section's (ADR 0068).
    pub sheet: Geometry,
    /// The block its section starts at; `None` in the document's own section.
    pub section: Option<NodeId>,
    /// The number the page shows, counted from where its section starts them again.
    pub shown: usize,
    /// Where the page starts; `None` at the start of the document.
    pub token_in: Option<Arc<Token>>,
    /// Where the next page starts; `None` on the last page.
    pub token_out: Option<Arc<Token>>,
    /// The first node, counted in reading order, whose content the page depends on.
    first: u64,
    /// The last such node; everything, for the last page.
    examined: u64,
}

impl Page {
    /// The block of the document itself the page's text starts in, and whether an earlier page
    /// holds the start of that block. `None` on a page with no text.
    pub fn first_block(&self) -> Option<(NodeId, bool)> {
        let root = self.body.node;
        let mut first = &self.body;
        while first.node == root {
            first = &first.children.first()?.fragment;
        }
        Some((first.node, first.continues))
    }
}

/// Pages of an earlier version that may still be right from some point on.
struct Tail {
    pages: Vec<Page>,
    /// Pages before this one start before the place layout has reached.
    cursor: usize,
    /// In the counting of the version these pages were made for: nodes from here on are unchanged.
    boundary: u64,
    /// What to add to that counting to get today's.
    shift: i64,
}

fn moved(ordinal: u64, shift: i64) -> u64 {
    if ordinal == u64::MAX { ordinal } else { ordinal.saturating_add_signed(shift) }
}

fn signed(value: u64) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
}

/// Lays a document out into pages and keeps them right as the document changes.
pub struct Paginator {
    layouts: Arc<Layouts>,
    /// The policy in use: the one asked for, or — for a document whose pages end loosely — that
    /// one loosened.
    policy: Policy,
    /// The policy that was asked for.
    asked: Policy,
    /// The sheet for a document that asks for none.
    base: Geometry,
    /// The sheet the pages of the document's own section are made on.
    geometry: Geometry,
    /// The sections in reading order, the document's own first: where each starts, the sheet its
    /// pages are made on, and the number its first page has where it starts them again.
    sections: Vec<SectionAt>,
    /// The blocks the sections after the first start at.
    breaks: BTreeSet<NodeId>,
    /// How many columns the text of a page is set in, and the room between two.
    columns: (usize, Au),
    resources: Resources,
    cache: Cache,
    doc: Option<Document>,
    /// What the nodes of `doc` are labelled with, and what is kept to find the next version's.
    labels: Labels,
    labels_kept: crate::LabelsKept,
    pages: Vec<Page>,
    fixed: BTreeMap<(NodeId, u64), (usize, ed_display::Rect)>,
    tail: Option<Tail>,
    done: bool,
    gave_up: bool,
    stats: Stats,
    /// The blocks set at the foot of pages, in reading order; which nodes they are; and what
    /// they were when the pages were made — who they are and what they hold.
    asides: Vec<crate::Aside>,
    aside_ids: BTreeSet<NodeId>,
    aside_key: Vec<(NodeId, u128)>,
    /// The blocks this view has folded away: they are in the document and on no page.
    folded: BTreeSet<NodeId>,
    /// Room this view keeps after blocks, for what an application shows under them.
    room_after: BTreeMap<NodeId, Au>,
}

/// No blocks set at the foot of pages.
static NO_ASIDE: BTreeSet<NodeId> = BTreeSet::new();

/// The room between a page's text and what is set at its foot, in which a short line is drawn.
pub(crate) const OVER_NOTES: Au = Au::points(5);
/// The room a page's text keeps, whatever is set at its foot.
const TEXT_KEEPS: Au = Au::points(72);

impl fmt::Debug for Paginator {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Paginator")
            .field("pages", &self.pages.len())
            .field("done", &self.done)
            .finish_non_exhaustive()
    }
}

impl Paginator {
    pub fn new(layouts: Arc<Layouts>, policy: Policy, geometry: Geometry) -> Self {
        Self {
            layouts,
            asked: policy.clone(),
            policy,
            base: geometry,
            geometry,
            sections: vec![SectionAt { node: None, ordinal: 0, geometry, first_number: None }],
            breaks: BTreeSet::new(),
            columns: (1, Au::ZERO),
            resources: Resources::default(),
            cache: Cache::default(),
            doc: None,
            labels: Labels::new(),
            labels_kept: crate::LabelsKept::default(),
            pages: Vec::new(),
            fixed: BTreeMap::new(),
            tail: None,
            done: false,
            gave_up: false,
            stats: Stats::default(),
            asides: Vec::new(),
            aside_ids: BTreeSet::new(),
            aside_key: Vec::new(),
            folded: BTreeSet::new(),
            room_after: BTreeMap::new(),
        }
    }

    /// What the nodes of the document last taken are labelled with.
    pub fn labels(&self) -> &Labels {
        &self.labels
    }

    /// The pages made so far; all of them once [`Paginator::is_complete`].
    pub fn pages(&self) -> &[Page] {
        &self.pages
    }

    pub fn is_complete(&self) -> bool {
        self.done
    }

    /// Layout was ended because a node's layout kept asking for more pages than the document can fill.
    /// The pages made are kept; what a broken layout would have added is missing.
    pub fn gave_up(&self) -> bool {
        self.gave_up
    }

    /// Work done since the paginator was made.
    pub fn stats(&self) -> Stats {
        self.stats
    }

    /// The sheet of the document's own section: of every page, where it has no sections.
    pub fn geometry(&self) -> Geometry {
        self.geometry
    }

    /// The sheet a page made is on; the document's own where that page is not made.
    pub fn sheet(&self, page: usize) -> Geometry {
        self.pages.get(page).map_or(self.geometry, |page| page.sheet)
    }

    /// The sections, the document's own first: the block each starts at (`None` for the
    /// document's own), the sheet its pages are on, and the number its first page shows where it
    /// does not go on from the page before.
    pub fn sections(&self) -> impl Iterator<Item = (Option<NodeId>, Geometry, Option<usize>)> + '_ {
        self.sections.iter().map(|section| (section.node, section.geometry, section.first_number))
    }

    /// Change the sheet. Every page is made again; what was worked out per node at a width is kept.
    /// A document that asks for a sheet of its own keeps to it.
    pub fn set_geometry(&mut self, geometry: Geometry) {
        self.base = geometry;
        if self.on_sheet() {
            self.on_sections();
        }
    }

    /// Lay the document out to be read on a small screen, or — with `false` — as it is printed
    /// again. For reading, the sheet is the one that was set and nothing else: the document's own
    /// sheet, the head and the foot of pages and what floats are for print. Every page is made again.
    pub fn set_reading(&mut self, reading: bool) {
        if reading == self.reading() {
            return;
        }
        let resources = self.resources.clone();
        self.resources = if reading {
            resources.with(Arc::new(crate::Reading))
        } else {
            resources.without::<crate::Reading>()
        };
        self.cache.clear();
        self.forget_pages();
        let _ = self.on_sheet();
    }

    /// Leave blocks out of the pages of this view — they take no room and nothing of them is
    /// drawn — in place of those left out before. Nothing in the document changes. The pages
    /// before the first block that is now left out or shown again stay; the others are made
    /// again. What was worked out for the nodes themselves is kept, but for those such a block
    /// stands inside.
    pub fn set_folded(&mut self, folded: BTreeSet<NodeId>) {
        if folded == self.folded {
            return;
        }
        let turned: Vec<NodeId> = folded.symmetric_difference(&self.folded).copied().collect();
        // The first page that looked as far as any of them, by the pages as they still are.
        let first = turned.iter().map(|node| self.pages_of(*node).start).min().unwrap_or(0);
        if let Some(doc) = &self.doc {
            for node in turned {
                let mut above = doc.parent_of(node);
                while let Some(holder) = above {
                    self.cache.forget(holder);
                    above = doc.parent_of(holder);
                }
            }
        }
        self.folded = folded;
        let kept = if self.doc.is_some() { first } else { 0 };
        if kept < self.pages.len() || self.tail.is_some() || !self.done {
            self.pages.truncate(kept);
            self.tail = None;
            self.done = false;
            self.gave_up = false;
        }
    }

    /// The blocks this view leaves out of its pages.
    pub fn folded(&self) -> &BTreeSet<NodeId> {
        &self.folded
    }

    /// Keep room after blocks, in this view alone: what stands after each is that much lower.
    /// The pages from the first that holds a block whose room changed are made again.
    pub fn set_room_after(&mut self, room: BTreeMap<NodeId, Au>) {
        if room == self.room_after {
            return;
        }
        let turned: Vec<NodeId> = room
            .iter()
            .filter(|(node, length)| self.room_after.get(node) != Some(length))
            .map(|(node, _)| *node)
            .chain(self.room_after.keys().filter(|node| !room.contains_key(node)).copied())
            .collect();
        let first = turned.iter().map(|node| self.pages_of(*node).start).min().unwrap_or(0);
        if let Some(doc) = &self.doc {
            for node in turned {
                let mut above = doc.parent_of(node);
                while let Some(holder) = above {
                    self.cache.forget(holder);
                    above = doc.parent_of(holder);
                }
            }
        }
        self.room_after = room;
        let kept = if self.doc.is_some() { first } else { 0 };
        if kept < self.pages.len() || self.tail.is_some() || !self.done {
            self.pages.truncate(kept);
            self.tail = None;
            self.done = false;
            self.gave_up = false;
        }
    }

    /// The room this view keeps after blocks.
    pub fn room_after(&self) -> &BTreeMap<NodeId, Au> {
        &self.room_after
    }

    /// Whether the document is laid out to be read on a small screen.
    pub fn reading(&self) -> bool {
        self.resources.get::<crate::Reading>().is_some()
    }

    /// Put the pages on the sheet the document asks for, or the one set when it asks for none.
    /// `true` where the sections are other than they were, though the document's own sheet is not.
    fn on_sheet(&mut self) -> bool {
        // A document whose pages end loosely is laid out under the policy loosened: nothing made
        // under another is kept.
        let loosely = self.doc.as_ref().is_some_and(|doc| self.layouts.ends_loosely(doc));
        let policy = if loosely { self.asked.clone().loosely() } else { self.asked.clone() };
        if policy != self.policy {
            self.policy = policy;
            self.cache.clear();
            self.forget_pages();
        }
        let (geometry, sections) = match &self.doc {
            // Read on a small screen, the document keeps the side it starts at and nothing else of
            // its sheet, and has no sections.
            Some(doc) if self.reading() => {
                let geometry = Geometry { rtl: self.layouts.geometry(doc, self.base).rtl, ..self.base };
                (geometry, vec![SectionAt { node: None, ordinal: 0, geometry, first_number: None }])
            }
            Some(doc) => {
                let own = self.layouts.geometry(doc, self.base);
                let roomed = |geometry: Geometry, section: Option<NodeId>| {
                    let sheet = crate::layout::Sheet {
                        doc,
                        resources: &self.resources,
                        geometry,
                        number: 1,
                        pages: 1,
                        shown: 1,
                        section,
                        first: true,
                        layouts: &self.layouts,
                        policy: &self.policy,
                        labels: &self.labels,
                    };
                    self.layouts.with_room(&sheet)
                };
                let geometry = roomed(own, None);
                let mut sections = vec![SectionAt { node: None, ordinal: 0, geometry, first_number: None }];
                for said in self.layouts.sections(doc, own) {
                    if said.node == doc.root().id() {
                        if let Some(first) = sections.first_mut() {
                            first.first_number = said.first_number;
                        }
                        continue;
                    }
                    let Some(ordinal) = ordinal_of(doc, said.node) else { continue };
                    let geometry = roomed(said.geometry, Some(said.node));
                    sections.push(SectionAt {
                        node: Some(said.node),
                        ordinal,
                        geometry,
                        first_number: said.first_number,
                    });
                }
                sections.sort_by_key(|section| section.ordinal);
                (geometry, sections)
            }
            None => (
                self.base,
                vec![SectionAt { node: None, ordinal: 0, geometry: self.base, first_number: None }],
            ),
        };
        // Read on a small screen there is one column, as there is one of everything.
        let columns = match &self.doc {
            Some(doc) if !self.reading() => self.layouts.columns(doc),
            _ => (1, Au::ZERO),
        };
        let alike = |a: &[SectionAt], b: &[SectionAt]| {
            a.len() == b.len()
                && a.iter().zip(b).all(|(a, b)| {
                    (a.node, a.geometry, a.first_number) == (b.node, b.geometry, b.first_number)
                })
        };
        let turned = !alike(&sections, &self.sections);
        self.breaks = sections.iter().filter_map(|section| section.node).collect();
        self.sections = sections;
        if geometry != self.geometry || columns != self.columns {
            self.geometry = geometry;
            self.columns = columns;
            self.forget_pages();
            return false;
        }
        turned
    }

    /// The section a page starting at `token` is in, by where it starts: the last that starts no
    /// later. A page whose first block is a section's start is in that section, wherever the
    /// token says it starts (`page`).
    fn section_at(&self, doc: &Document, token: Option<&Token>) -> usize {
        let at = token.map_or(Some(0), |token| resume_ordinal(doc, &self.layouts, token)).unwrap_or(0);
        self.sections.iter().rposition(|section| section.ordinal <= at).unwrap_or(0)
    }

    /// Keep the pages made on the sections as they now are: from the first whose sheet is no longer
    /// that of its section, every page is made again, and none is taken over.
    fn on_sections(&mut self) {
        self.tail = None;
        let fits = |page: &Page| {
            self.sections.iter().any(|section| section.node == page.section && section.geometry == page.sheet)
        };
        let keep = self.pages.iter().position(|page| !fits(page)).unwrap_or(self.pages.len());
        self.pages.truncate(keep);
        self.done = false;
        self.gave_up = false;
    }

    /// Change the policy. Nothing made under the old one is kept.
    pub fn set_policy(&mut self, policy: Policy) {
        if policy != self.asked {
            self.asked = policy;
            if self.on_sheet() {
                self.on_sections();
            }
        }
    }

    /// What layouts read besides the document.
    pub fn resources(&self) -> &Resources {
        &self.resources
    }

    /// Show words in place of stretches of blocks in this view alone, in place of those shown
    /// before. The pages from the first that holds a block whose stand-ins changed are made again.
    pub fn set_stand_ins(&mut self, stand_ins: crate::StandIns) {
        let before = self.resources.get::<crate::StandIns>().cloned().unwrap_or_default();
        if before == stand_ins {
            return;
        }
        let turned: Vec<NodeId> = stand_ins
            .0
            .iter()
            .filter(|(node, list)| before.0.get(node) != Some(list))
            .map(|(node, _)| *node)
            .chain(before.0.keys().filter(|node| !stand_ins.0.contains_key(node)).copied())
            .collect();
        let first = turned.iter().map(|node| self.pages_of(*node).start).min().unwrap_or(0);
        if let Some(doc) = &self.doc {
            for node in &turned {
                let mut above = Some(*node);
                while let Some(holder) = above {
                    self.cache.forget(holder);
                    above = doc.parent_of(holder);
                }
            }
        }
        self.resources = self.resources.clone().with(Arc::new(stand_ins));
        let kept = if self.doc.is_some() { first } else { 0 };
        if kept < self.pages.len() || self.tail.is_some() || !self.done {
            self.pages.truncate(kept);
            self.tail = None;
            self.done = false;
            self.gave_up = false;
        }
    }

    /// Change what layouts read besides the document: fonts and the like. Nothing made before is kept.
    pub fn set_resources(&mut self, resources: Resources) {
        self.resources = resources;
        self.cache.clear();
        self.forget_pages();
        // What stands on every page may need other room in other fonts.
        let _ = self.on_sheet();
    }

    /// Whether a node stands on every page outside the flow: under something that is not shown in it.
    pub fn everywhere(&self, node: NodeId) -> bool {
        let Some(doc) = &self.doc else {
            return false;
        };
        let mut above = Some(node);
        while let Some(id) = above {
            if doc.node(id).is_some_and(|found| self.layouts.hides(&found)) {
                return true;
            }
            above = doc.parent_of(id);
        }
        false
    }

    /// The pages, among those made, that may hold part of a node: found from how far each page looked,
    /// without going through them all.
    pub fn pages_of(&self, node: NodeId) -> core::ops::Range<usize> {
        let Some(doc) = &self.doc else {
            return 0..0;
        };
        // A node inside something that is not a list of blocks is looked for where that thing is.
        // What is under something not shown in the flow — the head, the foot — is on every page.
        if self.everywhere(node) || self.aside_ids.contains(&node) {
            return 0..self.pages.len();
        }
        let mut holder = Some(node);
        let mut ordinal = None;
        while let (None, Some(id)) = (ordinal, holder) {
            ordinal = ordinal_of(doc, id);
            holder = doc.parent_of(id);
        }
        // What the document has and the flow has not stands on every page: the head, the foot.
        let Some(ordinal) = ordinal else {
            return if doc.node(node).is_some() { 0..self.pages.len() } else { 0..0 };
        };
        let from = self.pages.partition_point(|page| page.examined < ordinal);
        let more = self.pages.iter().skip(from).take_while(|page| page.first <= ordinal).count();
        from..from.saturating_add(more)
    }

    /// Everything one page shows: its content, then what stands on every page, such as the lines at
    /// its head and foot. `None` while the page is not made. What stands on every page may name the
    /// number of pages, so it can change while pages are still being made.
    pub fn show(&self, page: usize) -> Option<ed_display::List> {
        let made = self.pages.get(page)?;
        let mut list = crate::paint::paint(made);
        if let Some(doc) = self.doc.as_ref().filter(|_| !self.reading()) {
            let sheet = crate::layout::Sheet {
                doc,
                resources: &self.resources,
                geometry: made.sheet,
                number: page.saturating_add(1),
                pages: self.pages.len(),
                shown: made.shown,
                section: made.section,
                first: page == 0
                    || self
                        .pages
                        .get(page.saturating_sub(1))
                        .is_some_and(|before| before.section != made.section),
                layouts: &self.layouts,
                policy: &self.policy,
                labels: &self.labels,
            };
            self.layouts.furniture(&sheet, &mut list);
        }
        Some(list)
    }

    /// The page a caret in a node's text is on, and where it stands there. `None` while that page is not
    /// made.
    pub fn caret(&self, at: crate::paint::Hit) -> Option<(usize, ed_display::Rect)> {
        self.caret_from(at, 0)
    }

    /// As [`Paginator::caret`], looking first at a page and those after it: for a place that stands on
    /// every page, the page the user is at.
    pub fn caret_from(&self, at: crate::paint::Hit, first: usize) -> Option<(usize, ed_display::Rect)> {
        let on = self.pages_of(at.node);
        let later = on.clone().filter(|number| *number >= first);
        let earlier = on.filter(|number| *number < first);
        later.chain(earlier).find_map(|number| {
            let found = crate::paint::caret(self.pages.get(number)?, at)?;
            Some((number, found))
        })
    }

    /// Many places asked for at once: the boxes of a page are made for the first place asked for
    /// on it and kept for the others.
    pub fn places(&self) -> Places<'_> {
        Places { pages: self, boxes: std::collections::BTreeMap::new() }
    }

    /// The assigned page for an object held outside its paragraph's flow.
    pub fn pinned_page(&self, node: NodeId, offset: u64) -> Option<usize> {
        self.fixed.get(&(node, offset)).map(|(page, _)| *page)
    }

    /// The page the object at an offset of a node's text is on, and its box there. `None` if no object
    /// is there, or while that page is not made.
    pub fn object(&self, node: NodeId, offset: u64) -> Option<(usize, ed_display::Rect)> {
        if let Some(placed) = self.fixed.get(&(node, offset)) {
            return Some(*placed);
        }
        self.pages_of(node).find_map(|number| {
            let found = crate::paint::object(self.pages.get(number)?, node, offset)?;
            Some((number, found))
        })
    }

    /// The first page a node has a part on, and the box that part takes there. `None` while that page
    /// is not made.
    pub fn frame(&self, node: NodeId) -> Option<(usize, ed_display::Rect)> {
        self.pages_of(node).find_map(|number| {
            let found = crate::paint::frame(self.pages.get(number)?, node)?;
            Some((number, found))
        })
    }

    fn forget_pages(&mut self) {
        self.pages.clear();
        self.tail = None;
        self.done = false;
        self.gave_up = false;
    }

    /// Take a new version of the document. Pages that cannot have changed stay; call [`Paginator::run`]
    /// for the others.
    pub fn update(&mut self, doc: &Document) {
        // A label that is no longer what a page shows: the first page any such node is on, by the pages
        // and the document as they still are.
        let labels = self.layouts.labels_from(doc, &mut self.labels_kept);
        let relabelled = if labels == self.labels {
            None
        } else {
            let differs = |(node, label): (&NodeId, &Arc<str>), other: &Labels| {
                (other.get(node) != Some(label)).then_some(*node)
            };
            let gone = self.labels.iter().filter_map(|entry| differs(entry, &labels));
            let come = labels.iter().filter_map(|entry| differs(entry, &self.labels));
            // A node the old document did not have is in the stretch that changed anyway.
            let known = |node: &NodeId| self.doc.as_ref().is_some_and(|old| old.node(*node).is_some());
            gone.chain(come).filter(known).map(|node| self.pages_of(node).start).min()
        };
        self.labels = labels;
        let old = self.doc.replace(doc.clone());
        // What is set at the foot of pages: where it is other blocks, or the blocks hold other
        // words, any page may be other than it was, and all are made again.
        self.asides = self.layouts.asides(doc);
        let nodes = || self.asides.iter().flat_map(|aside| &aside.nodes);
        let key: Vec<(NodeId, u128)> = nodes().map(|node| (node.id(), node.content_hash())).collect();
        self.aside_ids = nodes().map(|node| node.id()).collect();
        let turned = key != self.aside_key;
        self.aside_key = key;
        // On a new sheet no page is kept, and there is nothing left for the change to drop.
        let sections = self.on_sheet();
        let Some(old) = old else {
            self.forget_pages();
            return;
        };
        self.changed(doc, &old);
        if sections {
            self.on_sections();
        }
        if turned {
            self.forget_pages();
            return;
        }
        // What stands on every page outside the flow changed without the flow changing: it is laid
        // again on the pages that are kept.
        let outside = |doc: &Document| -> Vec<*const ed_model::Node> {
            let Body::Blocks(children) = doc.root().body() else {
                return Vec::new();
            };
            let parts = children.iter().map(ed_model::Child::node).filter(|part| self.layouts.hides(part));
            parts.map(Arc::as_ptr).collect()
        };
        // So it is when the document says something else of itself as a whole — the line at the
        // head of its pages, say. Both are found when the pages are next finished.
        let said = |doc: &Document| -> Vec<(ed_model::AttrKey, Option<ed_model::AttrValue>)> {
            doc.root().attrs().map(|(key, value, _)| (key, value.cloned())).collect()
        };
        if outside(doc) != outside(&old) || said(doc) != said(&old) {
            for page in &mut self.pages {
                page.stood_for = 0;
            }
            if let Some(tail) = &mut self.tail {
                for page in &mut tail.pages {
                    page.stood_for = 0;
                }
            }
            // The pages that are kept show it at once; the others when they are made or taken over.
            self.restand(doc);
        }
        // From there on every page is made again; what the nodes are inside has not changed and is kept.
        if let Some(first) = relabelled {
            self.pages.truncate(first);
            self.tail = None;
        }
    }

    /// Keep the pages a change from `old` to `doc` cannot have touched.
    fn changed(&mut self, doc: &Document, old: &Document) {
        let Some(changed) = doc.changed_since(old) else {
            return;
        };
        // A page that looked no further than the nodes before the change is still right.
        let keep = self.pages.partition_point(|page| page.examined < changed.from);
        let dropped = self.pages.split_off(keep);
        let shift = signed(changed.new_to).saturating_sub(signed(changed.old_to));
        match &mut self.tail {
            Some(tail) => {
                let still = signed(changed.old_to).saturating_sub(tail.shift).max(0);
                tail.boundary = tail.boundary.max(u64::try_from(still).unwrap_or(0));
                tail.shift = tail.shift.saturating_add(shift);
                tail.cursor = 0;
            }
            None if self.done => {
                self.tail = Some(Tail { pages: dropped, cursor: 0, boundary: changed.old_to, shift });
            }
            None => {}
        }
        self.done = false;
        self.gave_up = false;
    }

    /// Make up to `budget` more pages. `true` once every page is made.
    pub fn run(&mut self, budget: usize) -> bool {
        let Some(doc) = self.doc.clone() else {
            return false;
        };
        if !self.done && !self.fixed.is_empty() {
            self.fixed.clear();
            for page in &mut self.pages {
                page.pinned.clear();
            }
        }
        let mut budget = budget;
        while !self.done && budget > 0 {
            let token_in = match self.pages.last() {
                None => None,
                Some(last) => match &last.token_out {
                    None => {
                        self.finish(&doc);
                        break;
                    }
                    Some(token) => Some(Arc::clone(token)),
                },
            };
            if let Some(token) = &token_in
                && self.adopt(&doc, token)
            {
                self.finish(&doc);
                break;
            }
            let mut page = self.page(&doc, token_in);
            let number = self.pages.len().saturating_add(1);
            page.shown = self.shown_after(self.pages.last(), &page);
            page.stood = self.stood_on(&doc, number, number, &page);
            page.stood_for = number;
            self.stats.stood = self.stats.stood.saturating_add(1);
            // Every page takes at least one node or one character with it, so a document cannot fill more
            // pages than it has of those. A layout that goes on regardless is cut off.
            let content = doc.root().summary();
            let most = content
                .visible_nodes
                .saturating_add(content.visible_chars)
                .saturating_mul(2)
                .saturating_add(16);
            let made = u64::try_from(self.pages.len()).unwrap_or(u64::MAX);
            let stuck = page.token_out.is_some() && (page.token_out == page.token_in || made >= most);
            self.gave_up |= stuck;
            let last = page.token_out.is_none() || stuck;
            self.pages.push(page);
            budget = budget.saturating_sub(1);
            if last {
                self.finish(&doc);
            }
        }
        self.done
    }

    /// The number a page shows after the page before it.
    fn shown_after(&self, before: Option<&Page>, page: &Page) -> usize {
        let starts = before.is_none_or(|before| before.section != page.section);
        let restart = self.sections.iter().find(|section| section.node == page.section);
        let again = restart.and_then(|section| section.first_number).filter(|_| starts);
        again.unwrap_or_else(|| before.map_or(1, |before| before.shown.saturating_add(1)))
    }

    /// What stands outside the flow on the page of a number, when there are `pages` of them.
    fn stood_on(
        &self,
        doc: &Document,
        number: usize,
        pages: usize,
        page: &Page,
    ) -> Vec<crate::layout::Stood> {
        if self.reading() {
            return Vec::new();
        }
        let sheet = crate::layout::Sheet {
            doc,
            resources: &self.resources,
            geometry: page.sheet,
            number,
            pages,
            shown: page.shown,
            section: page.section,
            first: number <= 1
                || self
                    .pages
                    .get(number.saturating_sub(2))
                    .is_some_and(|before| before.section != page.section),
            layouts: &self.layouts,
            policy: &self.policy,
            labels: &self.labels,
        };
        self.layouts.stood(&sheet)
    }

    /// Set again what stands outside the flow on every page where it was set for another number of
    /// pages than there are, or must be set again whatever their number. A page that was kept as it
    /// was, in a document that has as many pages as before, is left as it is: a letter typed into
    /// a long document does not set the head of every page again.
    fn restand(&mut self, doc: &Document) {
        let pages = self.pages.len();
        let mut before: Option<usize> = None;
        for number in 0..pages {
            let Some(page) = self.pages.get(number) else { break };
            let shown = self.shown_after(before.and_then(|at| self.pages.get(at)), page);
            before = Some(number);
            if page.stood_for == pages && page.shown == shown {
                continue;
            }
            let mut page = page.clone();
            page.shown = shown;
            let stood = self.stood_on(doc, number.saturating_add(1), pages, &page);
            self.stats.stood = self.stats.stood.saturating_add(1);
            if let Some(made) = self.pages.get_mut(number) {
                made.stood = stood;
                made.stood_for = pages;
                made.shown = shown;
            }
        }
    }

    fn place_sheet_objects(&mut self) {
        self.fixed.clear();
        let mut objects = Vec::new();
        for (source, page) in self.pages.iter_mut().enumerate() {
            page.pinned.clear();
            objects.extend(page.attached.iter().cloned().map(|object| (source, object)));
        }
        for (source, object) in objects {
            // If pages were removed, keep the object visible on its anchor's page.
            let index = if object.index < self.pages.len() { object.index } else { source };
            if let Some(page) = self.pages.get_mut(index) {
                self.fixed.insert((object.node, object.offset), (index, object.rect));
                page.pinned.push(object);
            }
        }
    }

    fn finish(&mut self, doc: &Document) {
        self.done = true;
        self.tail = None;
        // What stands on every page may name the number of pages: now it is known.
        self.restand(doc);
        self.place_sheet_objects();
        let shown = usize::try_from(doc.root().summary().visible_nodes).unwrap_or(usize::MAX);
        if self.cache.len() > shown.saturating_mul(2).saturating_add(64) {
            self.cache.sweep(doc);
        }
    }

    /// If an old page started exactly where the next page must start, and everything from there on is
    /// unchanged, the old pages from there on are the new ones.
    fn adopt(&mut self, doc: &Document, token: &Arc<Token>) -> bool {
        let Some(tail) = &mut self.tail else {
            return false;
        };
        let Some(now) = resume_ordinal(doc, &self.layouts, token) else {
            return false;
        };
        // Old pages are in reading order, and so are the places layout reaches: never look back.
        let starts = |page: &Page| moved(page.first, tail.shift);
        while tail.pages.get(tail.cursor).is_some_and(|page| starts(page) < now) {
            tail.cursor = tail.cursor.saturating_add(1);
        }
        let here =
            tail.pages.iter().enumerate().skip(tail.cursor).take_while(|(_, page)| starts(page) == now);
        let found =
            here.filter(|(_, page)| page.token_in.as_ref() == Some(token)).map(|(index, _)| index).next();
        let Some(index) = found else {
            return false;
        };
        let first = tail.pages.get(index).map_or(0, |page| page.first);
        // The old page starts where the new one must, counted in the old version: it lies after the change
        // in both versions or in neither.
        if first < tail.boundary {
            return false;
        }
        let shift = tail.shift;
        for mut page in tail.pages.drain(index..) {
            page.first = moved(page.first, shift);
            page.examined = moved(page.examined, shift);
            self.pages.push(page);
        }
        true
    }

    /// How many columns a page's text is set in, how wide each is, and the room between two.
    fn column_plan(&self, body: Size) -> (usize, Au, Au) {
        // Each column is as wide as what the room between them leaves, shared; one that would be
        // narrower than an inch is not made, and the page has as many as fit.
        let (asked, gap) = self.columns;
        let narrowest = i64::from(Au::points(72).0);
        let fits = |count: usize| {
            let count = i64::try_from(count).unwrap_or(1).max(1);
            let rooms = i64::from(gap.0).saturating_mul(count.saturating_sub(1));
            i64::from(body.inline.0).saturating_sub(rooms).div_euclid(count)
        };
        let count = (1..=asked).rev().find(|count| *count == 1 || fits(*count) >= narrowest).unwrap_or(1);
        let wide = Au(i32::try_from(fits(count)).unwrap_or(body.inline.0));
        (count, wide, gap)
    }

    /// The page that starts at `token_in`, on its section's sheet.
    fn page(&mut self, doc: &Document, token_in: Option<Arc<Token>>) -> Page {
        let guess = self.section_at(doc, token_in.as_deref());
        let page = self.page_on(doc, token_in.clone(), guess);
        // A page whose first block starts a section other than the guess — after blocks folded
        // away or not shown — is that section's.
        let first = page.first_block().map(|(node, _)| node);
        let starts = self.sections.iter().position(|section| section.node.is_some() && section.node == first);
        match starts {
            Some(index) if index != guess => self.page_on(doc, token_in, index),
            _ => page,
        }
    }

    fn page_on(&mut self, doc: &Document, token_in: Option<Arc<Token>>, section: usize) -> Page {
        let (geometry, section) = self.sections.get(section).map_or((self.geometry, None), SectionAt::sheet);
        let body = geometry.body();
        let (count, wide, gap) = self.column_plan(body);
        let space_of = |left: Au| Space {
            inline: if count == 1 { body.inline } else { wide },
            page: Some(Paged { full: body.block, left, at_start: true }),
        };
        // Read on a small screen, nothing is set at a page's foot: there are no pages.
        let aside =
            if self.resources.get::<crate::Reading>().is_some() { &NO_ASIDE } else { &self.aside_ids };
        let first = token_in.as_ref().map_or(Some(1), |token| resume_ordinal(doc, &self.layouts, token));
        let mut cx = Cx {
            doc,
            policy: &self.policy,
            resources: &self.resources,
            labels: &self.labels,
            layouts: &self.layouts,
            cache: &mut self.cache,
            stats: &mut self.stats,
            examined: 0,
            intruding: Vec::new(),
            aside,
            folded: &self.folded,
            room_after: &self.room_after,
            breaks: &self.breaks,
        };
        let root = doc.root();
        // The root lays its children one under another unless a plugin says otherwise.
        let lay = |cx: &mut Cx<'_>, from: Option<&Token>, space: &Space| match cx.layouts.get(root.kind()) {
            Some(_) => cx.node(root, space, from, Some(0)),
            None => crate::flow::run(cx, root, crate::Flow::default(), space, from, Some(0)),
        };
        // One column after another, each going on where the one before stopped, side by side from
        // the side the text starts at; each as tall as `left` at most.
        let columns = |cx: &mut Cx<'_>, left: Au| {
            let space = space_of(left);
            let mut set: Vec<Arc<Fragment>> = Vec::new();
            let mut token_out = token_in.clone();
            for column in 0..count {
                let from = if column == 0 { token_in.clone() } else { token_out.clone() };
                match lay(cx, from.as_deref(), &space) {
                    Outcome::Placed { fragment, rest } => {
                        set.push(fragment);
                        token_out = rest.map(|rest| rest.token);
                    }
                    Outcome::BreakBefore => {
                        token_out = if column == 0 { None } else { token_out };
                        break;
                    }
                }
                if token_out.is_none() {
                    break;
                }
            }
            (set, token_out)
        };
        let (mut set, mut token_out) = columns(&mut cx, body.block);
        // What is set at the foot of this page: the blocks whose place in the text the page
        // shows, laid out as wide as the page's text, one under another.
        let asides = if aside.is_empty() { &[][..] } else { &self.asides[..] };
        let at_foot = |cx: &mut Cx<'_>, set: &[Arc<Fragment>]| -> (Vec<Arc<Fragment>>, Au) {
            let shown = |at: (NodeId, u64)| {
                set.iter().any(|column| {
                    let boxes = crate::paint::boxes_of(column, Au::ZERO, Au::ZERO, geometry.rtl);
                    crate::paint::object_in(&boxes, at.0, at.1).is_some()
                })
            };
            let whole = Space { inline: body.inline, page: None };
            let mut laid = Vec::new();
            for node in asides.iter().filter(|aside| shown(aside.at)).flat_map(|aside| &aside.nodes) {
                if let Outcome::Placed { fragment, .. } = cx.node(node, &whole, None, None) {
                    laid.push(fragment);
                }
            }
            let tall = laid.iter().fold(Au::ZERO, |all, fragment| all.plus(fragment.size.block));
            (laid, tall)
        };
        let (mut laid, mut tall) = at_foot(&mut cx, &set);
        if !laid.is_empty() {
            // The text gives way to them — as far as it keeps some room of its own — and the page
            // is made again that much shorter; what is then no longer on it goes with its text.
            let kept = tall.plus(OVER_NOTES.times(2)).min(body.block.minus(TEXT_KEEPS)).max(Au::ZERO);
            (set, token_out) = columns(&mut cx, body.block.minus(kept));
            (laid, tall) = at_foot(&mut cx, &set);
        }
        let left = if geometry.rtl { geometry.end } else { geometry.start };
        let notes = stacked(laid, left, geometry.top.plus(body.block).minus(tall));
        let examined = cx.examined;
        self.stats.pages = self.stats.pages.saturating_add(1);
        let body =
            composed(set, (count, wide, gap), body, root.id(), (token_in.is_some(), token_out.is_some()));
        let examined = if token_out.is_none() { u64::MAX } else { examined };
        Page {
            attached: sheet_objects(&body),
            pinned: Vec::new(),
            body,
            stood: Vec::new(),
            notes,
            stood_for: 0,
            sheet: geometry,
            section,
            shown: 0,
            token_in,
            token_out,
            first: first.unwrap_or(0),
            examined,
        }
    }
}

fn sheet_objects(body: &Fragment) -> Vec<crate::SheetObject> {
    let mut objects = Vec::new();
    let mut stack = vec![body];
    while let Some(fragment) = stack.pop() {
        if let Some(payload) = &fragment.payload {
            payload.sheet_objects(fragment.node, &mut objects);
        }
        stack.extend(fragment.children.iter().rev().map(|child| child.fragment.as_ref()));
    }
    objects
}

fn empty(node: NodeId, size: Size) -> Arc<Fragment> {
    let size = Size { inline: size.inline, block: Au::ZERO };
    Arc::new(Fragment { node, size, children: Vec::new(), payload: None, continues: false, more: false })
}

/// Where a section starts, counted in reading order, and what its pages are made on.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct SectionAt {
    node: Option<NodeId>,
    ordinal: u64,
    geometry: Geometry,
    first_number: Option<usize>,
}

impl SectionAt {
    fn sheet(&self) -> (Geometry, Option<NodeId>) {
        (self.geometry, self.node)
    }
}

/// Fragments one under another from `top`, each with its left edge at `left`.
fn stacked(laid: Vec<Arc<Fragment>>, left: Au, top: Au) -> Vec<crate::layout::Stood> {
    let mut down = top;
    let place = |fragment: Arc<Fragment>| {
        let y = down;
        down = down.plus(fragment.size.block);
        crate::layout::Stood { fragment, x: left, y }
    };
    laid.into_iter().map(place).collect()
}

/// The columns of a page as one fragment: side by side from the side the text starts at.
/// `ends`: whether an earlier page holds what is before, and a later one what is after.
fn composed(
    mut set: Vec<Arc<Fragment>>,
    (count, wide, gap): (usize, Au, Au),
    body: Size,
    root: NodeId,
    (continues, more): (bool, bool),
) -> Arc<Fragment> {
    match (count, set.len()) {
        (_, 0) => empty(root, body),
        (1, _) => set.swap_remove(0),
        _ => {
            let tallest = set.iter().map(|column| column.size.block).max().unwrap_or(Au::ZERO);
            let step = wide.plus(gap);
            let children = set
                .into_iter()
                .enumerate()
                .map(|(at, fragment)| crate::Placed {
                    inline: Au(step.0.saturating_mul(i32::try_from(at).unwrap_or(0))),
                    block: Au::ZERO,
                    fragment,
                })
                .collect();
            Arc::new(Fragment {
                node: root,
                size: Size { inline: body.inline, block: tallest },
                children,
                payload: None,
                continues,
                more,
            })
        }
    }
}

/// A node's count in reading order among shown nodes, the root being 0.
fn ordinal_of(doc: &Document, id: NodeId) -> Option<u64> {
    let mut total = 0u64;
    let mut current = id;
    while let Some((parent, index)) = doc.index_in_parent(current) {
        let holder = doc.node(parent)?;
        let Body::Blocks(children) = holder.body() else {
            return None;
        };
        total = total.saturating_add(1).saturating_add(children.summary_before(index).visible_nodes);
        current = parent;
    }
    (current == doc.root().id()).then_some(total)
}

/// The first node whose content a page starting at `token` depends on: the node the token stops inside,
/// or the one after the last node it finished.
fn resume_ordinal(doc: &Document, layouts: &Layouts, token: &Token) -> Option<u64> {
    let mut token = token;
    loop {
        let node = doc.node(token.node)?;
        let is_flow = match layouts.get(node.kind()) {
            Some(Model::Flow(_)) => true,
            Some(Model::Block(_)) => false,
            None => token.node == doc.root().id(),
        };
        if !is_flow {
            return ordinal_of(doc, token.node);
        }
        if let Some(Part::At(inner)) = token.parts.first() {
            token = inner;
            continue;
        }
        return match token.after {
            None => ordinal_of(doc, token.node).map(|own| own.saturating_add(1)),
            Some(after) => {
                let size = doc.node(after)?.summary().visible_nodes;
                ordinal_of(doc, after).map(|at| at.saturating_add(size))
            }
        };
    }
}
