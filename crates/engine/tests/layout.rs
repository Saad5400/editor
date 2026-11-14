//! Pages: laid out again after an edit, they must be the pages a layout from nothing would give.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::too_many_lines,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    reason = "test code"
)]

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use ed_api::{Args, Content, Name, NodeSpec, Plugin, RegisterError, Registry, kind_id};
use ed_base::{ActorId, ElemId};
use ed_engine::{Editor, Ran, Replica};
use ed_layout::{
    Appeal, Au, BlockLayout, Cx, Flow, Fragment, Geometry, Model, Outcome, Page, Paginator, Policy, Prepared,
    Rest, Size, Space, Stats, Token,
};
use ed_model::{AllowAll, AttrValue, Body, Document, Node, NodeId, NodePos, Op, Shape};
use ed_testkit::layout::{LinePiece, Stamp, break_lines};
use ed_testkit::{Names, Toy, blank, plugins, text_blocks};
use proptest::prelude::*;
use proptest::sample::Index;

fn cases(default: u32) -> u32 {
    std::env::var("ED_CASES").ok().and_then(|value| value.parse().ok()).unwrap_or(default)
}

fn id(actor: u64, counter: u64) -> ElemId {
    ElemId::new(ActorId::new(actor), counter).unwrap()
}

fn int(value: usize) -> AttrValue {
    AttrValue::Int(value as i64)
}

fn text(value: &str) -> AttrValue {
    AttrValue::Str(Arc::from(value))
}

fn sheet(width: i32, height: i32) -> Geometry {
    Geometry {
        width: Au::points(width),
        height: Au::points(height),
        top: Au::points(10),
        bottom: Au::points(10),
        start: Au::points(10),
        end: Au::points(10),
        rtl: false,
    }
}

struct World {
    names: Names,
    registry: Arc<Registry>,
    editor: Editor,
    pages: Paginator,
}

impl World {
    fn new(seed: u64, geometry: Geometry) -> Self {
        Self::with(seed, geometry, Vec::new())
    }

    fn with(seed: u64, geometry: Geometry, extra: Vec<Arc<dyn Plugin>>) -> Self {
        let names = Names::new(seed);
        let mut all = plugins(&names);
        all.extend(extra);
        let registry = Arc::new(Registry::build(&all).unwrap());
        let doc = blank(&names, id(1, 1), id(1, 2)).unwrap();
        let replica = Replica::new(ActorId::new(10), doc, 0, Arc::new(AllowAll));
        let editor = Editor::new(Arc::clone(&registry), replica, 1);
        let pages = Paginator::new(Arc::clone(registry.layouts()), Policy::default(), geometry);
        Self { names, registry, editor, pages }
    }

    fn doc(&self) -> &Document {
        self.editor.view()
    }

    fn run(&mut self, name: &Name, args: &Args) -> bool {
        matches!(self.editor.run(name, args), Ok(Ran::Selected | Ran::Sent(_)))
    }

    fn caret(&mut self, block: usize, offset: usize) {
        let name = self.names.caret.clone();
        assert!(self.run(&name, &Args::new().with("block", int(block)).with("offset", int(offset))));
    }

    fn type_text(&mut self, typed: &str) {
        let name = self.names.type_text.clone();
        assert!(self.run(&name, &Args::new().with("text", text(typed))));
    }

    fn split(&mut self) {
        let name = self.names.split.clone();
        assert!(self.run(&name, &Args::new()));
    }

    /// Remove the characters `from..to` of a text block.
    fn erase(&mut self, block: usize, from: usize, to: usize) {
        let (pick, erase) = (self.names.pick.clone(), self.names.erase.clone());
        let args = Args::new().with("block", int(block)).with("from", int(from)).with("to", int(to));
        assert!(self.run(&pick, &args));
        assert!(self.run(&erase, &Args::new()));
    }

    /// Paragraphs of the given texts, the caret left at the end of the last.
    fn write(&mut self, paragraphs: &[&str]) {
        self.caret(0, 0);
        for (at, paragraph) in paragraphs.iter().enumerate() {
            if at > 0 {
                self.split();
            }
            self.type_text(paragraph);
        }
    }

    /// Bring the pages up to date and check them against a layout from nothing.
    fn settle(&mut self) -> Vec<Page> {
        self.pages.update(self.editor.view());
        while !self.pages.run(3) {}
        let mut fresh =
            Paginator::new(Arc::clone(self.registry.layouts()), Policy::default(), self.pages.geometry());
        fresh.set_folded(self.pages.folded().clone());
        fresh.update(self.editor.view());
        assert!(fresh.run(usize::MAX));
        let (kept, made) = (self.pages.pages(), fresh.pages());
        assert_eq!(kept.len(), made.len(), "page count differs from a layout from nothing");
        for (number, (kept, made)) in kept.iter().zip(made).enumerate() {
            assert_eq!(show(kept), show(made), "page {number} differs from a layout from nothing");
        }
        check_cover(self.editor.view(), made, self.pages.folded());
        made.to_vec()
    }
}

fn show(page: &Page) -> String {
    format!("{:?} {:?} {:?}", page.body, page.token_in, page.token_out)
}

/// Every fragment on a page with the height of its top edge, in the order they were placed.
fn walk<'a>(fragment: &'a Fragment, top: Au, out: &mut Vec<(&'a Fragment, Au)>) {
    out.push((fragment, top));
    for child in &fragment.children {
        walk(&child.fragment, top.plus(child.block), out);
    }
}

fn pieces(pages: &[Page]) -> Vec<(usize, NodeId, &LinePiece)> {
    let mut found = Vec::new();
    for (number, page) in pages.iter().enumerate() {
        let mut all = Vec::new();
        walk(&page.body, Au::ZERO, &mut all);
        for (fragment, _) in all {
            let piece = fragment.payload.as_ref().and_then(|p| p.as_any().downcast_ref::<LinePiece>());
            found.extend(piece.map(|piece| (number, fragment.node, piece)));
        }
    }
    found
}

/// The page each node first appears on.
fn page_of(pages: &[Page]) -> BTreeMap<NodeId, usize> {
    let mut found = BTreeMap::new();
    for (number, page) in pages.iter().enumerate() {
        let mut all = Vec::new();
        walk(&page.body, Au::ZERO, &mut all);
        for (fragment, _) in all {
            found.entry(fragment.node).or_insert(number);
        }
    }
    found
}

