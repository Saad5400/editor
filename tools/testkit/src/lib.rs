//! A toy set of plugins whose every name is drawn from a seed, so no core test can lean on a real name.

pub mod layout;

use std::sync::Arc;

use ed_api::layout::{Au, Flow, Keep, Model, Rules};
use ed_api::{
    Applied, Args, AttrSpec, Change, CommandError, Content, Name, NodeSpec, Origin, Plugin, PluginState,
    Problem, PropSpec, RegisterError, Registrar, Scope, Selection, Touched, Tx, ValueType, attr_key, kind_id,
    prop_key, range_kind,
};
use ed_base::ElemId;
use ed_model::{
    Anchor, AttrValue, Axis, Body, Document, Fail, Node, NodeId, NodePos, Op, Outcome, Side, TextProps,
};

/// The longest text the toy title node accepts, in UTF-16 units.
pub const TITLE_MAX: u64 = 24;

const LETTERS: &[char] = &['a', 'k', 'q', 'x', 'z', 'م', 'ع', 'ق', 'Ж', 'ß', '7', '_', '.', '-'];

/// Every name the toy plugins use. Tests reach nodes and commands through these, never through literals.
#[derive(Clone, Debug)]
pub struct Names {
    pub base: Name,
    pub title: Name,
    pub marks: Name,
    pub boxes: Name,
    pub table: Name,
    pub notes: Name,
    pub root: Name,
    pub para: Name,
    pub head: Name,
    pub quote: Name,
    pub grid: Name,
    pub cell: Name,
    pub flow: Name,
    pub level: Name,
    pub bold: Name,
    pub link: Name,
    pub note: Name,
    pub type_text: Name,
    pub erase: Name,
    pub split: Name,
    pub caret: Name,
    pub pick: Name,
    pub retitle: Name,
    pub mark: Name,
    pub set_link: Name,
    pub wrap: Name,
    pub unwrap: Name,
    pub drop_block: Name,
    pub add_table: Name,
    pub add_note: Name,
    pub atom: Name,
    pub add_atom: Name,
    pub stamp: Name,
    pub add_stamp: Name,
}

struct Draw(u64);

impl Draw {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// A name no earlier call returned: the running number at the end keeps them apart.
    fn name(&mut self, number: usize) -> Name {
        let mut text = String::new();
        for _ in 0..6 {
            let pick = usize::try_from(self.next() % 14).unwrap_or(0);
            text.extend(LETTERS.get(pick));
        }
        Name::new(&format!("{text}{number}"))
    }
}

impl Names {
    pub fn new(seed: u64) -> Self {
        let mut draw = Draw(seed);
        let mut number = 0usize;
        let mut next = || {
            number = number.saturating_add(1);
            draw.name(number)
        };
        Self {
            base: next(),
            title: next(),
            marks: next(),
            boxes: next(),
            table: next(),
            notes: next(),
            root: next(),
            para: next(),
            head: next(),
            quote: next(),
            grid: next(),
            cell: next(),
            flow: next(),
            level: next(),
            bold: next(),
            link: next(),
            note: next(),
            type_text: next(),
            erase: next(),
            split: next(),
            caret: next(),
            pick: next(),
            retitle: next(),
            mark: next(),
            set_link: next(),
            wrap: next(),
            unwrap: next(),
            drop_block: next(),
            add_table: next(),
            add_note: next(),
            atom: next(),
            add_atom: next(),
            stamp: next(),
            add_stamp: next(),
        }
    }
}

