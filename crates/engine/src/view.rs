//! What a user looks at and points into: the editor's document on pages, a caret moved by clicks and keys,
//! and the marks of caret and selection to draw over a page.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use ed_api::display::{Color, Item, List, Rect};
use ed_api::{Args, CommandError, Name, Selection, text_nodes, text_nodes_around};
use ed_base::{Affinity, Au};
use ed_layout::{Hit, Paginator, Step, Stepped};
use ed_model::{Anchor, AttrKey, AttrValue, Document, KindId, NodeId, PropKey, Props, Side};

use crate::editor::{Editor, Ran};

/// A move of the caret.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Motion {
    /// Within the text, as its own direction decides.
    Text(Step),
    /// One line up or down, keeping to the place across the page the caret set out from.
    Up,
    Down,
    DocStart,
    DocEnd,
    /// To the same place on the page before or after.
    PageUp,
    PageDown,
    /// To the start of the caret's block, or from there to the start of the one before; to the
    /// start of the block after.
    BlockUp,
    BlockDown,
}

/// What a click picks besides a place.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pick {
    /// The word under the click, without the white space after it.
    Word,
    /// The whole block of text under the click.
    Block,
    /// From the word picked last to the word under the pointer, both whole: what is picked
    /// grows word by word while the mouse is held after a second click.
    More,
}

/// How the caret's place or the picked text looks, for whatever shows it to the user.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Look {
    /// Properties all of the picked text has with one value; with nothing picked, those the next text
    /// typed would get.
    pub props: BTreeMap<PropKey, AttrValue>,
    /// Properties only some of the picked text has, or has with different values.
    pub mixed: BTreeSet<PropKey>,
    /// The kind of the block the moving end is in, and its attributes.
    pub kind: Option<KindId>,
    pub attrs: BTreeMap<AttrKey, AttrValue>,
    /// How the text is seen, its block's look and its own together: bold, italic, underlined,
    /// struck through; `None` where some of it is and some is not.
    pub shown: [Option<bool>; 4],
}

/// What to draw with a page besides its content: `behind` under the text, `front` over it.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Overlay {
    pub behind: List,
    pub front: List,
}

/// The colour laid behind picked text.
pub const PICKED: Color = Color(0x3390_FF55);
/// How wide a caret is drawn.
pub const CARET: Au = Au::points(1);
/// How wide the stroke of a mark that is only a place is drawn.
const STROKE: Au = Au::points(2);
/// How thick the line through struck text is.
const STRIKE: Au = Au::points(1);

/// What is laid over the part of a fold that stays shown — a folded clause's title — to set it
/// fainter than the text around it: the white of the sheet, most of the way solid.
pub const FAINT: Color = Color(0xFFFF_FF99);

/// How much of an other's colour shows behind the text they picked: an alpha of 255.
const OTHERS_PICK: u32 = 0x40;

/// Where someone else writing the same document is: their caret or what they picked, and the colour
/// they are shown in. Held by ids, so it stays put while everyone edits.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Other {
    pub selection: Selection,
    pub color: Color,
}

/// A stretch of text the application wants seen — what a note is about, what a search found — laid
/// over in a colour. Held by ids, so it stays on its text while everyone edits; it is no part of the
/// document.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Marked {
    pub from: Anchor,
    pub to: Anchor,
    pub color: Color,
    /// A line in the colour, solid, is drawn through the stretch: text that would be taken out.
    pub struck: bool,
    /// Nothing is laid over the stretch: a line in the colour, solid, is drawn under it — a
    /// word that is not spelt as any the dictionary knows.
    pub under: bool,
}

/// The group what a search found is marked as.
const FOUND: &str = "found by a search";

#[derive(Debug)]
pub struct View {
    editor: Editor,
    pages: Paginator,
    /// Where across the page a run of moves up and down set out from.
    goal: Option<Au>,
    /// The others, each under a number of the caller's choosing.
    others: BTreeMap<u64, Other>,
    /// What the application wants seen, in groups it names.
    marked: BTreeMap<Arc<str>, Vec<Marked>>,
    /// The page the user last clicked on: where a caret in what stands on every page — the head, the
    /// foot — is shown.
    at_page: usize,
    /// What the last search found, first to last: held by ids, so each stays on its words.
    found: Vec<(Anchor, Anchor)>,
    /// The word a second click picked last, from its start to its end: what a mouse still held
    /// picks more words from.
    kept_word: Option<(Hit, Hit)>,
    /// No caret is drawn: the document is only read here. What is picked still shows.
    caretless: bool,
    /// What this view has folded away: in the document, on none of these pages.
    folds: crate::fold::Folds,
}

/// The place an anchor stands at. An anchor that holds on to the character before it is on that
/// character's line.
fn place(doc: &Document, anchor: &Anchor) -> Option<Hit> {
    let at = doc.anchor_offset(anchor)?;
    let affinity = match anchor {
        Anchor::Elem(_, Side::After) => Affinity::Before,
        Anchor::Elem(_, Side::Before) | Anchor::Start(_) => Affinity::After,
    };
    Some(Hit { node: at.container, offset: at.offset, affinity })
}