/// Nothing is lost and nothing is shown twice: the pieces of every text node, taken page after page, are
/// its lines from first to last and its characters from first to last. What a view folded away is
/// on no page.
fn check_cover(doc: &Document, pages: &[Page], folded: &BTreeSet<NodeId>) {
    let mut seen: BTreeMap<NodeId, (u32, u32)> = BTreeMap::new();
    for (_, node, piece) in pieces(pages) {
        let (line, chars) = seen.entry(node).or_insert((0, 0));
        assert_eq!(piece.first_line, *line, "lines of {node:?} out of order");
        assert_eq!(piece.chars.0, *chars, "characters of {node:?} out of order");
        assert!(piece.lines > 0, "an empty piece of {node:?}");
        *line += piece.lines;
        *chars = piece.chars.1;
    }
    let mut blocks = text_blocks(doc);
    blocks.retain(|block| !folded.contains(block));
    assert_eq!(seen.len(), blocks.len(), "a text node is missing from the pages, or one is there twice");
    for block in blocks {
        let len = doc.text(block).unwrap().chars().count() as u32;
        assert_eq!(seen.get(&block).map(|(_, chars)| *chars), Some(len), "text of {block:?} cut short");
    }
    for page in pages {
        assert!(!page.body.children.is_empty() || pages.len() == 1, "an empty page");
    }
}

/// Shown nodes in reading order with their count, as far as lists of blocks reach.
type Listed = (u64, u64, NodeId, u128, String);

fn listing(node: &Arc<Node>, at: &mut u64, out: &mut Vec<Listed>) {
    if !node.is_live() {
        return;
    }
    let size = node.summary().visible_nodes;
    // A node's own kind and attributes, apart from what it holds.
    let shell = format!("{:?} {:?}", node.kind(), node.attrs().collect::<Vec<_>>());
    out.push((*at, size, node.id(), node.content_hash(), shell));
    let own = *at;
    if let Body::Blocks(children) = node.body() {
        *at += 1;
        for child in children {
            listing(child.node(), at, out);
        }
    }
    *at = own + size;
}

/// What `changed_since` says is the same really is.
fn check_changed(old: &Document, new: &Document) {
    let Some(changed) = new.changed_since(old) else {
        assert_eq!(old.root().content_hash(), new.root().content_hash());
        return;
    };
    let (mut was, mut now) = (Vec::new(), Vec::new());
    listing(old.root(), &mut 0, &mut was);
    listing(new.root(), &mut 0, &mut now);
    let shift = changed.new_to as i64 - changed.old_to as i64;
    let find = |list: &[Listed], at: u64| list.iter().find(|entry| entry.0 == at).cloned();
    for (at, size, id, hash, shell) in was {
        if at + size < changed.from {
            assert_eq!(find(&now, at), Some((at, size, id, hash, shell)), "a node before the change differs");
        } else if at < changed.from {
            let around = find(&now, at).map(|entry| (entry.2, entry.4));
            assert_eq!(around, Some((id, shell)), "a node around the change differs in itself");
        } else if at >= changed.old_to {
            let moved = at.saturating_add_signed(shift);
            let after = find(&now, moved);
            assert_eq!(after, Some((moved, size, id, hash, shell)), "a node after the change differs");
        }
    }
    let after = now.iter().filter(|entry| entry.0 >= changed.new_to).count();
    let listed = find(&now, changed.new_to).is_some() || after == 0;
    assert!(listed, "the change does not end at a node");
}

#[derive(Clone, Debug)]
enum Step {
    Caret(Index, Index),
    Pick(Index, Index, Index),
    Type(String),
    Erase,
    Split,
    Drop,
    Retitle(usize),
    Wrap,
    Unwrap,
    Table,
    Stamp,
    Undo,
    Redo,
    /// Lay out a few pages and stop.
    Pages(usize),
    /// Lay out every page and compare.
    Settle,
}

fn step() -> impl Strategy<Value = Step> {
    let index = any::<Index>;
    let letter = prop::sample::select(vec!['a', 'b', ' ', ' ', 'م', 'ل', '_', 'é']);
    let short = prop::collection::vec(letter.clone(), 1..6);
    let long = prop::collection::vec(letter, 30..160);
    prop_oneof![
        6 => (index(), index()).prop_map(|(block, offset)| Step::Caret(block, offset)),
        3 => (index(), index(), index()).prop_map(|(block, from, to)| Step::Pick(block, from, to)),
        6 => short.prop_map(|chars| Step::Type(chars.into_iter().collect())),
        5 => long.prop_map(|chars| Step::Type(chars.into_iter().collect())),
        3 => Just(Step::Erase),
        6 => Just(Step::Split),
        2 => Just(Step::Drop),
        3 => (1usize..9).prop_map(Step::Retitle),
        2 => Just(Step::Wrap),
        1 => Just(Step::Unwrap),
        1 => Just(Step::Table),
        2 => Just(Step::Stamp),
        3 => Just(Step::Undo),
        2 => Just(Step::Redo),
        4 => (1usize..4).prop_map(Step::Pages),
        3 => Just(Step::Settle),
    ]
}

fn play(world: &mut World, step: &Step) {
    let n = world.names.clone();
    let none = Args::new();
    let blocks = text_blocks(world.doc());
    let place = |world: &World, block: &Index, offsets: &[&Index]| {
        let index = block.index(blocks.len().max(1));
        let len = blocks.get(index).and_then(|id| world.doc().text_len(*id)).unwrap_or(0);
        let at: Vec<usize> = offsets.iter().map(|offset| offset.index(len as usize + 1)).collect();
        (index, at)
    };
    let before = world.doc().clone();
    match step {
        Step::Caret(block, offset) => {
            let (index, at) = place(world, block, &[offset]);
            world.run(&n.caret, &Args::new().with("block", int(index)).with("offset", int(at[0])));
        }
        Step::Pick(block, from, to) => {
            let (index, ends) = place(world, block, &[from, to]);
            let (from, to) = (ends[0].min(ends[1]), ends[0].max(ends[1]));
            let args = Args::new().with("block", int(index)).with("from", int(from)).with("to", int(to));
            world.run(&n.pick, &args);
        }
        Step::Type(typed) => drop(world.run(&n.type_text, &Args::new().with("text", text(typed)))),
        Step::Erase => drop(world.run(&n.erase, &none)),
        Step::Split => drop(world.run(&n.split, &none)),
        Step::Drop => drop(world.run(&n.drop_block, &none)),
        Step::Retitle(level) => drop(world.run(&n.retitle, &Args::new().with("level", int(*level)))),
        Step::Wrap => drop(world.run(&n.wrap, &none)),
        Step::Unwrap => drop(world.run(&n.unwrap, &none)),
        Step::Table => drop(world.run(&n.add_table, &none)),
        Step::Stamp => drop(world.run(&n.add_stamp, &none)),
        Step::Undo => drop(world.editor.undo()),
        Step::Redo => drop(world.editor.redo()),
        Step::Pages(budget) => {
            world.pages.update(world.editor.view());
            world.pages.run(*budget);
        }
        Step::Settle => drop(world.settle()),
    }
    check_changed(&before, world.doc());
}