type Register = dyn Fn(&mut Registrar<'_>) -> Result<(), RegisterError> + Send + Sync;

/// A plugin made of an id, its dependencies and a registration function.
pub struct Toy {
    pub id: Name,
    pub requires: Vec<Name>,
    pub after: Vec<Name>,
    register: Box<Register>,
}

impl Toy {
    pub fn plugin<F>(id: &Name, requires: &[&Name], after: &[&Name], register: F) -> Arc<dyn Plugin>
    where
        F: Fn(&mut Registrar<'_>) -> Result<(), RegisterError> + Send + Sync + 'static,
    {
        Arc::new(Self {
            id: id.clone(),
            requires: requires.iter().map(|name| (*name).clone()).collect(),
            after: after.iter().map(|name| (*name).clone()).collect(),
            register: Box::new(register),
        })
    }
}

impl core::fmt::Debug for Toy {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Toy").field("id", &self.id).finish_non_exhaustive()
    }
}

impl Plugin for Toy {
    fn id(&self) -> Name {
        self.id.clone()
    }

    fn requires(&self) -> Vec<Name> {
        self.requires.clone()
    }

    fn after(&self) -> Vec<Name> {
        self.after.clone()
    }

    fn register(&self, r: &mut Registrar<'_>) -> Result<(), RegisterError> {
        (self.register)(r)
    }
}

/// The text nodes a reader can see, in reading order.
pub fn text_blocks(doc: &Document) -> Vec<NodeId> {
    let mut found = Vec::new();
    let mut stack: Vec<Arc<Node>> = vec![Arc::clone(doc.root())];
    while let Some(node) = stack.pop() {
        if !node.is_live() || ed_api::is_hidden(&node) {
            continue;
        }
        match node.body() {
            Body::Leaf => {}
            Body::Inline(_) => found.push(node.id()),
            Body::Blocks(children) => {
                let before = stack.len();
                stack.extend(children.iter().map(|child| Arc::clone(child.node())));
                if let Some(added) = stack.get_mut(before..) {
                    added.reverse();
                }
            }
            Body::Grid(grid) => {
                let before = stack.len();
                for row in grid.rows().filter(|row| row.is_live()) {
                    for col in grid.cols().filter(|col| col.is_live()) {
                        stack.extend(grid.cell(row.id(), col.id()).map(Arc::clone));
                    }
                }
                if let Some(added) = stack.get_mut(before..) {
                    added.reverse();
                }
            }
        }
    }
    found
}

/// How many characters a reader can see.
pub fn visible_chars(doc: &Document) -> usize {
    let count = |id: NodeId| doc.text(id).map_or(0, |text| text.chars().count());
    text_blocks(doc).into_iter().map(count).fold(0, usize::saturating_add)
}

/// The toy notes plugin's local state: a count kept up to date on every change of the view.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Counted {
    pub chars: usize,
    /// Changes made on this editor: commands, undo and redo.
    pub own: u64,
}

impl PluginState for Counted {
    fn apply(&self, change: &Change<'_>) -> Option<Arc<dyn PluginState>> {
        let own = self.own.saturating_add(u64::from(change.origin != Origin::Remote));
        Some(Arc::new(Self { chars: visible_chars(change.after), own }))
    }
}

fn block_at(tx: &Tx<'_>, args: &Args) -> Result<NodeId, CommandError> {
    let index = usize::try_from(args.int("block")?).map_err(|_| Fail::Invalid)?;
    Ok(*text_blocks(tx.doc()).get(index).ok_or(Fail::Invalid)?)
}

fn offset(args: &Args, key: &str) -> Result<u64, CommandError> {
    Ok(u64::try_from(args.int(key)?).map_err(|_| Fail::Invalid)?)
}

fn utf16(text: &str) -> u64 {
    u64::try_from(text.encode_utf16().count()).unwrap_or(u64::MAX)
}

/// UTF-16 width of the character that ends at `offset` of a text node.
fn width_before(doc: &Document, node: NodeId, offset: u64) -> Option<u64> {
    let mut seen = 0u64;
    for c in doc.text(node)?.chars() {
        let width = u64::try_from(c.len_utf16()).ok()?;
        seen = seen.saturating_add(width);
        if seen == offset {
            return Some(width);
        }
    }
    None
}

fn is_text(doc: &Document, id: NodeId) -> bool {
    doc.node(id).is_some_and(|node| matches!(node.body(), Body::Inline(_)))
}

fn problems(tx: &Tx<'_>) -> Vec<Problem> {
    match tx.touched() {
        Touched::All => tx.schema().problems(tx.doc()),
        Touched::Nodes(nodes) => tx.schema().problems_in(tx.doc(), nodes.iter().copied()),
    }
}