fn anchor(doc: &Document, at: Hit) -> Option<Anchor> {
    let side = if at.affinity == Affinity::Before { Side::After } else { Side::Before };
    doc.anchor_at(at.node, at.offset, side)
}

impl View {
    pub fn new(editor: Editor, mut pages: Paginator) -> Self {
        pages.update(editor.view());
        Self {
            editor,
            pages,
            goal: None,
            others: BTreeMap::new(),
            caretless: false,
            marked: BTreeMap::new(),
            at_page: 0,
            found: Vec::new(),
            kept_word: None,
            folds: crate::fold::Folds::default(),
        }
    }

    pub fn editor(&self) -> &Editor {
        &self.editor
    }

    pub fn pages(&self) -> &Paginator {
        &self.pages
    }

    /// Change the editor by something that is not the user's own writing — what arrives from the
    /// server, a setting; the pages follow. What is folded stays folded, with whatever came into
    /// it. A caret whose block came into a fold stays with its block, unseen, until the user
    /// moves it or writes.
    pub fn edit<R>(&mut self, change: impl FnOnce(&mut Editor) -> R) -> R {
        let result = change(&mut self.editor);
        self.follow(false);
        result
    }

    /// Change the editor by something the user of this view does — a command, a step taken back;
    /// the pages follow. Nobody changes what they cannot see: a fold whose blocks the change
    /// touched, took away or added to is opened, and so is one the caret ends up inside. A
    /// command that changes nothing and only picks leaves the folds as they are.
    pub fn write<R>(&mut self, change: impl FnOnce(&mut Editor) -> R) -> R {
        let before = Arc::clone(self.editor.view().root());
        let result = change(&mut self.editor);
        self.follow(true);
        if !Arc::ptr_eq(&before, self.editor.view().root()) {
            self.open_at_ends();
        }
        result
    }

    /// After any change: the folds are read from the document again, and the pages take the
    /// document and what is left out of them.
    fn follow(&mut self, own: bool) {
        let doc = self.editor.view();
        self.folds.follow(self.editor.registry(), doc, own);
        self.pages.update(doc);
        self.pages.set_folded(self.folds.blocks());
        self.goal = None;
    }

    /// Fold what a name means to a plugin — a clause, down to its title — or show it whole again.
    /// It is this view's alone: nothing in the document changes and nobody else is told. A caret
    /// inside goes to the nearest text before it that is shown. `false` where nothing changed:
    /// it stood so already, or nothing of that name can be folded.
    pub fn fold(&mut self, name: &str, folded: bool) -> bool {
        self.fold_as(name, folded, false)
    }

    /// As `fold`; with `whole` the fold leaves out what a fold otherwise keeps shown — a clause's
    /// title — too: the whole of it takes no room on this view's pages.
    pub fn fold_as(&mut self, name: &str, folded: bool, whole: bool) -> bool {
        let changed = self.folds.set_as(self.editor.registry(), self.editor.view(), name, folded, whole);
        if changed {
            self.pages.set_folded(self.folds.blocks());
            self.goal = None;
            self.surface();
        }
        changed
    }

    /// Keep room after a block in this view alone — what an application shows under it stands
    /// there — or, with nothing, none. Nothing in the document changes and nobody else is told.
    /// `false` where it was so already, or the node is no block of the document.
    pub fn keep_room_after(&mut self, node: NodeId, room: Option<Au>) -> bool {
        if self.editor.view().node(node).is_none() && room.is_some() {
            return false;
        }
        let mut kept = self.pages.room_after().clone();
        let before = kept.clone();
        match room.filter(|room| room.0 > 0) {
            Some(room) => kept.insert(node, room),
            None => kept.remove(&node),
        };
        if kept == before {
            return false;
        }
        self.pages.set_room_after(kept);
        true
    }

    /// The room this view keeps after blocks.
    pub fn rooms_after(&self) -> Vec<(NodeId, Au)> {
        self.pages.room_after().iter().map(|(node, room)| (*node, *room)).collect()
    }

    /// The names of what this view has folded whole, title and all.
    pub fn folded_whole(&self) -> Vec<Arc<str>> {
        self.folds.wholly().cloned().collect()
    }

    /// The names of what this view has folded.
    pub fn folded(&self) -> Vec<Arc<str>> {
        self.folds.names().cloned().collect()
    }

    /// Whether a block is left off this view's pages by a fold.
    pub fn folds_away(&self, node: NodeId) -> bool {
        self.folds.hides(self.editor.view(), node)
    }

    /// Of some blocks of text, those this view shows.
    fn shown(&self, nodes: Vec<NodeId>) -> Vec<NodeId> {
        let doc = self.editor.view();
        nodes.into_iter().filter(|node| !self.folds.hides(doc, *node)).collect()
    }