proptest! {
    #![proptest_config(ProptestConfig { cases: cases(256), ..ProptestConfig::default() })]

    /// However the edits and the half-finished layouts fall, the pages end up as a layout from nothing
    /// would make them; no text is lost or repeated; nothing hangs over the end of a page.
    #[test]
    fn pages_after_edits_equal_pages_from_nothing(
        seed in any::<u64>(),
        width in 120i32..420,
        height in 110i32..420,
        steps in prop::collection::vec(step(), 1..70),
    ) {
        let mut world = World::new(seed, sheet(width, height));
        for step in &steps {
            play(&mut world, step);
        }
        let pages = world.settle();
        let room = world.pages.geometry().body().block;
        for (number, page) in pages.iter().enumerate() {
            prop_assert!(page.body.size.block <= room, "page {} runs over its end", number);
        }
    }
}

/// Work done between two readings of the counters.
fn since(before: Stats, after: Stats) -> Stats {
    Stats {
        pages: after.pages - before.pages,
        prepared: after.prepared - before.prepared,
        fragmented: after.fragmented - before.fragmented,
        reused: after.reused - before.reused,
        stood: after.stood - before.stood,
    }
}

const LINE: &str = "aaaa aaaa aaaa aaaa aaaa aaaa aaaa aaaa aaaa aaaa aaaa aaaa";

#[test]
fn a_small_edit_lays_out_one_page_again() {
    let mut world = World::new(7, sheet(300, 400));
    let many: Vec<&str> = std::iter::repeat_n(LINE, 300).collect();
    world.write(&many);
    let pages = world.settle();
    assert!(pages.len() > 20, "only {} pages", pages.len());
    // A letter in the middle of the document that changes no line count.
    world.caret(150, 2);
    let before = world.pages.stats();
    world.type_text("a");
    world.settle();
    let work = since(before, world.pages.stats());
    assert_eq!(work.prepared, 1, "one paragraph changed");
    assert_eq!(work.pages, 1, "one page holds it");
    // One more at the very end: only the last page.
    world.caret(299, 0);
    let before = world.pages.stats();
    world.type_text("a");
    world.settle();
    assert_eq!(since(before, world.pages.stats()).pages, 1);
}

#[test]
fn an_edit_that_moves_everything_stops_where_the_old_pages_fit_again() {
    let mut world = World::new(8, sheet(300, 400));
    let mut many: Vec<&str> = std::iter::repeat_n(LINE, 120).collect();
    many[60] = "title";
    world.write(&many);
    // A new page begins at paragraph 60, so what happens before it cannot move what comes after.
    world.caret(60, 0);
    let retitle = world.names.retitle.clone();
    assert!(world.run(&retitle, &Args::new().with("level", int(3))));
    let pages = world.settle();
    let total = pages.len() as u64;
    world.caret(3, 0);
    let before = world.pages.stats();
    world.split();
    world.settle();
    let work = since(before, world.pages.stats());
    assert!(work.pages < total / 2 + 2, "{} of {total} pages laid out again", work.pages);
    assert!(work.prepared <= 2, "{} paragraphs worked out again", work.prepared);
}

#[test]
fn a_title_is_not_left_at_the_bottom_without_its_text() {
    // Room for nine lines of 14 with their spacing, then a title, then text that cannot start there.
    let mut world = World::new(9, sheet(300, 220));
    world.write(&["a", "a", "a", "a", "a", "a", "a", "a", "title", LINE]);
    world.caret(8, 0);
    let retitle = world.names.retitle.clone();
    assert!(world.run(&retitle, &Args::new().with("level", int(1))));
    let pages = world.settle();
    let blocks = text_blocks(world.doc());
    let on = page_of(&pages);
    assert_eq!(on[&blocks[7]], 0);
    assert_eq!(on[&blocks[8]], 1, "the title went with its text");
    assert_eq!(on[&blocks[9]], 1);
}

#[test]
fn a_paragraph_leaves_at_least_two_lines_on_each_side() {
    let mut world = World::new(10, sheet(200, 190));
    let long = [LINE, LINE, LINE].join(" ");
    world.write(&["a", "a", "a", "a", "a", "a", &long, &long, &long]);
    let pages = world.settle();
    let found = pieces(&pages);
    let mut split = 0;
    for (index, (_, node, piece)) in found.iter().enumerate() {
        let total: u32 = found.iter().filter(|(_, other, _)| other == node).map(|(_, _, p)| p.lines).sum();
        if piece.lines == total {
            continue;
        }
        split += 1;
        let last = found[index + 1..].iter().all(|(_, other, _)| other != node);
        let first = piece.first_line == 0;
        assert!(!(first || last) || piece.lines >= 2, "one line of {node:?} left alone: {piece:?}");
    }
    assert!(split > 0, "no paragraph was split, the test shows nothing");
}

#[test]
fn a_paragraph_that_would_leave_one_line_behind_starts_on_the_next_page() {
    // Seven one-line paragraphs leave room for exactly one more line.
    let mut world = World::new(17, sheet(200, 180));
    let long = [LINE, LINE].join(" ");
    world.write(&["a", "a", "a", "a", "a", "a", "a", &long, "a"]);
    let pages = world.settle();
    let blocks = text_blocks(world.doc());
    let on = page_of(&pages);
    assert_eq!(pages[0].body.children.len(), 7, "the room for one line stays empty");
    assert_eq!(on[&blocks[7]], 1);
    let first = pieces(&pages).into_iter().find(|(_, node, _)| *node == blocks[7]).unwrap().2;
    assert!(first.lines >= 2);
}

/// Text that breaks into exactly `lines` lines in a room of `width` points.
fn text_of_lines(lines: usize, width: i32) -> String {
    let mut text = String::new();
    loop {
        text.push_str("aaaa ");
        let chars: Vec<char> = text.chars().collect();
        if break_lines(&chars, Au::points(width)).len() == lines {
            return text;
        }
        assert!(text.len() < 10_000);
    }
}

#[test]
fn a_paragraph_carries_at_least_two_lines_over() {
    // Three one-line paragraphs, then five lines with room for four of them.
    let mut world = World::new(21, sheet(200, 140));
    let five = text_of_lines(5, 180);
    world.write(&["a", "a", "a", &five]);
    let pages = world.settle();
    let lines: Vec<u32> = pieces(&pages).iter().skip(3).map(|(_, _, piece)| piece.lines).collect();
    assert_eq!(lines, [3, 2], "four lines fit, but the last is not sent on alone");
}