fn base(names: &Names) -> Arc<dyn Plugin> {
    let n = names.clone();
    Toy::plugin(&names.base, &[], &[], move |r| {
        let para =
            r.node(NodeSpec { name: n.para.clone(), content: Content::Text, groups: vec![n.flow.clone()] })?;
        let children = vec![n.flow.clone()];
        r.node(NodeSpec {
            name: n.root.clone(),
            content: Content::Blocks { children, min: 1 },
            groups: vec![],
        })?;
        r.root(&n.root)?;
        r.layout(&n.root, Model::Flow(Flow::default()))?;
        let rules = |node: &Node| Rules {
            keep: Keep { together: layout::chars_of(node).first() == Some(&'_'), ..Keep::default() },
            space_before: Au::ZERO,
            space_after: Au::points(6),
        };
        let text = layout::Text { height: Au::points(14), rules: Box::new(rules) };
        r.layout(&n.para, Model::Block(Arc::new(text)))?;
        r.command(&n.caret, |tx, args| {
            let block = block_at(tx, args)?;
            tx.place_caret(block, offset(args, "offset")?)?;
            Ok(Applied::Yes)
        })?;
        r.command(&n.pick, |tx, args| {
            let block = block_at(tx, args)?;
            let (from, to) = (offset(args, "from")?, offset(args, "to")?);
            let anchor = tx.doc().anchor_at(block, from, Side::Before).ok_or(Fail::Invalid)?;
            let head = tx.doc().anchor_at(block, to, Side::After).ok_or(Fail::Invalid)?;
            tx.select(Some(Selection { anchor, head }));
            Ok(Applied::Yes)
        })?;
        r.command(&n.type_text, |tx, args| {
            let text = args.str("text")?;
            let Some((node, from, to)) = tx.span() else {
                return Ok(Applied::NotApplicable);
            };
            tx.delete_text(node, from, to)?;
            tx.insert_text(node, from, text, TextProps::Inherit)?;
            tx.place_caret(node, from.saturating_add(utf16(text)))?;
            Ok(Applied::Yes)
        })?;
        r.command(&n.erase, |tx, _| {
            let Some((node, from, to)) = tx.span() else {
                return Ok(Applied::NotApplicable);
            };
            if to > from {
                tx.delete_text(node, from, to)?;
                tx.place_caret(node, from)?;
            } else if let Some(width) = width_before(tx.doc(), node, from) {
                let start = from.saturating_sub(width);
                tx.delete_text(node, start, from)?;
                tx.place_caret(node, start)?;
            } else {
                let before = tx.doc().slot_of(node).and_then(|slot| slot.prev_live);
                let Some(left) = before.filter(|left| is_text(tx.doc(), *left)) else {
                    return Ok(Applied::NotApplicable);
                };
                let end = tx.doc().text_len(left).ok_or(Fail::Invalid)?;
                tx.join(node)?;
                tx.place_caret(left, end)?;
            }
            Ok(Applied::Yes)
        })?;
        r.command(&n.split, |tx, _| {
            let Some((node, at)) = tx.head() else {
                return Ok(Applied::NotApplicable);
            };
            let new = tx.split(node, at)?;
            tx.place_caret(new, 0)?;
            Ok(Applied::Yes)
        })?;
        r.command(&n.drop_block, |tx, _| {
            let Some((node, _)) = tx.head() else {
                return Ok(Applied::NotApplicable);
            };
            let outcome = tx.delete_node(node)?;
            Ok(if outcome == Outcome::Applied { Applied::Yes } else { Applied::NotApplicable })
        })?;
        // A node left with fewer children than its kind needs gets empty paragraphs.
        r.normaliser(0, move |tx| {
            for problem in problems(tx) {
                if let Problem::TooFew { node, .. } = problem {
                    tx.insert_node(para, NodePos::FirstIn(node))?;
                }
            }
            Ok(())
        });
        Ok(())
    })
}