    /// The nearest place that is shown to a place in a fold: the end of the text before it, or
    /// else the start of the text after it. `None` for a place that is shown, or with no text shown.
    fn outside(&self, at: Hit) -> Option<Hit> {
        let doc = self.editor.view();
        if !self.folds.hides(doc, at.node) {
            return None;
        }
        let all = text_nodes_around(doc, at.node);
        let here = all.iter().position(|node| *node == at.node)?;
        let (before, after) = all.split_at_checked(here)?;
        let open = |node: &&NodeId| !self.folds.hides(doc, **node);
        if let Some(node) = before.iter().rev().find(open) {
            return Some(Hit { node: *node, offset: doc.text_len(*node)?, affinity: Affinity::Before });
        }
        let node = after.iter().find(open)?;
        Some(Hit { node: *node, offset: 0, affinity: Affinity::After })
    }

    /// Take the ends of what is picked out of the folds: each end that stands in one goes to the
    /// nearest place that is shown.
    fn surface(&mut self) {
        let (Some(picked), Some(head), Some(kept)) = (self.editor.selection(), self.head(), self.anchor())
        else {
            return;
        };
        let doc = self.editor.view();
        let moved = |at: Hit| self.outside(at).and_then(|to| anchor(doc, to));
        let (head, kept) = (moved(head), moved(kept));
        if head.is_some() || kept.is_some() {
            let anchor = kept.unwrap_or(picked.anchor);
            self.editor.select(Some(Selection { anchor, head: head.unwrap_or(picked.head) }));
        }
    }

    /// Open the folds an end of what is picked stands in: what the user is at is shown.
    fn open_at_ends(&mut self) {
        let mut opened = false;
        for end in [self.head(), self.anchor()].into_iter().flatten() {
            opened |= self.folds.open_over(self.editor.registry(), self.editor.view(), end.node);
        }
        if opened {
            self.pages.set_folded(self.folds.blocks());
        }
    }

    /// Change the sheet, the policy or the resources.
    pub fn set_up(&mut self, change: impl FnOnce(&mut Paginator)) {
        change(&mut self.pages);
    }

    pub fn run(&mut self, name: &Name, args: &Args) -> Result<Ran, CommandError> {
        self.write(|editor| editor.run(name, args))
    }

    /// Make up to `budget` more pages. `true` once every page is made.
    pub fn layout(&mut self, budget: usize) -> bool {
        self.pages.run(budget)
    }

    /// The moving end of the selection.
    pub fn head(&self) -> Option<Hit> {
        place(self.editor.view(), &self.editor.selection()?.head)
    }

    /// The end of the selection that stays.
    pub fn anchor(&self) -> Option<Hit> {
        place(self.editor.view(), &self.editor.selection()?.anchor)
    }

    fn select(&mut self, head: Hit, extend: bool) -> bool {
        let Some(head) = anchor(self.editor.view(), head) else {
            return false;
        };
        let kept = self.editor.selection().filter(|_| extend).map_or(head, |old| old.anchor);
        self.editor.select(Some(Selection { anchor: kept, head }));
        true
    }

    /// A click on a page: the caret goes to the nearest text, or the selection reaches to it.
    pub fn click(&mut self, page: usize, x: Au, y: Au, extend: bool) -> bool {
        let geometry = self.pages.geometry();
        let found = self.pages.pages().get(page).and_then(|page| ed_layout::hit(page, &geometry, x, y));
        self.goal = None;
        self.at_page = page;
        found.is_some_and(|at| self.select(at, extend))
    }

    /// The page a place is on and its box there, making pages until it is found.
    fn caret(&mut self, at: Hit) -> Option<(usize, Rect)> {
        // A place that stands on every page — in the head, the foot — is shown on the page the user is
        // at: that page is made first, or the caret would be found on an earlier one.
        while self.pages.pages().len() <= self.at_page && self.pages.everywhere(at.node) {
            if self.pages.run(1) {
                break;
            }
        }
        loop {
            if let Some(found) = self.pages.caret_from(at, self.at_page) {
                return Some(found);
            }
            if self.pages.run(1) && self.pages.caret_from(at, self.at_page).is_none() {
                return None;
            }
        }
    }

    fn order(&self, a: Hit, b: Hit) -> core::cmp::Ordering {
        let doc = self.editor.view();
        let of = |at: Hit| anchor(doc, at).and_then(|anchor| doc.position(&anchor));
        of(a).cmp(&of(b)).then(a.offset.cmp(&b.offset))
    }

    fn in_text(&mut self, head: Hit, step: Step) -> Option<Hit> {
        let (page, _) = self.caret(head)?;
        let geometry = self.pages.geometry();
        let stepped = ed_layout::step(self.pages.pages().get(page)?, &geometry, head, step)?;
        let doc = self.editor.view();
        // From block to block over what is folded away, as over what is not shown at all.
        let beside = |forward: bool| {
            let all = self.shown(text_nodes_around(doc, head.node));
            let here = all.iter().position(|node| *node == head.node)?;
            let index = if forward { here.checked_add(1)? } else { here.checked_sub(1)? };
            let node = *all.get(index)?;
            Some(if forward {
                Hit { node, offset: 0, affinity: Affinity::After }
            } else {
                Hit { node, offset: doc.text_len(node)?, affinity: Affinity::Before }
            })
        };
        match stepped {
            Stepped::At(offset, affinity) => Some(Hit { node: head.node, offset, affinity }),
            Stepped::Before => beside(false),
            Stepped::After => beside(true),
        }
    }