#[test]
fn a_title_before_a_box_goes_with_the_box() {
    // After the title there is room for one line of the boxed paragraph: not enough to start it.
    let mut world = World::new(22, sheet(200, 180));
    let long = text_of_lines(4, 168);
    world.write(&["a", "a", "a", "a", "a", "title", &long]);
    world.caret(5, 0);
    let (retitle, wrap) = (world.names.retitle.clone(), world.names.wrap.clone());
    assert!(world.run(&retitle, &Args::new().with("level", int(1))));
    world.caret(6, 0);
    assert!(world.run(&wrap, &Args::new()));
    let pages = world.settle();
    let blocks = text_blocks(world.doc());
    let on = page_of(&pages);
    assert_eq!(pages[0].body.children.len(), 5);
    assert_eq!((on[&blocks[5]], on[&blocks[6]]), (1, 1), "title and box start the next page together");
}

#[test]
fn a_title_first_on_a_page_keeps_one_line_of_its_text_rather_than_none() {
    // The page holds the room above the title, the title and one line. Leaving the title alone would
    // be worse than one lone line.
    let mut world = World::new(23, sheet(200, 77));
    let long = text_of_lines(4, 168);
    world.write(&["title", &long]);
    world.caret(0, 0);
    let (retitle, wrap) = (world.names.retitle.clone(), world.names.wrap.clone());
    assert!(world.run(&retitle, &Args::new().with("level", int(1))));
    world.caret(1, 0);
    assert!(world.run(&wrap, &Args::new()));
    let pages = world.settle();
    let found = pieces(&pages);
    assert_eq!((found[0].0, found[1].0), (0, 0), "the title and the start of its text share the first page");
    assert_eq!(found[1].2.lines, 1);
}

#[test]
fn a_paragraph_that_asks_to_stay_whole_moves_rather_than_splits() {
    let mut world = World::new(18, sheet(200, 180));
    let whole = format!("_{LINE} {LINE}");
    let huge = format!("_{}", [LINE; 8].join(" "));
    world.write(&["a", "a", "a", "a", &whole, "a", &huge, "a"]);
    let pages = world.settle();
    let blocks = text_blocks(world.doc());
    let found = pieces(&pages);
    let of = |node: NodeId| found.iter().filter(|(_, other, _)| *other == node).collect::<Vec<_>>();
    let kept = of(blocks[4]);
    assert!(kept[0].2.lines > 5, "it would not have fitted in the room left on the first page");
    assert_eq!(kept.len(), 1, "it fits on a page, so it is not split");
    assert_eq!(kept[0].0, 1);
    // One taller than any page is split all the same, from the top of a page.
    let split = of(blocks[6]);
    assert!(split.len() >= 2);
    let start = &pages[split[0].0].body.children[0];
    assert_eq!(start.fragment.node, blocks[6], "it starts a page");
}

#[test]
fn pages_taken_over_after_an_edit_know_where_they_are_for_the_next_edit() {
    // A page holds eleven two-line paragraphs and has room for one more line.
    let mut world = World::new(19, sheet(300, 408));
    let mut many: Vec<&str> = std::iter::repeat_n(LINE, 80).collect();
    many[8] = "title";
    world.write(&many);
    world.caret(8, 0);
    let retitle = world.names.retitle.clone();
    assert!(world.run(&retitle, &Args::new().with("level", int(3))));
    world.settle();
    // A new paragraph before the title: the pages after the title are taken over, one node further on.
    world.caret(2, 0);
    let before = world.pages.stats();
    world.split();
    let pages = world.settle();
    assert!(since(before, world.pages.stats()).pages <= 2, "the pages after the title were not taken over");
    // The first paragraph of a later page shrinks to one line and now fits at the foot of the page before.
    let blocks = text_blocks(world.doc());
    let on = page_of(&pages);
    // The last page start: the page before it was taken over, not laid out again.
    let block = (20..blocks.len()).rev().find(|at| on[&blocks[*at]] == on[&blocks[*at - 1]] + 1).unwrap();
    let page = on[&blocks[block]];
    world.erase(block, 4, LINE.len());
    let pages = world.settle();
    assert_eq!(page_of(&pages)[&blocks[block]], page - 1, "the short paragraph moved up");
}

#[test]
fn two_edits_with_an_unfinished_layout_between_them_still_take_over_what_they_can() {
    // Four stretches, each starting a new page, so a change in one cannot move the next.
    let mut world = World::new(25, sheet(300, 400));
    let mut many: Vec<&str> = std::iter::repeat_n(LINE, 100).collect();
    for at in [8, 40, 70] {
        many[at] = "title";
    }
    world.write(&many);
    let retitle = world.names.retitle.clone();
    for at in [8, 40, 70] {
        world.caret(at, 0);
        assert!(world.run(&retitle, &Args::new().with("level", int(3))));
    }
    let total = world.settle().len() as u64;
    let before = world.pages.stats();
    // A new paragraph in the first stretch; only the first page is laid out before the next edit.
    world.caret(2, 0);
    world.split();
    world.pages.update(world.editor.view());
    assert!(!world.pages.run(1));
    // Another in the third stretch, which the unfinished layout has not reached.
    world.caret(56, 0);
    world.split();
    let pages = world.settle();
    let laid = since(before, world.pages.stats()).pages;
    assert!(laid < total, "{laid} pages laid out of {total}: the last stretch was not taken over");
    assert!(laid > 3, "the third stretch was laid out again, not taken over as it was");
    assert_eq!(pages.len() as u64, total);
}

#[test]
fn an_old_page_is_not_taken_over_when_a_later_edit_changed_what_it_shows() {
    let mut world = World::new(26, sheet(300, 400));
    let long = [LINE; 5].join(" ");
    let mut many: Vec<&str> = std::iter::repeat_n(LINE, 60).collect();
    many[8] = "title";
    many[18] = &long;
    world.write(&many);
    world.caret(8, 0);
    let (retitle, drop_block) = (world.names.retitle.clone(), world.names.drop_block.clone());
    assert!(world.run(&retitle, &Args::new().with("level", int(3))));
    let pages = world.settle();
    let split = text_blocks(world.doc())[18];
    let parts = pieces(&pages).iter().filter(|(_, node, _)| *node == split).count();
    assert_eq!(parts, 2, "the long paragraph must lie across two pages for this test to show anything");
    // A paragraph goes from the first stretch; only the first page is laid out before the next edit.
    world.caret(2, 0);
    assert!(world.run(&drop_block, &Args::new()));
    world.pages.update(world.editor.view());
    assert!(!world.pages.run(1));
    // Then the end of the long paragraph changes. The old page that holds its end starts at the same place
    // as before, but it no longer shows the right text.
    let len = world.doc().text_len(split).unwrap() as usize;
    world.caret(17, len);
    world.type_text(" zz");
    world.settle();
}