fn title(names: &Names) -> Arc<dyn Plugin> {
    let n = names.clone();
    Toy::plugin(&names.title, &[&names.base], &[], move |r| {
        let para = kind_id(&n.para);
        let head =
            r.node(NodeSpec { name: n.head.clone(), content: Content::Text, groups: vec![n.flow.clone()] })?;
        let on = Scope::Only(vec![n.head.clone()]);
        let level = r.attr(AttrSpec { name: n.level.clone(), value: ValueType::Int, on })?;
        // A title stays with what follows it; every fourth level starts a new page.
        let rules = move |node: &Node| {
            let new_page =
                matches!(node.attr(level), Some(AttrValue::Int(level)) if level.rem_euclid(4) == 3);
            Rules {
                keep: Keep { with_next: true, break_before: new_page, together: false },
                space_before: Au::points(12),
                space_after: Au::points(4),
            }
        };
        let text = layout::Text { height: Au::points(22), rules: Box::new(rules) };
        r.layout(&n.head, Model::Block(Arc::new(text)))?;
        r.command(&n.retitle, move |tx, args| {
            let Some((node, _)) = tx.head() else {
                return Ok(Applied::NotApplicable);
            };
            let kind = tx.doc().node(node).map(|found| found.kind());
            if kind == Some(para) {
                tx.set_kind(node, head)?;
                tx.set_attr(node, level, Some(AttrValue::Int(args.int("level")?)))?;
            } else if kind == Some(head) {
                tx.set_attr(node, level, None)?;
                tx.set_kind(node, para)?;
            } else {
                return Ok(Applied::NotApplicable);
            }
            Ok(Applied::Yes)
        })?;
        // A level left on a node that is no longer a title is cleared by the server. On the user's own
        // machine the schema refuses the command instead.
        r.normaliser(0, move |tx| {
            if !tx.is_commit() {
                return Ok(());
            }
            for problem in problems(tx) {
                if let Problem::Attr { node, key } = problem
                    && key == level
                {
                    tx.set_attr(node, level, None)?;
                }
            }
            Ok(())
        });
        r.filter(0, move |tx| {
            let all;
            let nodes: Vec<NodeId> = match tx.touched() {
                Touched::Nodes(nodes) => nodes.iter().copied().collect(),
                Touched::All => {
                    all = text_blocks(tx.doc());
                    all
                }
            };
            let long = |id: &NodeId| {
                let is_head = tx.doc().node(*id).is_some_and(|node| node.is_live() && node.kind() == head);
                is_head && tx.doc().text_len(*id).is_some_and(|len| len > TITLE_MAX)
            };
            if nodes.iter().any(long) { Err(Arc::from("title too long")) } else { Ok(()) }
        });
        Ok(())
    })
}