    fn up_or_down(&mut self, head: Hit, down: bool) -> Option<Hit> {
        let (page, from) = self.caret(head)?;
        let x = *self.goal.get_or_insert(from.x);
        let geometry = self.pages.geometry();
        let here = self.pages.pages().get(page)?;
        if let Some(found) = ed_layout::line_step(here, &geometry, from, x, down) {
            return Some(found);
        }
        // No line on that side of this page: the first line of the next page, or the last of the one before.
        let beside = if down { page.checked_add(1)? } else { page.checked_sub(1)? };
        while self.pages.pages().len() <= beside && !self.pages.run(1) {}
        let page = self.pages.pages().get(beside)?;
        ed_layout::line_edge(page, &geometry, x, down)
    }

    /// The same place across and down the page, one page on or back.
    fn page_step(&mut self, head: Hit, down: bool) -> Option<Hit> {
        let (page, from) = self.caret(head)?;
        let x = *self.goal.get_or_insert(from.x);
        let beside = if down { page.checked_add(1)? } else { page.checked_sub(1)? };
        while self.pages.pages().len() <= beside && !self.pages.run(1) {}
        let geometry = self.pages.geometry();
        let middle = from.y.plus(Au(from.height.0 / 2));
        ed_layout::hit(self.pages.pages().get(beside)?, &geometry, x, middle)
    }

    /// A click that picks the word or the block under it.
    pub fn pick(&mut self, page: usize, x: Au, y: Au, what: Pick) -> bool {
        self.at_page = page;
        let geometry = self.pages.geometry();
        let Some(at) = self.pages.pages().get(page).and_then(|page| ed_layout::hit(page, &geometry, x, y))
        else {
            return false;
        };
        self.goal = None;
        let doc = self.editor.view();
        let text = doc.text(at.node).unwrap_or_default();
        let len = doc.text_len(at.node).unwrap_or(0);
        let (mut from, mut to) = (0, len);
        if what != Pick::Block {
            // The word in the order the text is written in, whichever way its line runs.
            (from, to) = crate::find::word_at(&text, at.offset);
        }
        let start = Hit { node: at.node, offset: from, affinity: Affinity::After };
        let end = Hit { node: at.node, offset: to, affinity: Affinity::Before };
        if what == Pick::More {
            // From the word the second click picked to this one: the end of the one that comes
            // later in the text, the start of the one that comes first.
            let Some((first, last)) = self.kept_word else {
                return false;
            };
            let before = self.editor.selection();
            let picked = if self.order(start, first).is_lt() {
                self.select(last, false) && self.select(start, true)
            } else {
                self.select(first, false) && self.select(end, true)
            };
            return picked && self.editor.selection() != before;
        }
        self.kept_word = (what == Pick::Word).then_some((start, end));
        self.select(start, false) && self.select(end, true)
    }

    fn doc_edge(&self, end: bool) -> Option<Hit> {
        let doc = self.editor.view();
        // The ends of the part the caret is in: the document's text, or the head or foot of the pages.
        let all = self.head().map_or_else(|| text_nodes(doc), |head| text_nodes_around(doc, head.node));
        let all = self.shown(all);
        let node = *(if end { all.last() } else { all.first() })?;
        Some(if end {
            Hit { node, offset: doc.text_len(node)?, affinity: Affinity::Before }
        } else {
            Hit { node, offset: 0, affinity: Affinity::After }
        })
    }

    /// Move the caret, or with `extend` the moving end of the selection. `false` if nothing moved.
    pub fn press(&mut self, motion: Motion, extend: bool) -> bool {
        // A caret a command left inside a fold sets out from the nearest place that is shown.
        self.surface();
        let (Some(head), Some(kept)) = (self.head(), self.anchor()) else {
            // Nothing is picked yet: only the ends of the document can be gone to.
            let end = match motion {
                Motion::DocStart => false,
                Motion::DocEnd => true,
                _ => return false,
            };
            return self.doc_edge(end).is_some_and(|at| self.select(at, false));
        };
        let goal = self.goal.take();
        let target = match motion {
            Motion::Text(step) => {
                let sideways = matches!(step, Step::Left | Step::Right);
                let stepped = self.in_text(head, step);
                // A step sideways from picked text only lets go of it, at the end the step goes towards.
                match stepped {
                    Some(to) if sideways && !extend && self.order(head, kept).is_ne() => {
                        let onwards = self.order(to, head).is_gt();
                        let head_last = self.order(head, kept).is_gt();
                        Some(if onwards == head_last { head } else { kept })
                    }
                    // At the very end of the text there is no step to take: the picked text is let go of.
                    None if sideways && !extend && self.order(head, kept).is_ne() => Some(head),
                    other => other,
                }
            }
            Motion::Up | Motion::Down => {
                self.goal = goal;
                let down = motion == Motion::Down;
                // Past the first or the last line, the caret goes to the very start or end.
                self.up_or_down(head, down).or_else(|| self.doc_edge(down))
            }
            Motion::DocStart => self.doc_edge(false),
            Motion::DocEnd => self.doc_edge(true),
            Motion::BlockUp | Motion::BlockDown => {
                let doc = self.editor.view();
                let all = self.shown(text_nodes_around(doc, head.node));
                let here = all.iter().position(|node| *node == head.node);
                let to = match (motion, here) {
                    (Motion::BlockUp, Some(_)) if head.offset > 0 => Some(head.node),
                    (Motion::BlockUp, Some(here)) => here.checked_sub(1).and_then(|at| all.get(at)).copied(),
                    (_, Some(here)) => all.get(here.saturating_add(1)).copied(),
                    _ => None,
                };
                match to {
                    Some(node) => Some(Hit { node, offset: 0, affinity: Affinity::After }),
                    // Past the last block the caret goes to the very end.
                    None if motion == Motion::BlockDown => self.doc_edge(true),
                    None => None,
                }
            }
            Motion::PageUp | Motion::PageDown => {
                self.goal = goal;
                let down = motion == Motion::PageDown;
                self.page_step(head, down).or_else(|| self.doc_edge(down))
            }
        };
        let Some(target) = target else {
            return false;
        };
        let before = self.editor.selection();
        self.select(target, extend) && self.editor.selection() != before
    }