#[test]
fn an_edit_taken_back_before_layout_ends_costs_one_page() {
    let mut world = World::new(27, sheet(300, 400));
    let many: Vec<&str> = std::iter::repeat_n(LINE, 150).collect();
    world.write(&many);
    let total = world.settle().len();
    assert!(total > 10);
    // A new paragraph at the top moves every page; five of them are laid out again.
    world.caret(1, 0);
    world.split();
    world.pages.update(world.editor.view());
    assert!(!world.pages.run(5));
    // Taken back, the document reads as before: after the first page the old pages are right again.
    let before = world.pages.stats();
    assert!(world.editor.undo().is_some());
    let pages = world.settle();
    assert_eq!(pages.len(), total);
    let laid = since(before, world.pages.stats()).pages;
    assert!(laid <= 2, "{laid} pages laid out again");
}

#[test]
fn a_title_that_asks_for_a_new_page_starts_one() {
    let mut world = World::new(11, sheet(300, 400));
    world.write(&["a", "b", "c", "d"]);
    world.caret(2, 0);
    let retitle = world.names.retitle.clone();
    assert!(world.run(&retitle, &Args::new().with("level", int(3))));
    let pages = world.settle();
    let blocks = text_blocks(world.doc());
    assert_eq!(pages.len(), 2);
    assert_eq!(pages[1].body.children[0].fragment.node, blocks[2]);
    assert_eq!(pages[1].body.children[0].block, Au::ZERO, "no space above the first thing on a page");
    // As the very first block it starts no empty page.
    world.caret(0, 0);
    assert!(world.run(&retitle, &Args::new().with("level", int(7))));
    assert_eq!(world.settle().len(), 2);
}

#[test]
fn a_box_taller_than_a_page_is_placed_and_layout_ends() {
    let mut world = World::new(12, sheet(300, 60));
    world.write(&["a", "b"]);
    world.caret(0, 0);
    let stamp = world.names.add_stamp.clone();
    assert!(world.run(&stamp, &Args::new()));
    let pages = world.settle();
    assert_eq!(pages.len(), 3);
    let room = world.pages.geometry().body().block;
    assert!(pages[1].body.size.block > room, "the box hangs over, alone on its page");
    assert_eq!(pages[1].body.children.len(), 1);
}

#[test]
fn a_table_row_goes_over_the_page_cell_by_cell() {
    let mut world = World::new(13, sheet(300, 200));
    world.write(&["a", "a", "a", "a"]);
    let table = world.names.add_table.clone();
    assert!(world.run(&table, &Args::new()));
    let long = [LINE; 8].join(" ");
    let cells: Vec<NodeId> = text_blocks(world.doc())[4..].to_vec();
    assert!(cells.len() >= 2, "the toy table has at least two cells");
    world.caret(4, 0);
    world.type_text(&long);
    world.caret(5, 0);
    world.type_text("short");
    let pages = world.settle();
    assert!(pages.len() >= 2);
    let found = pieces(&pages);
    let of = |node: NodeId| {
        found.iter().filter(|(_, other, _)| *other == node).map(|(p, ..)| *p).collect::<Vec<_>>()
    };
    assert!(of(cells[0]).len() >= 2, "the long cell is on more than one page");
    assert_eq!(of(cells[1]), vec![of(cells[0])[0]], "the short cell sits beside the start of the long one");
    // Typing in the short cell changes nothing about where the long one breaks.
    world.caret(5, 0);
    world.type_text("x");
    let again = world.settle();
    assert_eq!(again.len(), pages.len());
}

#[test]
fn a_kind_without_a_layout_gets_a_box_of_its_own() {
    let odd = Name::new("odd.thing");
    let name = odd.clone();
    let names = Names::new(14);
    let flow = names.flow.clone();
    let extra = Toy::plugin(&Name::new("odd"), &[&names.base], &[], move |r| {
        r.node(NodeSpec { name: name.clone(), content: Content::Leaf, groups: vec![flow.clone()] })?;
        Ok(())
    });
    let mut world = World::with(14, sheet(300, 400), vec![extra]);
    world.write(&["a", "b"]);
    let first = text_blocks(world.doc())[0];
    let op =
        Op::InsertNode { id: id(77, 1), kind: kind_id(&odd), shape: Shape::Leaf, pos: NodePos::After(first) };
    let (doc, _) = world.doc().apply(&op).unwrap();
    let mut pages = Paginator::new(Arc::clone(world.registry.layouts()), Policy::default(), sheet(300, 400));
    pages.update(&doc);
    assert!(pages.run(usize::MAX));
    let body = &pages.pages()[0].body;
    assert_eq!(body.children.len(), 3);
    assert_eq!(body.children[1].fragment.node, id(77, 1));
    assert_eq!(body.children[1].fragment.size.block, Policy::default().placeholder);
}

/// A layout that breaks the rules: it places itself whole wherever it is asked, room or no room.
struct Rude;

#[derive(Debug)]
struct Tall;

impl Prepared for Tall {
    fn block_size(&self) -> Au {
        // It even lies about its height, so the core cannot know it will not fit.
        Au::ZERO
    }

    fn as_any(&self) -> &dyn core::any::Any {
        self
    }
}

impl BlockLayout for Rude {
    fn prepare(&self, _: &Arc<Node>, _: Au, _: &mut Cx<'_>) -> Arc<dyn Prepared> {
        Arc::new(Tall)
    }

    fn fragment(
        &self,
        node: &Arc<Node>,
        _: &dyn Prepared,
        space: &Space,
        _: Option<&Token>,
        _: &mut Cx<'_>,
    ) -> Outcome {
        let fragment = Fragment {
            node: node.id(),
            size: Size { inline: space.inline, block: Au::points(100) },
            children: Vec::new(),
            payload: None,
            continues: false,
            more: false,
        };
        Outcome::Placed { fragment: Arc::new(fragment), rest: None }
    }
}

/// A layout that never finishes: every page gets a little more of it and a promise of the rest.
struct Endless;

impl BlockLayout for Endless {
    fn prepare(&self, _: &Arc<Node>, _: Au, _: &mut Cx<'_>) -> Arc<dyn Prepared> {
        Arc::new(Tall)
    }

    fn fragment(
        &self,
        node: &Arc<Node>,
        _: &dyn Prepared,
        space: &Space,
        at: Option<&Token>,
        _: &mut Cx<'_>,
    ) -> Outcome {
        let fragment = Fragment {
            node: node.id(),
            size: Size { inline: space.inline, block: Au::points(10) },
            children: Vec::new(),
            payload: None,
            continues: at.is_some(),
            more: true,
        };
        // Two tokens taking turns, so that no page starts where the one before it did.
        let turn = at.map_or(0, |token| token.cursor + 1) % 2;
        let rest = Rest { token: Token::new(node.id(), None, turn, Vec::new()), appeal: Appeal::Perfect };
        Outcome::Placed { fragment: Arc::new(fragment), rest: Some(rest) }
    }
}

