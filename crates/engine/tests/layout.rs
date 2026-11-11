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

use std::collections::BTreeMap;
use std::sync::Arc;

use ed_api::{Args, Content, Name, NodeSpec, Plugin, RegisterError, Registry, kind_id};
use ed_base::{ActorId, ElemId};
use ed_engine::{Editor, Ran, Replica};
use ed_layout::{Au, Flow, Fragment, Geometry, Model, Page, Paginator, Policy, Stats};
use ed_model::{AllowAll, AttrValue, Body, Document, Node, NodeId, NodePos, Op, Shape};
use ed_testkit::layout::{LinePiece, Stamp};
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
        fresh.update(self.editor.view());
        assert!(fresh.run(usize::MAX));
        let (kept, made) = (self.pages.pages(), fresh.pages());
        assert_eq!(kept.len(), made.len(), "page count differs from a layout from nothing");
        for (number, (kept, made)) in kept.iter().zip(made).enumerate() {
            assert_eq!(show(kept), show(made), "page {number} differs from a layout from nothing");
        }
        check_cover(self.editor.view(), made);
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
/// its lines from first to last and its characters from first to last.
fn check_cover(doc: &Document, pages: &[Page]) {
    let mut seen: BTreeMap<NodeId, (u32, u32)> = BTreeMap::new();
    for (_, node, piece) in pieces(pages) {
        let (line, chars) = seen.entry(node).or_insert((0, 0));
        assert_eq!(piece.first_line, *line, "lines of {node:?} out of order");
        assert_eq!(piece.chars.0, *chars, "characters of {node:?} out of order");
        assert!(piece.lines > 0, "an empty piece of {node:?}");
        *line += piece.lines;
        *chars = piece.chars.1;
    }
    let blocks = text_blocks(doc);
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
fn listing(node: &Arc<Node>, at: &mut u64, out: &mut Vec<(u64, u64, NodeId, u128)>) {
    if !node.is_live() {
        return;
    }
    let size = node.summary().visible_nodes;
    out.push((*at, size, node.id(), node.content_hash()));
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
    let find = |list: &[(u64, u64, NodeId, u128)], at: u64| list.iter().find(|entry| entry.0 == at).copied();
    for (at, size, id, hash) in was {
        if at + size < changed.from {
            assert_eq!(find(&now, at), Some((at, size, id, hash)), "a node before the change differs");
        } else if at < changed.from {
            assert_eq!(find(&now, at).map(|entry| entry.2), Some(id), "a node around the change differs");
        } else if at >= changed.old_to {
            let moved = at.saturating_add_signed(shift);
            assert_eq!(find(&now, moved), Some((moved, size, id, hash)), "a node after the change differs");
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