    /// The page the caret is on and its box there, making pages until it is found.
    pub fn caret_box(&mut self) -> Option<(usize, Rect)> {
        let head = self.head()?;
        let (page, at) = self.caret(head)?;
        Some((page, Rect { width: CARET, ..at }))
    }

    /// Where the two ends of what is picked stand, each a caret's box on its page: the end that stays,
    /// then the end that moves. `None` where nothing is picked: a caret alone, or no caret.
    pub fn ends(&mut self) -> Option<[(usize, Rect); 2]> {
        let (kept, head) = (self.anchor()?, self.head()?);
        if self.order(kept, head).is_eq() {
            return None;
        }
        let narrow = |(page, at): (usize, Rect)| (page, Rect { width: CARET, ..at });
        // An end at the start of a node that holds no text itself — a cell picked whole — stands at
        // the start of the first text in it.
        let inward = |view: &Self, hit: Hit| {
            let node = view.editor.view().node(hit.node)?;
            let first = ed_api::text_within(&node).first().copied()?;
            Some(Hit { node: first, offset: 0, affinity: Affinity::After })
        };
        let kept =
            inward(self, kept).filter(|_| self.editor.view().text_len(kept.node).is_none()).unwrap_or(kept);
        let head =
            inward(self, head).filter(|_| self.editor.view().text_len(head.node).is_none()).unwrap_or(head);
        Some([narrow(self.caret(kept)?), narrow(self.caret(head)?)])
    }

    /// Turn what is picked round: the end that stayed is the one that moves now, and the other
    /// stays. What a hand needs that takes hold of the far end. `false` where nothing is picked.
    pub fn turn(&mut self) -> bool {
        let Some(picked) = self.editor.selection().filter(|picked| picked.anchor != picked.head) else {
            return false;
        };
        self.editor.select(Some(Selection { anchor: picked.head, head: picked.anchor }));
        self.goal = None;
        true
    }

    /// The picked text as plain text, one line per block.
    pub fn picked_text(&self) -> String {
        let (Some(head), Some(kept)) = (self.head(), self.anchor()) else {
            return String::new();
        };
        let doc = self.editor.view();
        let (first, last) = if self.order(head, kept).is_le() { (head, kept) } else { (kept, head) };
        // Where a plugin says what is picked between the two — cells of a table — its text, a
        // block a line.
        if let Some(picked) = self.editor.registry().picked(doc, first.node, last.node) {
            let texts: Vec<String> =
                picked.texts.into_iter().map(|node| doc.text(node).unwrap_or_default()).collect();
            return texts.join("\n");
        }
        let mut out = String::new();
        let mut inside = false;
        for node in text_nodes_around(doc, first.node) {
            inside |= node == first.node;
            if !inside {
                continue;
            }
            if node != first.node {
                out.push('\n');
            }
            let from = if node == first.node { first.offset } else { 0 };
            let to = if node == last.node { last.offset } else { u64::MAX };
            let mut at = 0_u64;
            for c in doc.text(node).unwrap_or_default().chars() {
                if at >= from && at < to {
                    out.push(c);
                }
                at = at.saturating_add(c.len_utf16() as u64);
            }
            if node == last.node {
                break;
            }
        }
        out
    }