#[test]
fn a_layout_that_never_finishes_cannot_keep_the_pages_going() {
    let endless = Name::new("endless.thing");
    let name = endless.clone();
    let names = Names::new(28);
    let flow = names.flow.clone();
    let extra = Toy::plugin(&Name::new("endless"), &[&names.base], &[], move |r| {
        r.node(NodeSpec { name: name.clone(), content: Content::Leaf, groups: vec![flow.clone()] })?;
        r.layout(&name, Model::Block(Arc::new(Endless)))
    });
    let mut world = World::with(28, sheet(300, 200), vec![extra]);
    world.write(&["a", "b"]);
    let first = text_blocks(world.doc())[0];
    let op = Op::InsertNode {
        id: id(77, 1),
        kind: kind_id(&endless),
        shape: Shape::Leaf,
        pos: NodePos::After(first),
    };
    let (doc, _) = world.doc().apply(&op).unwrap();
    let mut pages = Paginator::new(Arc::clone(world.registry.layouts()), Policy::default(), sheet(300, 200));
    pages.update(&doc);
    assert!(pages.run(usize::MAX), "layout ends");
    assert!(pages.gave_up());
    assert!(pages.pages().len() < 100, "{} pages for a document of three small blocks", pages.pages().len());
    // A sound document is never cut off.
    world.settle();
    assert!(!world.pages.gave_up());
}

#[test]
fn a_layout_that_ignores_the_room_it_has_is_moved_to_the_next_page() {
    let rude = Name::new("rude.thing");
    let name = rude.clone();
    let names = Names::new(20);
    let flow = names.flow.clone();
    let extra = Toy::plugin(&Name::new("rude"), &[&names.base], &[], move |r| {
        r.node(NodeSpec { name: name.clone(), content: Content::Leaf, groups: vec![flow.clone()] })?;
        r.layout(&name, Model::Block(Arc::new(Rude)))
    });
    let mut world = World::with(20, sheet(300, 200), vec![extra]);
    world.write(&["a", "b", "c", "d", "e", "f"]);
    let last = *text_blocks(world.doc()).last().unwrap();
    let op =
        Op::InsertNode { id: id(77, 1), kind: kind_id(&rude), shape: Shape::Leaf, pos: NodePos::After(last) };
    let (doc, _) = world.doc().apply(&op).unwrap();
    let mut pages = Paginator::new(Arc::clone(world.registry.layouts()), Policy::default(), sheet(300, 200));
    pages.update(&doc);
    assert!(pages.run(usize::MAX));
    let room = pages.geometry().body().block;
    assert_eq!(pages.pages().len(), 2);
    assert!(pages.pages().iter().all(|page| page.body.size.block <= room), "nothing hangs over a page");
    assert_eq!(pages.pages()[1].body.children[0].fragment.node, id(77, 1));
}

#[test]
fn a_change_to_a_box_itself_is_a_change_of_the_whole_box() {
    let mut world = World::new(24, sheet(300, 400));
    world.write(&["a", "b", "c", "d"]);
    world.caret(1, 0);
    let wrap = world.names.wrap.clone();
    assert!(world.run(&wrap, &Args::new()));
    let before = world.doc().clone();
    let inside = text_blocks(&before)[1];
    let holder = before.parent_of(inside).unwrap();
    let size = before.node(holder).unwrap().summary().visible_nodes;
    let attr = Op::SetAttr {
        op: id(88, 1),
        node: holder,
        key: ed_testkit::level_key(&world.names),
        value: Some(int(5)),
    };
    let kind = Op::SetKind { op: id(88, 2), node: holder, kind: kind_id(&world.names.cell) };
    for op in [attr, kind] {
        let (after, _) = before.apply(&op).unwrap();
        check_changed(&before, &after);
        let changed = after.changed_since(&before).unwrap();
        assert!(changed.old_to - changed.from >= size, "the box and all it holds: {changed:?}");
    }
}

#[test]
fn a_layout_is_given_once_and_for_a_known_node() {
    let names = Names::new(15);
    let para = names.para.clone();
    let twice = Toy::plugin(&Name::new("twice"), &[&names.base], &[], move |r| {
        r.layout(&para, Model::Flow(Flow::default()))
    });
    let mut all = plugins(&names);
    all.push(twice);
    let refused = Registry::build(&all).unwrap_err();
    assert!(matches!(refused, RegisterError::DuplicateName { what: "layout", .. }), "{refused:?}");

    let nobody = Toy::plugin(&Name::new("nobody"), &[], &[], |r| {
        r.layout(&Name::new("no.such.node"), Model::Block(Arc::new(Stamp { height: Au::points(1) })))
    });
    let mut all = plugins(&names);
    all.push(nobody);
    let refused = Registry::build(&all).unwrap_err();
    assert!(matches!(refused, RegisterError::Unresolved { .. }), "{refused:?}");
}

#[test]
fn a_new_sheet_or_policy_makes_every_page_again() {
    let mut world = World::new(16, sheet(300, 200));
    let many: Vec<&str> = std::iter::repeat_n(LINE, 30).collect();
    world.write(&many);
    let narrow = world.settle().len();
    world.pages.set_geometry(sheet(500, 200));
    assert!(!world.pages.is_complete());
    let wide = world.settle().len();
    assert!(wide < narrow, "{wide} pages on the wide sheet, {narrow} on the narrow one");
    let before = world.pages.stats();
    world.pages.set_policy(Policy { widows: 3, ..Policy::default() });
    world.pages.update(world.editor.view());
    assert!(world.pages.run(usize::MAX));
    assert_eq!(since(before, world.pages.stats()).prepared, 30, "nothing kept from the old policy");
}