fn marks(names: &Names) -> Arc<dyn Plugin> {
    let n = names.clone();
    Toy::plugin(&names.marks, &[&names.base], &[], move |r| {
        let spec = |name: &Name, value, inherits, on| PropSpec { name: name.clone(), value, inherits, on };
        let bold = r.prop(spec(&n.bold, ValueType::Bool, true, Scope::Everywhere))?;
        let only = Scope::Only(vec![n.para.clone()]);
        let link = r.prop(spec(&n.link, ValueType::Str, false, only))?;
        // A link on text that is no longer in a paragraph is cleared by the server. On the user's own
        // machine the schema refuses the command instead.
        r.normaliser(0, move |tx| {
            if !tx.is_commit() {
                return Ok(());
            }
            for problem in problems(tx) {
                let Problem::Prop { node, prop, .. } = problem else { continue };
                let Some(found) = tx.doc().node(node).filter(|_| prop == link) else { continue };
                let Body::Inline(runs) = found.body() else { continue };
                let mut elems = ed_base::IdRangeSet::new();
                for run in runs.iter().filter(|run| run.is_live() && run.props().get(link).is_some()) {
                    let end = run.start().saturating_add(run.len());
                    elems.insert(ed_base::IdRange { actor: run.actor(), start: run.start(), end });
                }
                tx.push(Op::SetPropsOn { elems, changes: vec![(link, None)] })?;
            }
            Ok(())
        });
        // An object inside a line: one placeholder character whose property says what it is. Text typed
        // next to it does not take the property.
        let atom = r.prop(spec(&n.atom, ValueType::Str, false, Scope::Everywhere))?;
        r.command(&n.add_atom, move |tx, args| {
            let Some((node, at)) = tx.head() else {
                return Ok(Applied::NotApplicable);
            };
            let what = AttrValue::Str(Arc::from(args.str("what")?));
            let props = ed_model::Props::default().with(&[(atom, Some(what))]);
            tx.insert_text(node, at, "\u{FFFC}", TextProps::Set(props))?;
            tx.place_caret(node, at.saturating_add(1))?;
            Ok(Applied::Yes)
        })?;
        r.command(&n.mark, move |tx, _| {
            let Some((node, from, to)) = tx.span().filter(|(_, from, to)| to > from) else {
                return Ok(Applied::NotApplicable);
            };
            let ids = tx.doc().ids_between(node, from, to).ok_or(Fail::Invalid)?;
            let first = ids.iter().next().and_then(|range| tx.doc().char_props(range).into_iter().next());
            let on = first.is_some_and(|(_, props)| props.get(bold).is_some());
            tx.set_props(node, from, to, vec![(bold, (!on).then_some(AttrValue::Bool(true)))])?;
            Ok(Applied::Yes)
        })?;
        r.command(&n.set_link, move |tx, args| {
            let Some((node, from, to)) = tx.span().filter(|(_, from, to)| to > from) else {
                return Ok(Applied::NotApplicable);
            };
            let url = AttrValue::Str(Arc::from(args.str("url")?));
            tx.set_props(node, from, to, vec![(link, Some(url))])?;
            Ok(Applied::Yes)
        })?;
        Ok(())
    })
}

fn boxes(names: &Names) -> Arc<dyn Plugin> {
    let n = names.clone();
    Toy::plugin(&names.boxes, &[&names.base], &[], move |r| {
        let children = vec![n.flow.clone()];
        let content = Content::Blocks { children, min: 1 };
        let quote = r.node(NodeSpec { name: n.quote.clone(), content, groups: vec![n.flow.clone()] })?;
        r.layout(&n.quote, Model::Flow(Flow { start: Au::points(12), end: Au::ZERO }))?;
        let groups = vec![n.flow.clone()];
        let stamp = r.node(NodeSpec { name: n.stamp.clone(), content: Content::Leaf, groups })?;
        r.layout(&n.stamp, Model::Block(Arc::new(layout::Stamp { height: Au::points(60) })))?;
        r.command(&n.add_stamp, move |tx, _| {
            let Some((node, _)) = tx.head() else {
                return Ok(Applied::NotApplicable);
            };
            tx.insert_node(stamp, NodePos::After(node))?;
            Ok(Applied::Yes)
        })?;
        r.command(&n.wrap, move |tx, _| {
            let Some((node, _)) = tx.head() else {
                return Ok(Applied::NotApplicable);
            };
            let holder = tx.insert_node(quote, NodePos::After(node))?;
            tx.push(Op::Move { node, pos: NodePos::FirstIn(holder) })?;
            Ok(Applied::Yes)
        })?;
        r.command(&n.unwrap, move |tx, _| {
            let Some((node, _)) = tx.head() else {
                return Ok(Applied::NotApplicable);
            };
            let parent = tx.doc().parent_of(node).and_then(|id| tx.doc().node(id));
            let Some(parent) = parent.filter(|parent| parent.kind() == quote) else {
                return Ok(Applied::NotApplicable);
            };
            tx.push(Op::Move { node, pos: NodePos::After(parent.id()) })?;
            let left = tx.doc().node(parent.id()).and_then(|found| match found.body() {
                Body::Blocks(children) => Some(children.iter().any(|child| child.node().is_live())),
                _ => None,
            });
            if left == Some(false) {
                tx.delete_node(parent.id())?;
            }
            Ok(Applied::Yes)
        })?;
        Ok(())
    })
}