    /// How the caret's place or the picked text looks.
    pub fn look(&self) -> Look {
        let mut look = Look::default();
        let (Some(head), Some(kept)) = (self.head(), self.anchor()) else {
            return look;
        };
        let doc = self.editor.view();
        if let Some(node) = doc.node(head.node) {
            look.kind = Some(node.kind());
            look.attrs = node.attrs().filter_map(|(key, value, _)| Some((key, value?.clone()))).collect();
        }
        let (first, last) = if self.order(head, kept).is_le() { (head, kept) } else { (kept, head) };
        let mut all: Vec<Props> = Vec::new();
        let mut pieces: Vec<(NodeId, Props)> = Vec::new();
        if first.node == last.node && first.offset == last.offset {
            let typed = doc.inherited_at(head.node, head.offset).unwrap_or_default();
            all.push(typed.with(self.editor.carried()));
            pieces.extend(all.iter().map(|props| (head.node, props.clone())));
        } else {
            let mut inside = false;
            for node in text_nodes(doc) {
                inside |= node == first.node;
                if !inside {
                    continue;
                }
                let from = if node == first.node { first.offset } else { 0 };
                let to = if node == last.node { last.offset } else { doc.text_len(node).unwrap_or(0) };
                for range in doc.ids_between(node, from, to).iter().flat_map(ed_base::IdRangeSet::iter) {
                    for (_, props) in doc.char_props(range) {
                        pieces.push((node, props.clone()));
                        all.push(props);
                    }
                }
                if node == last.node {
                    break;
                }
            }
        }
        let keys: BTreeSet<PropKey> = all.iter().flat_map(|props| props.iter().map(|(key, _)| key)).collect();
        // How each piece is seen: the look its block starts from with what it says itself.
        let registry = self.editor.registry();
        let mut seen: Vec<[bool; 4]> = Vec::new();
        for (node, props) in &pieces {
            let start = doc.node(*node).and_then(|node| registry.starts_as(&node)).unwrap_or_default();
            let style = registry.styles().text(props, &start);
            seen.push([style.bold, style.italic, style.underline, style.strike]);
        }
        for (which, shown) in look.shown.iter_mut().enumerate() {
            let first = seen.first().and_then(|one| one.get(which).copied());
            *shown = first.filter(|first| seen.iter().all(|one| one.get(which) == Some(first)));
        }
        for key in keys {
            let value = all.first().and_then(|props| props.get(key));
            match value.filter(|value| all.iter().all(|props| props.get(key) == Some(value))) {
                Some(value) => {
                    look.props.insert(key, value.clone());
                }
                None => {
                    look.mixed.insert(key);
                }
            }
        }
        look
    }

    /// Lay colours over stretches of text, as one group under a name: in place of what the group
    /// showed before. No stretches show the group no longer.
    pub fn set_marked(&mut self, group: &str, marked: Vec<Marked>) {
        if marked.is_empty() {
            self.marked.remove(group);
        } else {
            self.marked.insert(Arc::from(group), marked);
        }
    }

    /// Which stretches of a group the caret stands in or at an end of, by their place in the
    /// group as it was set: where they are now, however the text was edited since.
    pub fn marked_at(&self, group: &str) -> Vec<usize> {
        let doc = self.editor.view();
        let (Some(head), Some(marked)) = (self.head(), self.marked.get(group)) else {
            return Vec::new();
        };
        let holds = |marked: &Marked| {
            place(doc, &marked.from).zip(place(doc, &marked.to)).is_some_and(|(from, to)| {
                from.node == head.node
                    && to.node == head.node
                    && (from.offset..=to.offset).contains(&head.offset)
            })
        };
        marked.iter().enumerate().filter(|(_, marked)| holds(marked)).map(|(index, _)| index).collect()
    }

    /// Where a caret would stand at a place of a page, and whether that is inside the picked text:
    /// what a hand that takes picked text to another place needs, before anything is changed.
    pub fn aim(&mut self, page: usize, x: Au, y: Au) -> Option<(usize, Rect, bool)> {
        let geometry = self.pages.geometry();
        let at = self.pages.pages().get(page).and_then(|page| ed_layout::hit(page, &geometry, x, y))?;
        let inside = self.head().zip(self.anchor()).is_some_and(|(head, kept)| {
            let (first, last) = if self.order(head, kept).is_le() { (head, kept) } else { (kept, head) };
            self.order(first, last).is_lt() && self.order(first, at).is_le() && self.order(at, last).is_le()
        });
        let (page, caret) = self.caret(at)?;
        Some((page, caret, inside))
    }

    /// The sign of the text a place of a page is on — its block and where in it the sign starts —
    /// if the place is on one: not beside the text, nor past a line's end.
    pub fn sign_at(&mut self, page: usize, x: Au, y: Au) -> Option<(NodeId, u64)> {
        let geometry = self.pages.geometry();
        let at = self.pages.pages().get(page).and_then(|page| ed_layout::hit(page, &geometry, x, y))?;
        let (on, caret) = self.caret(at)?;
        // The caret nearest the place stands at an edge of the sign: no further than a sign is wide.
        let near = Au::points(9).0;
        let beside = (x.0.saturating_sub(caret.x.0)).abs() <= near;
        let level = y.0 >= caret.y.0 && y.0 <= caret.y.0.saturating_add(caret.height.0);
        if on != page || !beside || !level {
            return None;
        }
        let len = self.editor.view().text_len(at.node)?;
        // A caret that holds on to the sign before it stands after that sign; otherwise before one.
        let offset = if at.affinity == Affinity::Before { at.offset.saturating_sub(1) } else { at.offset };
        (offset < len).then_some((at.node, offset))
    }

    /// Pick from one end to another, each held by its id — what `selection` told earlier. `false`
    /// where an end is no longer in the text.
    pub fn select_ends(&mut self, anchor: Anchor, head: Anchor) -> bool {
        let doc = self.editor.view();
        let there = place(doc, &anchor).is_some() && place(doc, &head).is_some();
        if there {
            self.editor.select(Some(Selection { anchor, head }));
            self.goal = None;
        }
        there
    }