#[test]
fn blocks_a_view_folds_away_take_no_room_and_come_back_where_they_stood() {
    let mut world = World::new(31, sheet(300, 200));
    let many: Vec<&str> = std::iter::repeat_n(LINE, 60).collect();
    world.write(&many);
    let whole = world.settle();
    let shown: Vec<String> = whole.iter().map(show).collect();
    let blocks = text_blocks(world.doc());
    // Eighteen blocks in the middle are folded away: nothing in the document changes, every page is
    // made again, and the block after them stands where the first of them stood.
    let folded: BTreeSet<NodeId> = blocks[12..30].iter().copied().collect();
    let before = world.doc().clone();
    let stats = world.pages.stats();
    world.pages.set_folded(folded.clone());
    assert!(!world.pages.is_complete(), "the pages are made again");
    let fewer = world.settle();
    // From the page the first of them stood on: the pages before it are kept as they are.
    let (kept, made) = (page_of(&whole)[&blocks[12]], since(stats, world.pages.stats()).pages as usize);
    assert!(
        kept >= 2 && made == fewer.len() - kept,
        "{made} of {} pages made again, {kept} before",
        fewer.len()
    );
    assert_eq!(world.doc().state_hash(), before.state_hash());
    assert!(fewer.len() < whole.len(), "{} pages folded, {} whole", fewer.len(), whole.len());
    let (on, was_on) = (page_of(&fewer), page_of(&whole));
    assert!(folded.iter().all(|block| !on.contains_key(block)), "a folded block is on a page");
    assert_eq!(on[&blocks[30]], was_on[&blocks[12]]);
    assert_eq!(pieces(&fewer).len(), pieces(&whole).len() - 18, "everything else is there, once");
    // The same blocks asked for again cost nothing.
    let stats = world.pages.stats();
    world.pages.set_folded(folded.clone());
    assert!(world.pages.is_complete());
    assert_eq!(since(stats, world.pages.stats()).pages, 0);
    // An edit while they are folded: the pages kept are those a layout from nothing gives.
    world.caret(40, 2);
    world.type_text("a");
    world.settle();
    world.erase(40, 2, 3);
    world.settle();
    // Shown again, every page is what it was, to the last token; no paragraph is prepared again.
    let stats = world.pages.stats();
    world.pages.set_folded(BTreeSet::new());
    let back = world.settle();
    assert_eq!(back.iter().map(show).collect::<Vec<_>>(), shown);
    assert_eq!(since(stats, world.pages.stats()).prepared, 0, "what the nodes are inside was kept");
}

/// A plugin that says what a view may fold: a name that is a number means the block of text of
/// that number, counted from none, stays shown and the two blocks after it are left out; `last`
/// means the block of the document the last block of text stands in — a table —, unless it
/// stands in the document itself.
fn folding() -> Arc<dyn Plugin> {
    Toy::plugin(&Name::new("toy-folds"), &[], &[], |r| {
        r.folds(|doc, name| {
            let blocks = text_blocks(doc);
            // Or, by the name `last`, what holds the last block of text is left out whole.
            if name == "last" {
                let (root, mut holder) = (doc.root().id(), doc.parent_of(*blocks.last()?)?);
                while let Some(above) = doc.parent_of(holder).filter(|above| *above != root) {
                    holder = above;
                }
                return (holder != root).then(|| ed_api::Fold { shown: Vec::new(), left_out: vec![holder] });
            }
            let at: usize = name.parse().ok()?;
            let shown = vec![*blocks.get(at)?];
            Some(ed_api::Fold { shown, left_out: blocks.iter().skip(at + 1).take(2).copied().collect() })
        });
        Ok(())
    })
}

#[test]
fn a_view_passes_over_what_it_folded_and_opens_it_for_what_its_user_does_to_it() {
    use ed_engine::{Motion, View};
    let mut world = World::with(41, sheet(300, 400), vec![folding()]);
    world.write(&["zero", "one", "two", "three", "four"]);
    world.caret(1, 3);
    let (names, order) = (world.names.clone(), text_blocks(world.doc()));
    let mut view = View::new(world.editor, world.pages);
    view.layout(usize::MAX);
    let at = |view: &View| {
        let head = view.head().unwrap();
        (order.iter().position(|block| *block == head.node).unwrap(), head.offset)
    };
    let shown = |view: &mut View| {
        view.layout(usize::MAX);
        let on = page_of(view.pages().pages());
        order.iter().map(|block| on.contains_key(block)).collect::<Vec<_>>()
    };
    let block = |index: usize, more: Args| more.with("block", int(index));
    assert!(!view.fold("9", true), "no plugin knows a ninth block");
    assert!(view.fold("1", true));
    assert_eq!(
        (view.folded(), shown(&mut view)),
        (vec![Arc::from("1")], vec![true, true, false, false, true])
    );
    // By blocks and by lines the caret goes from the block before the fold to the one after, and
    // back. (Steps within a line are the text's own; the toy text has none.)
    assert!(view.press(Motion::BlockDown, false));
    assert_eq!(at(&view), (4, 0));
    assert!(view.press(Motion::BlockUp, false));
    assert_eq!(at(&view), (1, 0));
    assert!(view.press(Motion::Down, false));
    assert_eq!(at(&view).0, 4);
    assert!(view.press(Motion::Up, false));
    assert_eq!(at(&view).0, 1);
    // A change that is not the user's, inside the fold: it stays folded.
    view.edit(|editor| {
        editor.run(&names.caret, &block(2, Args::new().with("offset", int(0)))).unwrap();
        editor.run(&names.type_text, &Args::new().with("text", text("x"))).unwrap();
    });
    assert_eq!(view.editor().view().text(order[2]).unwrap(), "xtwo");
    assert_eq!((view.folded().len(), shown(&mut view)), (1, vec![true, true, false, false, true]));
    // The user's own command that only picks inside it leaves it folded; the next that changes
    // what was picked opens it.
    view.run(&names.pick, &block(3, Args::new().with("from", int(0)).with("to", int(2)))).unwrap();
    assert_eq!(view.folded().len(), 1);
    view.run(&names.erase, &Args::new()).unwrap();
    assert_eq!(view.editor().view().text(order[3]).unwrap(), "ree");
    assert_eq!((view.folded().len(), shown(&mut view)), (0, vec![true; 5]));
    // A fold whose name comes to mean nothing — here, a block number past the last — is forgotten.
    assert!(view.fold("4", true));
    view.edit(|editor| {
        editor.run(&names.caret, &block(4, Args::new().with("offset", int(0)))).unwrap();
        editor.run(&names.drop_block, &Args::new()).unwrap();
    });
    assert_eq!((text_blocks(view.editor().view()).len(), view.folded().len()), (4, 0));
    // A fold may leave out something that holds blocks of text — a table: the text in it is
    // passed over like any other that is folded.
    assert!(!view.fold("last", true), "the last block stands in the document itself");
    view.run(&names.caret, &block(3, Args::new().with("offset", int(0)))).unwrap();
    view.run(&names.add_table, &Args::new()).unwrap();
    let all = text_blocks(view.editor().view());
    let inside = *all.last().unwrap();
    assert!(view.fold("last", true));
    assert!(view.folds_away(inside) && !view.folds_away(all[0]));
    assert!(view.press(Motion::DocStart, false) && view.press(Motion::DocEnd, false));
    assert!(!view.folds_away(view.head().unwrap().node), "the text ends before the table for the keys");
    view.layout(usize::MAX);
    assert!(!page_of(view.pages().pages()).contains_key(&inside));
}