fn table(names: &Names) -> Arc<dyn Plugin> {
    let n = names.clone();
    Toy::plugin(&names.table, &[&names.base], &[&names.boxes], move |r| {
        let children = vec![n.flow.clone()];
        r.node(NodeSpec {
            name: n.cell.clone(),
            content: Content::Blocks { children, min: 1 },
            groups: vec![],
        })?;
        let content = Content::Grid { cell: n.cell.clone(), child: n.para.clone() };
        let grid = r.node(NodeSpec { name: n.grid.clone(), content, groups: vec![n.flow.clone()] })?;
        r.layout(&n.cell, Model::Flow(Flow { start: Au::points(2), end: Au::points(2) }))?;
        r.layout(&n.grid, Model::Block(Arc::new(layout::Table { space: Au::points(8) })))?;
        r.command(&n.add_table, move |tx, _| {
            let Some((node, _)) = tx.head() else {
                return Ok(Applied::NotApplicable);
            };
            let id = tx.insert_node(grid, NodePos::After(node))?;
            let mut lines: Vec<(Axis, ElemId)> = Vec::new();
            for axis in [Axis::Row, Axis::Col] {
                let mut after = None;
                for _ in 0..2 {
                    let line = tx.fresh(1)?;
                    tx.push(Op::InsertLine { axis, id: line, grid: id, after })?;
                    after = Some(line);
                    lines.push((axis, line));
                }
            }
            let of = |axis| lines.iter().filter(move |(found, _)| *found == axis).map(|(_, line)| *line);
            for row in of(Axis::Row) {
                for col in of(Axis::Col) {
                    tx.push(Op::Materialise { grid: id, row, col })?;
                }
            }
            Ok(Applied::Yes)
        })?;
        Ok(())
    })
}

fn notes(names: &Names) -> Arc<dyn Plugin> {
    let n = names.clone();
    Toy::plugin(&names.notes, &[], &[&names.marks], move |r| {
        let kind = r.range(&n.note)?;
        r.command(&n.add_note, move |tx, _| {
            let Some((node, from, to)) = tx.span().filter(|(_, from, to)| to > from) else {
                return Ok(Applied::NotApplicable);
            };
            let start = tx.doc().anchor_at(node, from, Side::Before).ok_or(Fail::Invalid)?;
            let end = tx.doc().anchor_at(node, to, Side::After).ok_or(Fail::Invalid)?;
            let id = tx.fresh(1)?;
            tx.push(Op::PutRange { id, kind, start, end, data: None })?;
            Ok(Applied::Yes)
        })?;
        r.state(|doc| Arc::new(Counted { chars: visible_chars(doc), own: 0 }));
        Ok(())
    })
}

/// The six toy plugins, in an order that is not their dependency order.
pub fn plugins(names: &Names) -> Vec<Arc<dyn Plugin>> {
    vec![notes(names), table(names), boxes(names), marks(names), title(names), base(names)]
}

/// A document holding one empty paragraph, with fixed ids so every replica starts from the same state.
pub fn blank(names: &Names, root: NodeId, first: NodeId) -> Option<Document> {
    let doc = Document::new(root, kind_id(&names.root));
    let op = Op::InsertNode {
        id: first,
        kind: kind_id(&names.para),
        shape: ed_model::Shape::Inline,
        pos: NodePos::FirstIn(root),
    };
    doc.apply(&op).ok().map(|(doc, _)| doc)
}

/// Handles of the toy names, for assertions.
pub fn handles(
    names: &Names,
) -> (ed_model::KindId, ed_model::KindId, ed_model::PropKey, ed_model::RangeKind) {
    (kind_id(&names.para), kind_id(&names.head), prop_key(&names.bold, true), range_kind(&names.note))
}

/// The handle of the toy level attribute.
pub fn level_key(names: &Names) -> ed_model::AttrKey {
    attr_key(&names.level)
}

/// An anchor at the start of a text node, for tests that set a selection by hand.
pub fn start_of(node: NodeId) -> Anchor {
    Anchor::Start(node)
}