    /// Look for words in all the text that is shown, and lay a colour over every place they stand
    /// at; looking for nothing takes the colour away. Says how many places were found — no more
    /// than `MOST_FOUND`. What was found stays on its words while the text changes around it.
    pub fn find(&mut self, wanted: &crate::Wanted<'_>, color: Color) -> usize {
        let doc = self.editor.view();
        let mut found = Vec::new();
        'blocks: for block in ed_api::text_blocks(doc) {
            let ed_model::Body::Inline(runs) = block.body() else { continue };
            let text: String = runs.iter().filter(|run| run.is_live()).map(ed_model::TextRun::text).collect();
            for (from, to) in crate::find_in(&text, wanted) {
                let ends = doc.anchor_at(block.id(), from, Side::Before).zip(doc.anchor_at(
                    block.id(),
                    to,
                    Side::After,
                ));
                found.extend(ends);
                if found.len() >= crate::MOST_FOUND {
                    break 'blocks;
                }
            }
        }
        let marked = found.iter().map(|(from, to)| Marked {
            from: *from,
            to: *to,
            color,
            struck: false,
            under: false,
        });
        self.set_marked(FOUND, marked.collect());
        self.found = found;
        self.found.len()
    }

    /// The first of the places the last search found that starts at the caret or after it,
    /// counted from none: where a search goes on from. None where every place is before it.
    pub fn found_onward(&self) -> Option<usize> {
        let doc = self.editor.view();
        let head = self.head()?;
        self.found
            .iter()
            .position(|(from, _)| place(doc, from).is_some_and(|at| self.order(head, at).is_le()))
    }

    /// Pick one of the places the last search found, counted from none: its words, from their
    /// start to their end. `false` where there is no such place, or its words are gone.
    pub fn pick_found(&mut self, index: usize) -> bool {
        let doc = self.editor.view();
        let Some((from, to)) = self.found.get(index).copied() else {
            return false;
        };
        let still = place(doc, &from).zip(place(doc, &to)).is_some_and(|(from, to)| {
            from.node == to.node
                && from.offset < to.offset
                && doc.node(from.node).is_some_and(|node| node.is_live())
        });
        if still {
            self.editor.select(Some(Selection { anchor: from, head: to }));
            self.goal = None;
            // Words found in a fold are shown: the fold is opened, as a search opens what is
            // folded in any writing program.
            self.open_at_ends();
        }
        still
    }

    /// Show where someone else is, or with `None` show them no longer.
    pub fn set_other(&mut self, who: u64, other: Option<Other>) {
        match other {
            Some(other) => self.others.insert(who, other),
            None => self.others.remove(&who),
        };
    }

    /// Where each of the others' carets stands on one page: their number and the caret's box. One
    /// whose place is gone from the document, or on another page, is not there.
    pub fn others(&self, page: usize) -> Vec<(u64, Rect)> {
        let (doc, geometry) = (self.editor.view(), self.pages.geometry());
        let Some(shown) = self.pages.pages().get(page) else {
            return Vec::new();
        };
        let caret = |other: &Other| {
            let at = ed_layout::caret(shown, &geometry, place(doc, &other.selection.head)?)?;
            Some(Rect { width: CARET, ..at })
        };
        self.others.iter().filter_map(|(who, other)| Some((*who, caret(other)?))).collect()
    }

    /// The carets and the selections as they show on one page: the others' under the user's own.
    pub fn overlay(&self, page: usize) -> Overlay {
        let mut overlay = Overlay::default();
        let doc = self.editor.view();
        // What the application marked lies lowest: under the others' marks and the user's own.
        for marked in self.marked.values().flatten() {
            if let Some((from, to)) = place(doc, &marked.from).zip(place(doc, &marked.to)) {
                let mut stretch = Overlay::default();
                self.mark(page, to, from, (marked.color, marked.color), &mut stretch);
                // Struck text has a line through the middle of each of its boxes, over the text.
                if marked.struck {
                    let solid = Color(marked.color.0 | 0xFF);
                    for item in &stretch.behind.items {
                        if let Item::Fill { rect, .. } = item {
                            let down = Au(rect.height.0.saturating_mul(11).div_euclid(20));
                            let line = Rect { y: rect.y.plus(down), height: STRIKE, ..*rect };
                            overlay.front.push(Item::Fill { rect: line, color: solid });
                        }
                    }
                }
                // A line under each of its boxes, and no colour over them.
                if marked.under {
                    let solid = Color(marked.color.0 | 0xFF);
                    for item in &stretch.behind.items {
                        if let Item::Fill { rect, .. } = item {
                            let down = rect.height.minus(STRIKE.times(2));
                            let line = Rect { y: rect.y.plus(down), height: STRIKE, ..*rect };
                            overlay.front.push(Item::Fill { rect: line, color: solid });
                        }
                    }
                    continue;
                }
                overlay.behind.items.extend(stretch.behind.items);
                // A mark that holds nothing is a place: where something was. It is drawn as a stroke.
                if marked.from == marked.to {
                    let stroke = |item: Item| match item {
                        Item::Fill { rect, color } => {
                            Item::Fill { rect: Rect { width: STROKE, ..rect }, color }
                        }
                        other => other,
                    };
                    overlay.behind.items.extend(stretch.front.items.into_iter().map(stroke));
                }
            }
        }
        for other in self.others.values() {
            let ends = place(doc, &other.selection.head).zip(place(doc, &other.selection.anchor));
            if let Some((head, kept)) = ends {
                // An other's caret does not blink with the user's own: it is drawn with the page.
                let behind = Color((other.color.0 & !0xFF) | OTHERS_PICK);
                let mut theirs = Overlay::default();
                self.mark(page, head, kept, (behind, other.color), &mut theirs);
                overlay.behind.items.extend(theirs.behind.items);
                overlay.behind.items.extend(theirs.front.items);
            }
        }
        if let (Some(head), Some(kept)) = (self.head(), self.anchor()) {
            // Where the document is only read, a caret that waits for nothing is not drawn.
            let caret = if self.caretless { Color(0) } else { Color::BLACK };
            self.mark(page, head, kept, (PICKED, caret), &mut overlay);
        }
        overlay
    }

    /// Everything one page shows in this view: what the pages show, and over what stays shown
    /// of a fold — a folded clause's title — the sheet's white, which sets it fainter. `None`
    /// while the page is not made.
    pub fn show(&self, page: usize) -> Option<List> {
        let mut list = self.pages.show(page)?;
        let geometry = self.pages.geometry();
        let shown = self.pages.pages().get(page)?;
        for node in self.folds.faint() {
            if let Some(rect) = ed_layout::frame(shown, &geometry, *node) {
                list.push(Item::Fill { rect, color: FAINT });
            }
        }
        Some(list)
    }

    /// Draw no caret from now on, or draw it again: for a document that is only read.
    pub fn set_caretless(&mut self, caretless: bool) {
        self.caretless = caretless;
    }

    /// Add one selection as it shows on a page: a colour behind what is picked, and the caret.
    fn mark(
        &self,
        page: usize,
        head: Hit,
        kept: Hit,
        (behind, caret): (Color, Color),
        overlay: &mut Overlay,
    ) {
        let geometry = self.pages.geometry();
        let Some(shown) = self.pages.pages().get(page) else {
            return;
        };
        let doc = self.editor.view();
        let (first, last) = if self.order(head, kept).is_le() { (head, kept) } else { (kept, head) };
        // Where a plugin says what is picked between the two, the boxes it names are covered whole.
        if let Some(picked) = self.editor.registry().picked(doc, first.node, last.node) {
            let boxes = ed_layout::boxes_of_page(shown, &geometry);
            let grids = ed_layout::grids_in(&boxes, geometry.rtl);
            for node in picked.boxes {
                if let Some(rect) = ed_layout::frame_in(&boxes, node) {
                    overlay.behind.push(Item::Fill { rect: ruled(&grids, rect), color: behind });
                }
            }
            if let Some(at) = ed_layout::caret(shown, &geometry, head) {
                overlay.front.push(Item::Fill { rect: Rect { width: CARET, ..at }, color: caret });
            }
            return;
        }
        // With nothing picked the two ends are one place, and nothing is covered.
        let start = |node: NodeId| doc.position(&Anchor::Start(node));
        let (low, high) = (start(first.node), start(last.node));
        for node in ed_layout::text_nodes_all(shown, &geometry) {
            let at = start(node);
            if at < low || at > high {
                continue;
            }
            let from = if node == first.node { first.offset } else { 0 };
            let to = if node == last.node { last.offset } else { doc.text_len(node).unwrap_or(0) };
            for rect in ed_layout::cover(shown, &geometry, node, from, to) {
                overlay.behind.push(Item::Fill { rect, color: behind });
            }
        }
        if let Some(at) = ed_layout::caret(shown, &geometry, head) {
            overlay.front.push(Item::Fill { rect: Rect { width: CARET, ..at }, color: caret });
        }
    }
}

/// A box in a ruled grid made as tall as from the line above it to the line under it, in the
/// smallest grid that holds it: a picked cell covered whole, not only where its text stands.
fn ruled(grids: &[(NodeId, Rect, ed_layout::Grid)], rect: Rect) -> Rect {
    let bottom = rect.y.plus(rect.height);
    let holds = |at: &Rect| {
        rect.x >= at.x
            && rect.x.plus(rect.width) <= at.x.plus(at.width).plus(Au(1))
            && rect.y >= at.y
            && bottom <= at.y.plus(at.height)
    };
    let smallest = grids.iter().filter(|(_, at, _)| holds(at)).min_by_key(|(_, at, _)| at.height);
    let Some((_, at, grid)) = smallest else {
        return rect;
    };
    let top = grid.tops.iter().map(|top| at.y.plus(*top)).filter(|top| *top <= rect.y).max();
    let under = grid.tops.iter().map(|top| at.y.plus(*top)).filter(|top| *top >= bottom).min();
    match (top, under) {
        (Some(top), Some(under)) => Rect { y: top, height: under.minus(top), ..rect },
        _ => rect,
    }
}