#[test]
fn a_sheet_that_starts_at_the_right_puts_the_start_of_every_box_at_the_right() {
    for rtl in [false, true] {
        let geometry = Geometry { start: Au::points(30), rtl, ..sheet(300, 400) };
        let mut world = World::new(11, geometry);
        world.write(&["one", "two"]);
        let wrap = world.names.wrap.clone();
        assert!(world.run(&wrap, &Args::new()));
        let pages = world.settle();
        let list = ed_layout::paint(&pages[0], &geometry);
        let boxes: Vec<(i32, i32, i32)> = list
            .items
            .iter()
            .map(|item| match item {
                ed_api::display::Item::Fill { rect, .. } => (rect.x.0 / 64, rect.y.0 / 64, rect.width.0 / 64),
                _ => panic!("the toy text draws boxes"),
            })
            .collect();
        // The body is 260 wide between a margin of 30 where lines start and one of 10 where they end. The
        // second paragraph is in a box that leaves 12 empty where lines start.
        let expected = if rtl { [(10, 10, 260), (10, 30, 248)] } else { [(30, 10, 260), (42, 30, 248)] };
        assert_eq!(boxes, expected, "rtl: {rtl}");
    }
}

#[test]
fn text_inside_a_table_is_found_by_its_place_and_by_a_click() {
    let geometry = sheet(300, 200);
    let mut world = World::new(13, geometry);
    world.write(&["a", "a", "a", "a"]);
    let table = world.names.add_table.clone();
    assert!(world.run(&table, &Args::new()));
    world.caret(4, 0);
    world.type_text(&[LINE; 8].join(" "));
    world.caret(5, 0);
    world.type_text("short");
    let pages = world.settle();
    assert!(pages.len() >= 2);
    let slowly = |at: ed_layout::Hit| {
        pages
            .iter()
            .enumerate()
            .find_map(|(number, page)| Some((number, ed_layout::caret(page, &geometry, at)?)))
    };
    let mut on_pages = Vec::new();
    for node in text_blocks(world.doc()) {
        let len = world.doc().text(node).unwrap().chars().count() as u64;
        for offset in [0, len] {
            let at = ed_layout::Hit { node, offset, affinity: ed_base::Affinity::After };
            let (number, found) = world.pages.caret(at).unwrap();
            assert_eq!(slowly(at), Some((number, found)), "{at:?}");
            // A click in the middle of that box finds the same node, also beside another cell.
            let (x, y) = (Au(found.x.0 + found.width.0 / 2), Au(found.y.0 + found.height.0 / 2));
            assert_eq!(ed_layout::hit(&pages[number], &geometry, x, y).unwrap().node, node);
            on_pages.push(number);
        }
    }
    assert!(on_pages.contains(&0) && on_pages.iter().any(|number| *number > 0));
    // A click in the margin goes to the text at that height, in the nearer cell.
    let cells: Vec<NodeId> = text_blocks(world.doc())[4..6].to_vec();
    let side = |cell: NodeId| {
        world
            .pages
            .caret(ed_layout::Hit { node: cell, offset: 0, affinity: ed_base::Affinity::After })
            .unwrap()
            .1
    };
    let (left, right) = (side(cells[0]), side(cells[1]));
    assert!(left.x < right.x && left.y == right.y);
    let y = Au(left.y.0 + 64);
    assert_eq!(ed_layout::hit(&pages[0], &geometry, Au::ZERO, y).unwrap().node, cells[0]);
    assert_eq!(ed_layout::hit(&pages[0], &geometry, Au::points(299), y).unwrap().node, cells[1]);
    // A node that is nowhere has no pages.
    assert_eq!(world.pages.pages_of(id(99, 99)), 0..0);
}

#[test]
fn moving_down_stays_in_the_column_under_the_caret() {
    let geometry = sheet(300, 400);
    let mut world = World::new(13, geometry);
    world.write(&["above", "under"]);
    world.caret(0, 0);
    let table = world.names.add_table.clone();
    assert!(world.run(&table, &Args::new()));
    // Two paragraphs in the first cell, one in the cell beside it, and one paragraph under the table.
    world.caret(1, 0);
    world.type_text("one");
    world.split();
    world.type_text("two");
    let pages = world.settle();
    let order = text_blocks(world.doc());
    let (left_one, left_two, right) = (order[1], order[2], order[3]);
    let under = *order.last().unwrap();
    let hit = |node: NodeId| ed_layout::Hit { node, offset: 0, affinity: ed_base::Affinity::After };
    let at = |node: NodeId| world.pages.caret(hit(node)).unwrap().1;
    assert!(at(left_one).y == at(right).y && at(left_one).x < at(right).x);
    let step = |from: NodeId, x: Au, down: bool| {
        ed_layout::line_step(&pages[0], &geometry, at(from), x, down).map(|found| found.node)
    };
    // Down from the first paragraph of the left cell: the one under it, not the cell beside it.
    let x = Au(at(left_one).x.0 + 64);
    assert_eq!(step(left_one, x, true), Some(left_two));
    // From the cell beside it: the cell under that one, although a line in the left column starts higher.
    let beside = Au(at(right).x.0 + 64);
    assert!(at(left_two).y < at(order[5]).y);
    assert_eq!(step(right, beside, true), Some(order[5]));
    assert_eq!(step(left_two, x, false), Some(left_one));
    assert_eq!((step(under, x, false), step(under, beside, false)), (Some(order[4]), Some(order[5])));
    assert_eq!(step(order[0], x, false), None);
    // The first and the last line of the page.
    let edge = |first: bool| ed_layout::line_edge(&pages[0], &geometry, x, first).map(|found| found.node);
    assert_eq!((edge(true), edge(false)), (Some(order[0]), Some(under)));
    assert_eq!(ed_layout::text_nodes(&pages[0], &geometry).len(), order.len());
}

#[test]
fn labels_are_worked_out_for_the_blocks_inside_blocks_too() {
    let mut world = World::new(13, sheet(300, 200));
    world.write(&["a", "a"]);
    let table = world.names.add_table.clone();
    assert!(world.run(&table, &Args::new()));
    let mut layouts = ed_layout::Layouts::new();
    assert_eq!(layouts.labels(world.doc()).len(), 0);
    // Every block of text is labelled with its place among its siblings.
    layouts.label(Arc::new(|children| {
        let label = |(at, child): (usize, &Arc<ed_model::Node>)| {
            matches!(child.body(), ed_model::Body::Inline(_)).then(|| Arc::from(at.to_string()))
        };
        children.iter().enumerate().map(label).collect()
    }));
    let labels = layouts.labels(world.doc());
    let blocks = text_blocks(world.doc());
    assert!(blocks.len() > 3, "the table brought blocks of its own");
    for block in &blocks {
        assert!(labels.contains_key(block), "{block:?} has no label");
    }
    assert_eq!(labels.len(), blocks.len());
}
