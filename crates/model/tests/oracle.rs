//! Random operations applied to the real document and to a naive reference model must agree.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::too_many_lines,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::type_complexity,
    clippy::single_match_else,
    clippy::unreachable,
    reason = "test code"
)]

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use ed_base::{ActorId, ElemId, IdRange, IdRangeSet};
use ed_model::{
    Anchor, AttrKey, AttrValue, Axis, Body, Document, Fail, KindId, Node, NodePos, Op, Outcome, PropChange,
    PropKey, Props, RangeKind, Role, Rules, Shape, Side, TextProps, Txn, cell_child_id, cell_id,
};
use proptest::prelude::*;
use proptest::sample::Index;

type Id = ElemId;

/// Number of random cases: `ED_CASES` if set, for long soak runs.
fn cases(default: u32) -> u32 {
    std::env::var("ED_CASES").ok().and_then(|value| value.parse().ok()).unwrap_or(default)
}

#[derive(Clone, PartialEq, Debug)]
struct Ch {
    id: Id,
    c: char,
    del: BTreeSet<Id>,
    props: BTreeMap<u32, AttrValue>,
}

#[derive(Clone, Debug)]
struct ONode {
    kind: u32,
    kind_writer: Option<Id>,
    shape: Shape,
    parent: Option<Id>,
    children: Vec<Id>,
    text: Vec<Ch>,
    del: BTreeSet<Id>,
    merged: Option<(Id, Id, Anchor)>,
    attrs: BTreeMap<u32, (Option<AttrValue>, Id)>,
    grid: OGrid,
    cell_of: Option<(Id, Id)>,
}

type OLine = (Id, BTreeSet<Id>);

#[derive(Clone, Debug, Default)]
struct OGrid {
    rows: Vec<OLine>,
    cols: Vec<OLine>,
    cells: BTreeMap<(Id, Id), Id>,
    regions: BTreeMap<Id, ([Id; 4], BTreeSet<Id>)>,
}

impl OGrid {
    fn lines(&mut self, row: bool) -> &mut Vec<OLine> {
        if row { &mut self.rows } else { &mut self.cols }
    }

    /// Inclusive index ranges (rows, columns) of a region.
    fn extent(&self, [r1, c1, r2, c2]: [Id; 4]) -> [(usize, usize); 2] {
        let at = |lines: &[OLine], id: Id| lines.iter().position(|(line, _)| *line == id).unwrap();
        let (a, b) = (at(&self.rows, r1), at(&self.rows, r2));
        let (c, d) = (at(&self.cols, c1), at(&self.cols, c2));
        [(a.min(b), a.max(b)), (c.min(d), c.max(d))]
    }

    fn live_regions_overlap(&self) -> bool {
        let live: Vec<[(usize, usize); 2]> = self
            .regions
            .values()
            .filter(|(_, del)| del.is_empty())
            .map(|(corners, _)| self.extent(*corners))
            .collect();
        let cross = |x: (usize, usize), y: (usize, usize)| x.0 <= y.1 && y.0 <= x.1;
        live.iter()
            .enumerate()
            .any(|(i, a)| live[i + 1..].iter().any(|b| cross(a[0], b[0]) && cross(a[1], b[1])))
    }

    fn shown(&self, row: Id, col: Id) -> bool {
        let live = |lines: &[OLine], id: Id| lines.iter().any(|(line, del)| *line == id && del.is_empty());
        live(&self.rows, row) && live(&self.cols, col)
    }
}

impl ONode {
    fn new(kind: u32, shape: Shape, parent: Option<Id>) -> Self {
        Self {
            kind,
            kind_writer: None,
            shape,
            parent,
            children: vec![],
            text: vec![],
            del: BTreeSet::new(),
            merged: None,
            attrs: BTreeMap::new(),
            grid: OGrid::default(),
            cell_of: None,
        }
    }

    fn live(&self) -> bool {
        self.del.is_empty() && self.merged.is_none()
    }
}

/// The same rules as `ed_model::Document::apply`, written the slow obvious way.
#[derive(Clone, Debug)]
struct Oracle {
    root: Id,
    nodes: BTreeMap<Id, ONode>,
    home: BTreeMap<Id, Id>,
    ranges: BTreeMap<Id, ORange>,
    lines: BTreeMap<Id, (Id, bool)>,
    region_home: BTreeMap<Id, Id>,
}

#[derive(Clone, PartialEq, Debug)]
struct ORange {
    kind: u32,
    start: Anchor,
    end: Anchor,
    data: Option<AttrValue>,
    writer: Id,
    del: BTreeSet<Id>,
}

fn id(actor: u64, counter: u64) -> Id {
    ElemId::new(ActorId::new(actor), counter).unwrap()
}

fn ids_of(elems: &IdRangeSet) -> Vec<Vec<Id>> {
    elems.iter().map(|r| (r.start..r.end).map(|c| ElemId::new(r.actor, c).unwrap()).collect()).collect()
}

/// True if any character ended up with different properties.
fn change_props(chars: &mut [Ch], changes: &[PropChange]) -> bool {
    let mut any = false;
    for c in chars {
        let before = c.props.clone();
        for (key, value) in changes {
            match value {
                Some(value) => c.props.insert(key.raw(), value.clone()),
                None => c.props.remove(&key.raw()),
            };
        }
        any |= c.props != before;
    }
    any
}

impl Oracle {
    fn new(root: Id) -> Self {
        Self {
            root,
            nodes: BTreeMap::from([(root, ONode::new(0, Shape::Blocks, None))]),
            home: BTreeMap::new(),
            ranges: BTreeMap::new(),
            lines: BTreeMap::new(),
            region_home: BTreeMap::new(),
        }
    }

    fn resolve(&self, anchor: Anchor) -> Result<(Id, usize), Fail> {
        match anchor {
            Anchor::Elem(x, side) => {
                let b = *self.home.get(&x).ok_or(Fail::Dependency)?;
                let i = self.nodes[&b].text.iter().position(|c| c.id == x).unwrap();
                Ok((b, i + usize::from(side == Side::After)))
            }
            Anchor::Start(n) => {
                let node = self.nodes.get(&n).ok_or(Fail::Dependency)?;
                if let Some((_, _, boundary)) = node.merged {
                    return self.resolve(boundary);
                }
                if node.shape != Shape::Inline {
                    return Err(Fail::Invalid);
                }
                Ok((n, 0))
            }
        }
    }

    fn place(&self, pos: NodePos) -> Result<(Id, Option<Id>), Fail> {
        match pos {
            NodePos::After(s) => {
                let parent = self.nodes.get(&s).ok_or(Fail::Dependency)?.parent.ok_or(Fail::Invalid)?;
                Ok((parent, Some(s)))
            }
            NodePos::FirstIn(p) => {
                if !self.nodes.contains_key(&p) {
                    return Err(Fail::Dependency);
                }
                Ok((p, None))
            }
        }
    }

    fn attach(&mut self, n: Id, parent: Id, after: Option<Id>) {
        let children = &mut self.nodes.get_mut(&parent).unwrap().children;
        let at = after.map_or(0, |s| children.iter().position(|c| *c == s).unwrap() + 1);
        children.insert(at, n);
        self.nodes.get_mut(&n).unwrap().parent = Some(parent);
    }

    fn detach(&mut self, n: Id) {
        let parent = self.nodes[&n].parent.unwrap();
        self.nodes.get_mut(&parent).unwrap().children.retain(|c| *c != n);
    }

    fn apply(&mut self, op: &Op) -> Result<Outcome, Fail> {
        match op {
            Op::InsertText { id0, at, text, props } => {
                let ids: Vec<Id> = (0..text.chars().count() as u64).map(|k| id0.offset(k).unwrap()).collect();
                if ids.is_empty() {
                    return Ok(Outcome::NoOp);
                }
                let existing = ids.iter().filter(|i| self.home.contains_key(i)).count();
                if existing == ids.len() {
                    return Ok(Outcome::NoOp);
                }
                if existing > 0 || ids.iter().any(|i| self.other(i, 1)) || id0.actor().is_derived() {
                    return Err(Fail::Invalid);
                }
                let (b, at) = self.resolve(*at)?;
                let text_now = &self.nodes[&b].text;
                let props: BTreeMap<u32, AttrValue> = match props {
                    TextProps::Set(props) => props.iter().map(|(k, v)| (k.raw(), v.clone())).collect(),
                    TextProps::Inherit => text_now[..at]
                        .iter()
                        .rev()
                        .find(|c| c.del.is_empty())
                        .or_else(|| text_now[at..].iter().find(|c| c.del.is_empty()))
                        .map(|c| {
                            c.props
                                .iter()
                                .filter(|(k, _)| **k >> 31 == 0)
                                .map(|(k, v)| (*k, v.clone()))
                                .collect()
                        })
                        .unwrap_or_default(),
                };
                let chars: Vec<Ch> = ids
                    .iter()
                    .zip(text.chars())
                    .map(|(i, c)| Ch { id: *i, c, del: BTreeSet::new(), props: props.clone() })
                    .collect();
                for i in &ids {
                    self.home.insert(*i, b);
                }
                self.nodes.get_mut(&b).unwrap().text.splice(at..at, chars);
            }
            Op::SetProps { spans, changes } => {
                let mut changed = false;
                for (from, to) in spans {
                    let (b1, i1) = self.resolve(*from)?;
                    let (b2, i2) = self.resolve(*to)?;
                    if b1 == b2 {
                        changed |= change_props(
                            &mut self.nodes.get_mut(&b1).unwrap().text[i1.min(i2)..i1.max(i2)],
                            changes,
                        );
                        continue;
                    }
                    let mut order = Vec::new();
                    self.preorder(self.root, &mut order);
                    let p1 = order.iter().position(|n| *n == b1).unwrap();
                    let p2 = order.iter().position(|n| *n == b2).unwrap();
                    if p1 > p2 {
                        continue;
                    }
                    for n in &order[p1..=p2] {
                        let text = &mut self.nodes.get_mut(n).unwrap().text;
                        let low = if *n == b1 { i1 } else { 0 };
                        let high = if *n == b2 { i2 } else { text.len() };
                        changed |= change_props(&mut text[low..high], changes);
                    }
                }
                if !changed {
                    return Ok(Outcome::NoOp);
                }
            }
            Op::SetPropsOn { elems, changes } => {
                let ids: Vec<Id> = ids_of(elems).into_iter().flatten().collect();
                if ids.iter().any(|i| !self.home.contains_key(i)) {
                    return Err(Fail::Dependency);
                }
                let mut changed = false;
                for i in ids {
                    let text = &mut self.nodes.get_mut(&self.home[&i]).unwrap().text;
                    let one = std::slice::from_mut(text.iter_mut().find(|c| c.id == i).unwrap());
                    changed |= change_props(one, changes);
                }
                if !changed {
                    return Ok(Outcome::NoOp);
                }
            }
            Op::InsertNode { id, kind, shape, pos } => {
                if self.nodes.contains_key(id) {
                    return Ok(Outcome::NoOp);
                }
                if self.other(id, 0) || id.actor().is_derived() {
                    return Err(Fail::Invalid);
                }
                let (parent, after) = self.place(*pos)?;
                if self.nodes[&parent].shape != Shape::Blocks {
                    return Err(Fail::Invalid);
                }
                self.nodes.insert(*id, ONode::new(kind.0, *shape, None));
                self.attach(*id, parent, after);
            }
            Op::Delete { op, elems } => {
                if !self.set_deleted(*op, elems, true)? {
                    return Ok(Outcome::NoOp);
                }
            }
            Op::Restore { op, elems } => {
                if !self.set_deleted(*op, elems, false)? {
                    return Ok(Outcome::NoOp);
                }
            }
            Op::Split { at, new_id } => {
                if self.other(new_id, 0) {
                    return Err(Fail::Invalid);
                }
                let reuse = match self.nodes.get(new_id) {
                    Some(n) if n.merged.is_some() => true,
                    Some(_) => return Ok(Outcome::NoOp),
                    None if new_id.actor().is_derived() => return Err(Fail::Invalid),
                    None => false,
                };
                let (b, at) = self.resolve(*at)?;
                let parent = self.nodes[&b].parent.ok_or(Fail::Invalid)?;
                let tail = self.nodes.get_mut(&b).unwrap().text.split_off(at);
                for c in &tail {
                    self.home.insert(c.id, *new_id);
                }
                if reuse {
                    let siblings = &self.nodes[&parent].children;
                    let ib = siblings.iter().position(|c| *c == b).unwrap();
                    let in_place = self.nodes[new_id].parent == Some(parent)
                        && siblings.iter().position(|c| c == new_id).is_some_and(|iy| {
                            iy > ib && siblings[ib + 1..iy].iter().all(|c| !self.nodes[c].live())
                        });
                    if !in_place {
                        self.detach(*new_id);
                        self.attach(*new_id, parent, Some(b));
                    }
                } else {
                    let mut node = ONode::new(self.nodes[&b].kind, Shape::Inline, None);
                    node.attrs = self.nodes[&b].attrs.clone();
                    self.nodes.insert(*new_id, node);
                    self.attach(*new_id, parent, Some(b));
                }
                let node = self.nodes.get_mut(new_id).unwrap();
                node.merged = None;
                node.text = tail;
            }
            Op::Merge { op, right } => {
                let r = self.nodes.get(right).ok_or(Fail::Dependency)?;
                let (Shape::Inline, true, Some(parent)) = (r.shape, r.live(), r.parent) else {
                    return Ok(Outcome::NoOp);
                };
                let siblings = &self.nodes[&parent].children;
                let ri = siblings.iter().position(|c| c == right).unwrap();
                let Some(left) = siblings[..ri].iter().rev().find(|c| self.nodes[*c].live()).copied() else {
                    return Ok(Outcome::NoOp);
                };
                if self.nodes[&left].shape != Shape::Inline {
                    return Ok(Outcome::NoOp);
                }
                let moved = std::mem::take(&mut self.nodes.get_mut(right).unwrap().text);
                let boundary = if let Some(first) = moved.first() {
                    Anchor::Elem(first.id, Side::Before)
                } else if let Some(last) = self.nodes[&left].text.last() {
                    Anchor::Elem(last.id, Side::After)
                } else {
                    Anchor::Start(left)
                };
                for c in &moved {
                    self.home.insert(c.id, left);
                }
                self.nodes.get_mut(&left).unwrap().text.extend(moved);
                self.nodes.get_mut(right).unwrap().merged = Some((*op, left, boundary));
            }
            Op::Move { node, pos } => {
                let n = self.nodes.get(node).ok_or(Fail::Dependency)?;
                n.parent.ok_or(Fail::Invalid)?;
                if n.cell_of.is_some() {
                    return Err(Fail::Invalid);
                }
                let (parent, after) = self.place(*pos)?;
                // Whether the place can hold a node is asked before anything that others may change.
                if self.nodes[&parent].shape != Shape::Blocks {
                    return Err(Fail::Invalid);
                }
                if after == Some(*node) {
                    return Ok(Outcome::NoOp);
                }
                let mut up = Some(parent);
                while let Some(current) = up {
                    if current == *node {
                        return Ok(Outcome::NoOp);
                    }
                    up = self.nodes[&current].parent;
                }
                self.detach(*node);
                self.attach(*node, parent, after);
            }
            Op::SetAttr { op, node, key, value } => {
                let n = self.nodes.get_mut(node).ok_or(Fail::Dependency)?;
                n.attrs.insert(key.0, (value.clone(), *op));
            }
            Op::SetKind { op, node, kind } => {
                let n = self.nodes.get_mut(node).ok_or(Fail::Dependency)?;
                n.kind = kind.0;
                n.kind_writer = Some(*op);
            }
            Op::OpenSuggestion { .. }
            | Op::Suggest { .. }
            | Op::Resolve { .. }
            | Op::Reopen { .. }
            | Op::Retract { .. } => unreachable!("the reference model has no suggestions"),
            Op::InsertLine { axis, id, grid, after } => {
                let row = *axis == Axis::Row;
                if id.actor().is_derived() {
                    return Err(Fail::Invalid);
                }
                if self.lines.contains_key(id) {
                    return Ok(Outcome::NoOp);
                }
                if self.other(id, 3) {
                    return Err(Fail::Invalid);
                }
                self.grid(*grid)?;
                if let Some(line) = after {
                    self.line_in(*line, *grid, row)?;
                }
                let lines = self.nodes.get_mut(grid).unwrap().grid.lines(row);
                let at = after.map_or(0, |line| lines.iter().position(|(l, _)| *l == line).unwrap() + 1);
                lines.insert(at, (*id, BTreeSet::new()));
                self.lines.insert(*id, (*grid, row));
                self.order_cells(*grid);
            }
            Op::SetRegion { id, grid, r1, c1, r2, c2 } => {
                if id.actor().is_derived() {
                    return Err(Fail::Invalid);
                }
                if self.region_home.contains_key(id) {
                    return Ok(Outcome::NoOp);
                }
                if self.other(id, 4) {
                    return Err(Fail::Invalid);
                }
                self.grid(*grid)?;
                for (line, row) in [(r1, true), (r2, true), (c1, false), (c2, false)] {
                    self.line_in(*line, *grid, row)?;
                }
                let g = &mut self.nodes.get_mut(grid).unwrap().grid;
                g.regions.insert(*id, ([*r1, *c1, *r2, *c2], BTreeSet::new()));
                if g.live_regions_overlap() {
                    return Err(Fail::Invalid);
                }
                self.region_home.insert(*id, *grid);
            }
            Op::Materialise { grid, row, col } => {
                let Shape::Grid { cell: cell_kind, child: child_kind } =
                    self.nodes.get(grid).ok_or(Fail::Dependency)?.shape
                else {
                    return Err(Fail::Invalid);
                };
                self.line_in(*row, *grid, true)?;
                self.line_in(*col, *grid, false)?;
                if self.nodes[grid].grid.cells.contains_key(&(*row, *col)) {
                    return Ok(Outcome::NoOp);
                }
                let (cell, child) = (cell_id(*grid, *row, *col), cell_child_id(*grid, *row, *col));
                let mut holder = ONode::new(cell_kind.0, Shape::Blocks, Some(*grid));
                holder.children = vec![child];
                holder.cell_of = Some((*row, *col));
                self.nodes.insert(cell, holder);
                self.nodes.insert(child, ONode::new(child_kind.0, Shape::Inline, Some(cell)));
                self.nodes.get_mut(grid).unwrap().grid.cells.insert((*row, *col), cell);
                self.order_cells(*grid);
            }
            Op::PutRange { id, kind, start, end, data } => {
                if self.ranges.contains_key(id) {
                    return Ok(Outcome::NoOp);
                }
                if self.other(id, 2) || id.actor().is_derived() {
                    return Err(Fail::Invalid);
                }
                for anchor in [start, end] {
                    let Anchor::Elem(elem, _) = anchor else { return Err(Fail::Invalid) };
                    if !self.home.contains_key(elem) {
                        return Err(Fail::Dependency);
                    }
                }
                let range = ORange {
                    kind: kind.0,
                    start: *start,
                    end: *end,
                    data: data.clone(),
                    writer: *id,
                    del: BTreeSet::new(),
                };
                self.ranges.insert(*id, range);
            }
            Op::SetRangeData { op, id, data } => {
                let range = self.ranges.get_mut(id).ok_or(Fail::Dependency)?;
                range.data.clone_from(data);
                range.writer = *op;
            }
        }
        Ok(Outcome::Applied)
    }

    /// True if `id` already names something that is not a `mine`.
    fn other(&self, id: &Id, mine: u8) -> bool {
        let kinds = [
            self.nodes.contains_key(id),
            self.home.contains_key(id),
            self.ranges.contains_key(id),
            self.lines.contains_key(id),
            self.region_home.contains_key(id),
        ];
        kinds.iter().enumerate().any(|(kind, is)| *is && kind != usize::from(mine))
    }

    fn grid(&self, id: Id) -> Result<&OGrid, Fail> {
        let node = self.nodes.get(&id).ok_or(Fail::Dependency)?;
        if matches!(node.shape, Shape::Grid { .. }) { Ok(&node.grid) } else { Err(Fail::Invalid) }
    }

    fn line_in(&self, line: Id, grid: Id, row: bool) -> Result<(), Fail> {
        let found = self.lines.get(&line).ok_or(Fail::Dependency)?;
        if *found == (grid, row) { Ok(()) } else { Err(Fail::Invalid) }
    }

    /// Keep a grid's children equal to its cells, row by row.
    fn order_cells(&mut self, grid: Id) {
        let node = self.nodes.get_mut(&grid).unwrap();
        let g = &node.grid;
        node.children = g
            .rows
            .iter()
            .flat_map(|(row, _)| g.cols.iter().filter_map(|(col, _)| g.cells.get(&(*row, *col)).copied()))
            .collect();
    }

    fn preorder(&self, n: Id, out: &mut Vec<Id>) {
        out.push(n);
        for child in &self.nodes[&n].children {
            self.preorder(*child, out);
        }
    }

    /// True if anything changed.
    fn set_deleted(&mut self, op: Id, elems: &IdRangeSet, deleted: bool) -> Result<bool, Fail> {
        let ranges = ids_of(elems);
        for range in &ranges {
            if range.iter().any(|i| !self.other(i, 9)) {
                return Err(Fail::Dependency);
            }
        }
        let is_cell = |i: &Id| self.nodes.get(i).is_some_and(|n| n.cell_of.is_some());
        if ranges.iter().flatten().any(|i| *i == self.root || is_cell(i)) {
            return Err(Fail::Invalid);
        }
        let mut touched = BTreeSet::new();
        let mut any = false;
        for i in ranges.iter().flatten() {
            let set = if let Some(b) = self.home.get(i) {
                &mut self.nodes.get_mut(b).unwrap().text.iter_mut().find(|c| c.id == *i).unwrap().del
            } else if self.ranges.contains_key(i) {
                &mut self.ranges.get_mut(i).unwrap().del
            } else if let Some((grid, row)) = self.lines.get(i).copied() {
                let lines = self.nodes.get_mut(&grid).unwrap().grid.lines(row);
                &mut lines.iter_mut().find(|(line, _)| line == i).unwrap().1
            } else if let Some(grid) = self.region_home.get(i).copied() {
                touched.insert(grid);
                &mut self.nodes.get_mut(&grid).unwrap().grid.regions.get_mut(i).unwrap().1
            } else {
                &mut self.nodes.get_mut(i).unwrap().del
            };
            any |= if deleted { set.insert(op) } else { set.remove(&op) };
        }
        if touched.iter().any(|grid| self.nodes[grid].grid.live_regions_overlap()) {
            return Err(Fail::Invalid);
        }
        Ok(any)
    }

    fn dump(&self, n: Id) -> Dump {
        let node = &self.nodes[&n];
        Dump {
            id: n,
            kind: node.kind,
            kind_writer: node.kind_writer,
            shape: node.shape,
            del: node.del.iter().copied().collect(),
            merged: node.merged,
            attrs: node.attrs.iter().map(|(k, (v, w))| (*k, v.clone(), *w)).collect(),
            text: node
                .text
                .iter()
                .map(|c| (c.id, c.c, c.del.iter().copied().collect(), c.props.clone().into_iter().collect()))
                .collect(),
            children: node.children.iter().map(|c| self.dump(*c)).collect(),
            lines: [(true, &node.grid.rows), (false, &node.grid.cols)]
                .into_iter()
                .flat_map(|(row, lines)| {
                    lines.iter().map(move |(id, del)| (row, *id, del.iter().copied().collect()))
                })
                .collect(),
            regions: node
                .grid
                .regions
                .iter()
                .map(|(id, (corners, del))| (*id, *corners, del.iter().copied().collect()))
                .collect(),
        }
    }

    /// (visible nodes, visible chars, visible utf16, total nodes, total chars) below and including `n`.
    fn totals(&self, n: Id) -> [u64; 5] {
        let node = &self.nodes[&n];
        let mut sum = [0, 0, 0, 1, node.text.len() as u64];
        for c in node.text.iter().filter(|c| c.del.is_empty()) {
            sum[1] += 1;
            sum[2] += c.c.len_utf16() as u64;
        }
        for child in &node.children {
            let mut below = self.totals(*child);
            if let Some((row, col)) = self.nodes[child].cell_of
                && !node.grid.shown(row, col)
            {
                below[..3].fill(0);
            }
            for (total, part) in sum.iter_mut().zip(below) {
                *total += part;
            }
        }
        if node.live() {
            sum[0] += 1;
        } else {
            sum[0] = 0;
            sum[1] = 0;
            sum[2] = 0;
        }
        sum
    }
}

#[derive(PartialEq, Debug)]
struct Dump {
    id: Id,
    kind: u32,
    kind_writer: Option<Id>,
    shape: Shape,
    del: Vec<Id>,
    merged: Option<(Id, Id, Anchor)>,
    attrs: Vec<(u32, Option<AttrValue>, Id)>,
    text: Vec<(Id, char, Vec<Id>, Vec<(u32, AttrValue)>)>,
    children: Vec<Dump>,
    lines: Vec<(bool, Id, Vec<Id>)>,
    regions: Vec<(Id, [Id; 4], Vec<Id>)>,
}

fn dump_real(node: &Node) -> Dump {
    let mut dump = Dump {
        id: node.id(),
        kind: node.kind().0,
        kind_writer: node.kind_writer(),
        shape: Shape::Leaf,
        del: node.deleted_by().iter().collect(),
        merged: node.merged().map(|m| (m.op, m.into, m.boundary)),
        attrs: node.attrs().map(|(k, v, w)| (k.0, v.cloned(), w)).collect(),
        text: vec![],
        children: vec![],
        lines: vec![],
        regions: vec![],
    };
    match node.body() {
        Body::Leaf => {}
        Body::Grid(grid) => {
            dump.shape = Shape::Grid { cell: grid.cell_kind(), child: grid.child_kind() };
            for (row, lines) in [(true, grid.rows().collect::<Vec<_>>()), (false, grid.cols().collect())] {
                dump.lines
                    .extend(lines.iter().map(|line| (row, line.id(), line.deleted_by().iter().collect())));
            }
            dump.regions = grid
                .regions()
                .map(|(id, region)| {
                    (id, [region.r1, region.c1, region.r2, region.c2], region.deleted_by().iter().collect())
                })
                .collect();
            for row in grid.rows() {
                for col in grid.cols() {
                    dump.children.extend(grid.cell(row.id(), col.id()).map(|cell| dump_real(cell)));
                }
            }
        }
        Body::Blocks(children) => {
            dump.shape = Shape::Blocks;
            dump.children = children.iter().map(|c| dump_real(c.node())).collect();
        }
        Body::Inline(runs) => {
            dump.shape = Shape::Inline;
            for run in runs {
                let del: Vec<Id> = run.deleted_by().iter().collect();
                let props: Vec<(u32, AttrValue)> =
                    run.props().iter().map(|(k, v)| (k.raw(), v.clone())).collect();
                for (k, c) in run.text().chars().enumerate() {
                    dump.text.push((
                        ElemId::new(run.actor(), run.start() + k as u64).unwrap(),
                        c,
                        del.clone(),
                        props.clone(),
                    ));
                }
            }
        }
    }
    dump
}

#[derive(Clone, Debug)]
struct Step {
    what: u8,
    actor: u8,
    a: Index,
    b: Index,
    c: Index,
    flag: bool,
    text: String,
}

fn step() -> impl Strategy<Value = Step> {
    (0..39u8, 1..4u8, any::<Index>(), any::<Index>(), any::<Index>(), any::<bool>(), "[ab م😀]{1,5}")
        .prop_map(|(what, actor, a, b, c, flag, text)| Step { what, actor, a, b, c, flag, text })
}

/// Property 0 is inherited by typed text, property 1 is not.
fn prop_changes(step: &Step) -> Vec<PropChange> {
    let key = PropKey::new(step.c.index(2) as u32, step.c.index(2) == 0);
    let value = step.flag.then(|| AttrValue::Int(step.a.index(3) as i64));
    vec![(key, value)]
}

struct Gen {
    counters: BTreeMap<u8, u64>,
    last_typed: BTreeMap<u8, Id>,
    deletes: Vec<(Id, IdRangeSet)>,
    history: Vec<Op>,
}

impl Gen {
    fn fresh(&mut self, actor: u8, n: u64) -> Id {
        let counter = self.counters.entry(actor).or_insert(1);
        let first = *counter;
        *counter += n;
        id(u64::from(actor), first)
    }

    fn pick<T: Copy>(items: &[T], index: Index) -> Option<T> {
        (!items.is_empty()).then(|| items[index.index(items.len())])
    }

    fn anchor(&self, oracle: &Oracle, step: &Step) -> Anchor {
        let chars: Vec<Id> = oracle.home.keys().copied().collect();
        let side = if step.flag { Side::After } else { Side::Before };
        match step.c.index(10) {
            0 => Anchor::Elem(id(9, 9), side),
            1 | 2 => Gen::pick(&oracle.nodes.keys().copied().collect::<Vec<_>>(), step.a)
                .map_or(Anchor::Start(oracle.root), Anchor::Start),
            3..=5 => self
                .last_typed
                .get(&step.actor)
                .map_or(Anchor::Start(oracle.root), |last| Anchor::Elem(*last, Side::After)),
            _ => match Gen::pick(&chars, step.a) {
                Some(c) => Anchor::Elem(c, side),
                None => {
                    let inline: Vec<Id> = oracle
                        .nodes
                        .iter()
                        .filter(|(_, n)| n.shape == Shape::Inline)
                        .map(|(i, _)| *i)
                        .collect();
                    Anchor::Start(Gen::pick(&inline, step.a).unwrap_or(oracle.root))
                }
            },
        }
    }

    fn node_pos(oracle: &Oracle, step: &Step) -> NodePos {
        let nodes: Vec<Id> = oracle.nodes.keys().copied().collect();
        let target = Gen::pick(&nodes, step.b).unwrap_or(oracle.root);
        if step.c.index(12) == 0 {
            NodePos::After(id(9, 9))
        } else if step.flag {
            NodePos::After(target)
        } else {
            NodePos::FirstIn(target)
        }
    }

    fn op(&mut self, oracle: &Oracle, step: &Step) -> Op {
        let nodes: Vec<Id> = oracle.nodes.keys().copied().collect();
        let chars: Vec<Id> = oracle.home.keys().copied().collect();
        let ranges: Vec<Id> = oracle.ranges.keys().copied().collect();
        let no_text_yet = !oracle.nodes.values().any(|n| n.shape == Shape::Inline);
        match step.what {
            _ if no_text_yet => Op::InsertNode {
                id: self.fresh(step.actor, 1),
                kind: KindId(1),
                shape: Shape::Inline,
                pos: NodePos::FirstIn(oracle.root),
            },
            0..=6 => {
                let at = self.anchor(oracle, step);
                let n = step.text.chars().count() as u64;
                let id0 = self.fresh(step.actor, n);
                self.last_typed.insert(step.actor, id0.offset(n - 1).unwrap());
                let props = if step.b.index(5) == 0 {
                    TextProps::Set(Props::default().with(&prop_changes(step)))
                } else {
                    TextProps::Inherit
                };
                Op::InsertText { id0, at, text: Arc::from(step.text.as_str()), props }
            }
            7 | 8 => {
                let grid = Shape::Grid { cell: KindId(7), child: KindId(8) };
                let shape =
                    [Shape::Inline, Shape::Inline, Shape::Blocks, Shape::Leaf, grid, grid][step.a.index(6)];
                Op::InsertNode {
                    id: self.fresh(step.actor, 1),
                    kind: KindId(step.a.index(3) as u32),
                    shape,
                    pos: Gen::node_pos(oracle, step),
                }
            }
            9..=11 => {
                let mut elems = IdRangeSet::new();
                for (k, pick) in [step.a, step.b].into_iter().enumerate() {
                    if k == 1 && step.flag {
                        break;
                    }
                    if step.c.index(7) == 5 {
                        elems.insert_id(Gen::pick(&ranges, pick).unwrap_or(oracle.root));
                    } else if step.c.index(7) == 6 {
                        let mut structure: Vec<Id> = oracle.lines.keys().copied().collect();
                        structure.extend(oracle.region_home.keys());
                        elems.insert_id(Gen::pick(&structure, pick).unwrap_or(oracle.root));
                    } else if step.c.index(4) == 0 {
                        elems.insert_id(Gen::pick(&nodes, pick).unwrap_or(oracle.root));
                    } else if let Some(c) = Gen::pick(&chars, pick) {
                        let len = 1 + step.c.index(4) as u64;
                        elems.insert(IdRange {
                            actor: c.actor(),
                            start: c.counter(),
                            end: c.counter() + len,
                        });
                    }
                }
                let op = self.fresh(step.actor, 1);
                self.deletes.push((op, elems.clone()));
                Op::Delete { op, elems }
            }
            12 | 13 => match Gen::pick(&(0..self.deletes.len()).collect::<Vec<_>>(), step.a) {
                Some(i) => {
                    let (op, elems) = self.deletes[i].clone();
                    Op::Restore { op, elems }
                }
                None => Op::Restore { op: id(9, 9), elems: IdRangeSet::new() },
            },
            14..=16 => {
                let merged: Vec<Id> =
                    oracle.nodes.iter().filter(|(_, n)| n.merged.is_some()).map(|(i, _)| *i).collect();
                let new_id = match Gen::pick(&merged, step.b) {
                    Some(tombstone) if step.b.index(3) > 0 => tombstone,
                    _ => self.fresh(step.actor, 1),
                };
                Op::Split { at: self.anchor(oracle, step), new_id }
            }
            17 | 18 => Op::Merge {
                op: self.fresh(step.actor, 1),
                right: Gen::pick(&nodes, step.a).unwrap_or(oracle.root),
            },
            19 => Op::Move {
                node: Gen::pick(&nodes, step.a).unwrap_or(oracle.root),
                pos: Gen::node_pos(oracle, step),
            },
            20 => Op::SetAttr {
                op: self.fresh(step.actor, 1),
                node: Gen::pick(&nodes, step.a).unwrap_or(id(9, 9)),
                key: AttrKey(step.b.index(3) as u32),
                value: [
                    None,
                    Some(AttrValue::Bool(step.flag)),
                    Some(AttrValue::Str(Arc::from(step.text.as_str()))),
                ][step.c.index(3)]
                .clone(),
            },
            22 | 23 => {
                let other = Step { a: step.b, c: step.a, flag: !step.flag, ..step.clone() };
                let mut spans = vec![(self.anchor(oracle, step), self.anchor(oracle, &other))];
                if step.b.index(3) == 0 {
                    spans.push((self.anchor(oracle, &other), self.anchor(oracle, step)));
                }
                Op::SetProps { spans, changes: prop_changes(step) }
            }
            29 | 30 => {
                let grids: Vec<Id> = oracle
                    .nodes
                    .iter()
                    .filter(|(_, n)| matches!(n.shape, Shape::Grid { .. }))
                    .map(|(i, _)| *i)
                    .collect();
                let grid =
                    if step.c.index(9) == 0 { Gen::pick(&nodes, step.a) } else { Gen::pick(&grids, step.a) };
                let all_lines: Vec<Id> = oracle.lines.keys().copied().collect();
                let after = if step.c.index(3) == 0 { None } else { Gen::pick(&all_lines, step.b) };
                Op::InsertLine {
                    axis: if step.flag { Axis::Row } else { Axis::Col },
                    id: self.fresh(step.actor, 1),
                    grid: grid.unwrap_or(oracle.root),
                    after,
                }
            }
            31..=34 => {
                let grids: Vec<(Id, &ONode)> = oracle
                    .nodes
                    .iter()
                    .filter(|(_, n)| !n.grid.rows.is_empty() && !n.grid.cols.is_empty())
                    .map(|(i, n)| (*i, n))
                    .collect();
                if grids.is_empty() {
                    return Op::Materialise { grid: oracle.root, row: id(9, 9), col: id(9, 9) };
                }
                let (grid, node) = grids[step.a.index(grids.len())];
                let rows: Vec<Id> = node.grid.rows.iter().map(|(l, _)| *l).collect();
                let cols: Vec<Id> = node.grid.cols.iter().map(|(l, _)| *l).collect();
                let (row, col) = (Gen::pick(&rows, step.b).unwrap(), Gen::pick(&cols, step.c).unwrap());
                if step.what == 31 {
                    let (r2, c2) = (Gen::pick(&rows, step.c).unwrap(), Gen::pick(&cols, step.b).unwrap());
                    let c1 = if step.b.index(11) == 0 { row } else { col };
                    Op::SetRegion { id: self.fresh(step.actor, 1), grid, r1: row, c1, r2, c2 }
                } else {
                    Op::Materialise { grid, row, col }
                }
            }
            25 => {
                let other = Step { a: step.b, c: step.a, flag: !step.flag, ..step.clone() };
                Op::PutRange {
                    id: self.fresh(step.actor, 1),
                    kind: RangeKind(step.a.index(2) as u32),
                    start: self.anchor(oracle, step),
                    end: self.anchor(oracle, &other),
                    data: step.flag.then_some(AttrValue::Int(1)),
                }
            }
            26 => Op::SetRangeData {
                op: self.fresh(step.actor, 1),
                id: Gen::pick(&ranges, step.a).unwrap_or(id(9, 9)),
                data: step.flag.then(|| AttrValue::Int(step.b.index(5) as i64)),
            },
            24 => {
                let mut elems = IdRangeSet::new();
                for pick in [step.a, step.b] {
                    if let Some(c) = Gen::pick(&chars, pick) {
                        let len = 1 + step.c.index(4) as u64;
                        elems.insert(IdRange {
                            actor: c.actor(),
                            start: c.counter(),
                            end: c.counter() + len,
                        });
                    }
                }
                Op::SetPropsOn { elems, changes: prop_changes(step) }
            }
            37 => Op::SetKind {
                op: self.fresh(step.actor, 1),
                node: Gen::pick(&nodes, step.a).unwrap_or(id(9, 9)),
                kind: KindId(step.b.index(3) as u32),
            },
            _ => match Gen::pick(&(0..self.history.len()).collect::<Vec<_>>(), step.a) {
                Some(i) => self.history[i].clone(),
                None => Op::Merge { op: id(9, 9), right: id(9, 9) },
            },
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(cases(600)))]

    #[test]
    fn real_document_matches_the_reference_model(steps in prop::collection::vec(step(), 1..120)) {
        let root = id(0, 0);
        let mut doc = Document::new(root, KindId(0));
        let mut oracle = Oracle::new(root);
        let mut generator = Gen { counters: BTreeMap::new(), last_typed: BTreeMap::new(), deletes: vec![], history: vec![] };
        let mut applied = 0u32;
        let mut by_state: (BTreeMap<String, u128>, BTreeMap<u128, String>) = Default::default();
        let mut by_view: (BTreeMap<String, u128>, BTreeMap<u128, String>) = Default::default();
        for (count, step) in steps.iter().enumerate() {
            let op = generator.op(&oracle, step);
            prop_assert_eq!(Op::decode(&op.encode()), Ok(op.clone()), "an operation changed on the wire");
            if count % 16 == 15 {
                // Carry on from a copy read back from bytes: it must behave as the original would.
                let reloaded = Document::from_snapshot(&doc.snapshot()).map_err(|e| TestCaseError::fail(e.to_string()))?;
                prop_assert_eq!(reloaded.dump(), doc.dump(), "a snapshot lost or changed something");
                prop_assert_eq!((reloaded.state_hash(), reloaded.visible_hash()), (doc.state_hash(), doc.visible_hash()));
                doc = reloaded;
            }
            let mut next_oracle = oracle.clone();
            let expected = next_oracle.apply(&op);
            let before = doc.clone();
            let got = doc.apply(&op);
            prop_assert_eq!(got.as_ref().map(|(_, outcome)| *outcome).map_err(|fail| *fail), expected, "{:?}", &op);
            prop_assert_eq!(dump_real(before.root()), oracle.dump(root), "apply changed its input: {:?}", &op);
            if let Ok((next, outcome)) = got {
                next.check().map_err(|e| TestCaseError::fail(format!("{e} after {op:?}")))?;
                prop_assert_eq!(dump_real(next.root()), next_oracle.dump(root), "{:?}", &op);
                let real_ranges: Vec<(Id, ORange)> = next
                    .ranges()
                    .map(|(id, r)| {
                        let del = r.deleted_by().iter().collect();
                        (id, ORange { kind: r.kind.0, start: r.start, end: r.end, data: r.data.clone(), writer: r.data_writer, del })
                    })
                    .collect();
                let expected_ranges: Vec<(Id, ORange)> = next_oracle.ranges.clone().into_iter().collect();
                prop_assert_eq!(real_ranges, expected_ranges, "{:?}", &op);
                let summary = next.root().summary();
                let totals = [summary.visible_nodes, summary.visible_chars, summary.visible_utf16, summary.total_nodes, summary.total_chars];
                prop_assert_eq!(totals, next_oracle.totals(root));
                if outcome == Outcome::NoOp {
                    prop_assert!(Arc::ptr_eq(next.root(), before.root()), "a no-op rebuilt the tree: {:?}", &op);
                } else {
                    applied += 1;
                }
                prop_assert_eq!((next.state_hash(), next.visible_hash()), next.hashes_from_scratch(), "stale hash after {:?}", &op);
                for (key, hash, table) in [(next.dump(), next.state_hash(), &mut by_state), (reader_view(&next), next.visible_hash(), &mut by_view)] {
                    if let Some(known) = table.0.insert(key.clone(), hash) {
                        prop_assert_eq!(known, hash, "one content, two hashes after {:?}", &op);
                    }
                    if let Some(known) = table.1.insert(hash, key.clone()) {
                        prop_assert_eq!(known, key, "one hash, two contents after {:?}", &op);
                    }
                }
                doc = next;
                oracle = next_oracle;
                generator.history.push(op);
            }
        }
        for (n, node) in &oracle.nodes {
            if node.shape != Shape::Inline || node.merged.is_some() {
                continue;
            }
            let mut before = 0u64;
            let mut live: Vec<(Id, u64, u64)> = Vec::new();
            for c in &node.text {
                let len = if c.del.is_empty() { c.c.len_utf16() as u64 } else { 0 };
                for (side, offset) in [(Side::Before, before), (Side::After, before + len)] {
                    let got = doc.anchor_offset(&Anchor::Elem(c.id, side)).unwrap();
                    prop_assert_eq!((got.container, got.offset, got.on_live_text), (*n, offset, c.del.is_empty()));
                }
                if c.del.is_empty() {
                    live.push((c.id, before, len));
                }
                before += len;
            }
            prop_assert_eq!(doc.anchor_at(*n, before + 1, Side::After), None);
            for (index, (_, start, len)) in live.iter().enumerate() {
                if *len == 2 {
                    prop_assert_eq!(doc.anchor_at(*n, start + 1, Side::After), None, "inside a surrogate pair");
                    prop_assert_eq!(doc.anchor_at(*n, start + 1, Side::Before), None, "inside a surrogate pair");
                }
                let previous = index.checked_sub(1).map(|i| Anchor::Elem(live[i].0, Side::After));
                let this = Anchor::Elem(live[index].0, Side::Before);
                prop_assert_eq!(doc.anchor_at(*n, *start, Side::After), Some(previous.unwrap_or(this)));
                prop_assert_eq!(doc.anchor_at(*n, *start, Side::Before), Some(this));
            }
            for side in [Side::After, Side::Before] {
                let at_end = doc.anchor_at(*n, before, side).unwrap();
                let expected = match (live.last(), node.text.first()) {
                    (Some((last, ..)), _) => Anchor::Elem(*last, Side::After),
                    (None, Some(first)) => Anchor::Elem(first.id, Side::Before),
                    (None, None) => Anchor::Start(*n),
                };
                prop_assert_eq!(at_end, expected);
                let back = doc.anchor_offset(&at_end).unwrap();
                prop_assert_eq!((back.container, back.offset), (*n, before));
            }
        }
        prop_assume!(applied > 0);
    }
}

#[test]
fn an_id_names_one_thing_only() {
    let root = id(0, 0);
    let (block, first, range) = (id(1, 1), id(1, 2), id(1, 9));
    let text = |id0: Id| Op::InsertText {
        id0,
        at: Anchor::Start(block),
        text: Arc::from("ab"),
        props: TextProps::Inherit,
    };
    let put = |id: Id| Op::PutRange {
        id,
        kind: RangeKind(0),
        start: Anchor::Elem(first, Side::Before),
        end: Anchor::Elem(first, Side::After),
        data: None,
    };
    let node =
        |id: Id| Op::InsertNode { id, kind: KindId(1), shape: Shape::Inline, pos: NodePos::After(block) };
    let doc = Document::new(root, KindId(0))
        .apply_all(&[
            Op::InsertNode { id: block, kind: KindId(1), shape: Shape::Inline, pos: NodePos::FirstIn(root) },
            text(first),
            put(range),
        ])
        .unwrap();
    let refused =
        |op: Op| assert_eq!(doc.apply(&op).map(|(_, outcome)| outcome), Err(Fail::Invalid), "{op:?}");
    refused(node(range));
    refused(node(first));
    refused(text(id(1, 8)));
    refused(Op::Split { at: Anchor::Elem(first, Side::After), new_id: range });
    refused(Op::Split { at: Anchor::Elem(first, Side::After), new_id: first });
    refused(put(block));
    refused(put(first));
    refused(Op::PutRange {
        id: id(1, 20),
        kind: RangeKind(0),
        start: Anchor::Start(block),
        end: Anchor::Elem(first, Side::After),
        data: None,
    });
}

#[test]
fn derived_ids_cannot_be_claimed() {
    let root = id(0, 0);
    let (block, first) = (id(1, 1), id(1, 2));
    let grid = id(1, 5);
    let forged = cell_id(grid, id(1, 6), id(1, 7));
    let doc = Document::new(root, KindId(0))
        .apply_all(&[
            Op::InsertNode { id: block, kind: KindId(1), shape: Shape::Inline, pos: NodePos::FirstIn(root) },
            Op::InsertText {
                id0: first,
                at: Anchor::Start(block),
                text: Arc::from("ab"),
                props: TextProps::Inherit,
            },
            Op::InsertNode {
                id: grid,
                kind: KindId(2),
                shape: Shape::Grid { cell: KindId(3), child: KindId(1) },
                pos: NodePos::After(block),
            },
        ])
        .unwrap();
    let at = Anchor::Elem(first, Side::After);
    for op in [
        Op::InsertNode { id: forged, kind: KindId(1), shape: Shape::Inline, pos: NodePos::After(block) },
        Op::InsertText { id0: forged, at, text: Arc::from("x"), props: TextProps::Inherit },
        Op::Split { at, new_id: forged },
        Op::PutRange { id: forged, kind: RangeKind(0), start: at, end: at, data: None },
        Op::InsertLine { axis: Axis::Row, id: forged, grid, after: None },
        Op::SetRegion { id: forged, grid, r1: forged, c1: forged, r2: forged, c2: forged },
    ] {
        assert_eq!(doc.apply(&op).map(|(_, outcome)| outcome), Err(Fail::Invalid), "{op:?}");
    }
}

/// A 2×2 grid after a text block; every cell exists and holds its own letter.
fn table() -> (Document, Id, [Id; 2], [Id; 2]) {
    let root = id(0, 0);
    let (block, grid) = (id(0, 1), id(0, 2));
    let (rows, cols) = ([id(0, 10), id(0, 11)], [id(0, 20), id(0, 21)]);
    let mut ops = vec![
        Op::InsertNode { id: block, kind: KindId(1), shape: Shape::Inline, pos: NodePos::FirstIn(root) },
        Op::InsertNode {
            id: grid,
            kind: KindId(2),
            shape: Shape::Grid { cell: KindId(3), child: KindId(1) },
            pos: NodePos::After(block),
        },
        Op::InsertLine { axis: Axis::Row, id: rows[0], grid, after: None },
        Op::InsertLine { axis: Axis::Row, id: rows[1], grid, after: Some(rows[0]) },
        Op::InsertLine { axis: Axis::Col, id: cols[0], grid, after: None },
        Op::InsertLine { axis: Axis::Col, id: cols[1], grid, after: Some(cols[0]) },
    ];
    let mut counter = 100;
    for (r, row) in rows.iter().enumerate() {
        for (c, col) in cols.iter().enumerate() {
            ops.push(Op::Materialise { grid, row: *row, col: *col });
            let letter = ["a", "b", "c", "d"][r * 2 + c];
            let at = Anchor::Start(cell_child_id(grid, *row, *col));
            ops.push(Op::InsertText {
                id0: id(0, counter),
                at,
                text: Arc::from(letter),
                props: TextProps::Inherit,
            });
            counter += 1;
        }
    }
    (Document::new(root, KindId(0)).apply_all(&ops).unwrap(), grid, rows, cols)
}

/// Visible text of each visible cell, row by row; `|` between cells, `/` between rows.
fn cells_text(doc: &Document, grid: Id) -> String {
    let node = doc.node(grid).unwrap();
    let Body::Grid(body) = node.body() else { panic!("not a grid") };
    let mut rows = Vec::new();
    for row in body.rows().filter(|line| line.is_live()) {
        let mut cells = Vec::new();
        for col in body.cols().filter(|line| line.is_live()) {
            let text = body.cell(row.id(), col.id()).map_or(String::new(), |cell| {
                let Body::Blocks(children) = cell.body() else { panic!("a cell holds blocks") };
                let mut out = String::new();
                for child in children.iter().filter(|child| child.node().is_live()) {
                    if let Body::Inline(runs) = child.node().body() {
                        out.extend(runs.iter().filter(|run| run.is_live()).map(ed_model::TextRun::text));
                    }
                }
                out
            });
            cells.push(text);
        }
        rows.push(cells.join("|"));
    }
    rows.join("/")
}

fn both_orders(doc: &Document, a: &[Op], b: &[Op]) -> Document {
    let first = doc.apply_all(a).unwrap().apply_all(b).unwrap();
    let second = doc.apply_all(b).unwrap().apply_all(a).unwrap();
    first.check().unwrap();
    assert_eq!(first.dump(), second.dump());
    first
}

#[test]
fn a_new_row_and_a_new_column_keep_the_table_rectangular() {
    let (doc, grid, rows, cols) = table();
    assert_eq!(cells_text(&doc, grid), "a|b/c|d");
    let row = [Op::InsertLine { axis: Axis::Row, id: id(1, 1), grid, after: Some(rows[0]) }];
    let col = [Op::InsertLine { axis: Axis::Col, id: id(2, 1), grid, after: Some(cols[0]) }];
    let after = both_orders(&doc, &row, &col);
    assert_eq!(cells_text(&after, grid), "a||b/||/c||d");
    let corner = [
        Op::Materialise { grid, row: id(1, 1), col: id(2, 1) },
        Op::InsertText {
            id0: id(1, 2),
            at: Anchor::Start(cell_child_id(grid, id(1, 1), id(2, 1))),
            text: Arc::from("X"),
            props: TextProps::Inherit,
        },
    ];
    assert_eq!(cells_text(&after.apply_all(&corner).unwrap(), grid), "a||b/|X|/c||d");
}

#[test]
fn text_typed_into_a_deleted_column_returns_with_it() {
    let (doc, grid, rows, cols) = table();
    let mut elems = IdRangeSet::new();
    elems.insert_id(cols[1]);
    let delete = [Op::Delete { op: id(1, 1), elems: elems.clone() }];
    let b_text = Anchor::Elem(id(0, 101), Side::After);
    let typing =
        [Op::InsertText { id0: id(2, 1), at: b_text, text: Arc::from("X"), props: TextProps::Inherit }];
    let after = both_orders(&doc, &delete, &typing);
    assert_eq!(cells_text(&after, grid), "a/c");
    let restored = after.apply(&Op::Restore { op: id(1, 1), elems }).unwrap().0;
    assert_eq!(cells_text(&restored, grid), "a|bX/c|d");
    assert_eq!(doc.container_of(id(0, 101)), Some(cell_child_id(grid, rows[0], cols[1])));
}

#[test]
fn a_row_inserted_inside_a_merged_region_is_part_of_it() {
    let (doc, grid, rows, cols) = table();
    let region = id(1, 1);
    let merge = [Op::SetRegion { id: region, grid, r1: rows[0], c1: cols[0], r2: rows[1], c2: cols[0] }];
    let insert = [Op::InsertLine { axis: Axis::Row, id: id(2, 1), grid, after: Some(rows[0]) }];
    let after = both_orders(&doc, &merge, &insert);
    assert_eq!(after.region_lines(region), Some((vec![rows[0], id(2, 1), rows[1]], vec![cols[0]])));
    let mut gone = IdRangeSet::new();
    gone.insert_id(id(2, 1));
    let without = after.apply(&Op::Delete { op: id(4, 1), elems: gone }).unwrap().0;
    assert_eq!(without.region_lines(region), Some((vec![rows[0], rows[1]], vec![cols[0]])));
    let clash = Op::SetRegion { id: id(3, 1), grid, r1: id(2, 1), c1: cols[0], r2: id(2, 1), c2: cols[1] };
    assert_eq!(after.apply(&clash).map(|(_, outcome)| outcome), Err(Fail::Invalid));
    let beside = Op::SetRegion { id: id(3, 1), grid, r1: rows[0], c1: cols[1], r2: id(2, 1), c2: cols[1] };
    assert_eq!(after.apply(&beside).map(|(_, outcome)| outcome), Ok(Outcome::Applied));
}

#[test]
fn a_formatting_span_across_cells_follows_row_order() {
    let (doc, grid, rows, cols) = table();
    let key = PropKey::new(0, true);
    let span = (Anchor::Elem(id(0, 101), Side::Before), Anchor::Elem(id(0, 102), Side::After));
    let op = Op::SetProps { spans: vec![span], changes: vec![(key, Some(AttrValue::Bool(true)))] };
    let after = doc.apply(&op).unwrap().0;
    let marked: Vec<bool> = (100..104)
        .map(|counter| {
            let range = IdRange { actor: ActorId::new(0), start: counter, end: counter + 1 };
            after.char_props(range)[0].1.get(key).is_some()
        })
        .collect();
    assert_eq!(marked, [false, true, true, false], "b (row 1, column 2) to c (row 2, column 1)");
    assert_eq!(after.parent_of(cell_id(grid, rows[0], cols[0])), Some(grid));
}

/// What a reader sees: live structure, live text with ids and properties, live ranges by where they resolve.
fn seen(doc: &Document) -> String {
    use std::fmt::Write as _;
    fn walk(node: &Node, depth: usize, out: &mut String) {
        if !node.is_live() {
            return;
        }
        let _ = write!(out, "{:depth$}{} kind={}", "", node.id(), node.kind().0);
        for (key, value, _) in node.attrs() {
            if let Some(value) = value {
                let _ = write!(out, " {}={value:?}", key.0);
            }
        }
        out.push('\n');
        match node.body() {
            Body::Leaf => {}
            Body::Blocks(children) => children.iter().for_each(|child| walk(child.node(), depth + 1, out)),
            Body::Grid(grid) => {
                let live = |lines: Vec<&ed_model::Line>| -> Vec<String> {
                    lines
                        .into_iter()
                        .filter(|line| line.is_live())
                        .map(|line| line.id().to_string())
                        .collect()
                };
                let _ = writeln!(
                    out,
                    "{:depth$} rows {:?} cols {:?}",
                    "",
                    live(grid.rows().collect()),
                    live(grid.cols().collect())
                );
                for (id, region) in grid.regions().filter(|(_, region)| region.is_live()) {
                    let _ = writeln!(
                        out,
                        "{:depth$} region {id} {} {} {} {}",
                        "", region.r1, region.c1, region.r2, region.c2
                    );
                }
                for row in grid.rows().filter(|line| line.is_live()) {
                    for col in grid.cols().filter(|line| line.is_live()) {
                        if let Some(cell) = grid.cell(row.id(), col.id()) {
                            walk(cell, depth + 1, out);
                        }
                    }
                }
            }
            Body::Inline(runs) => {
                for run in runs.iter().filter(|run| run.is_live()) {
                    let props: Vec<String> =
                        run.props().iter().map(|(k, v)| format!(" p{}={v:?}", k.raw())).collect();
                    for (k, c) in run.text().chars().enumerate() {
                        let _ = writeln!(
                            out,
                            "{:depth$} {}:{} {c:?}{}",
                            "",
                            run.actor().get(),
                            run.start() + k as u64,
                            props.concat()
                        );
                    }
                }
            }
        }
    }
    let mut out = String::new();
    walk(doc.root(), 0, &mut out);
    out
}

/// Where each live range resolves: container and offset of both ends.
fn range_places(doc: &Document) -> Vec<(Id, Option<(Id, u64)>, Option<(Id, u64)>, Option<AttrValue>)> {
    let place = |anchor: &Anchor| doc.anchor_offset(anchor).map(|pos| (pos.container, pos.offset));
    doc.ranges()
        .filter(|(_, range)| range.is_live())
        .map(|(id, range)| (id, place(&range.start), place(&range.end), range.data.clone()))
        .collect()
}

/// Where each visible range shows, with its kind and data.
fn shown_ranges(doc: &Document) -> BTreeMap<Id, String> {
    doc.ranges()
        .filter_map(|(id, range)| {
            Some((id, format!("{:?} {} {:?}", doc.range_as_seen(range)?, range.kind.0, range.data)))
        })
        .collect()
}

/// Everything the visible hash must depend on, and nothing else.
fn reader_view(doc: &Document) -> String {
    format!("{}{:?}", seen(doc), shown_ranges(doc))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(cases(300)))]

    #[test]
    fn purge_changes_nothing_a_reader_can_see(
        steps in prop::collection::vec(step(), 1..120),
        later in prop::collection::vec(step(), 0..40),
        choice in 0..5u64,
    ) {
        let root = id(0, 0);
        let mut doc = Document::new(root, KindId(0));
        let mut oracle = Oracle::new(root);
        let mut generator = Gen { counters: BTreeMap::new(), last_typed: BTreeMap::new(), deletes: vec![], history: vec![] };
        let mut seq = 0u64;
        for step in &steps {
            let op = generator.op(&oracle, step);
            if let Ok((next, _)) = doc.apply_at(&op, seq + 1) {
                seq += 1;
                oracle.apply(&op).unwrap();
                doc = next;
                generator.history.push(op);
            }
        }
        let horizon = if choice == 0 { seq + 1 } else { seq * choice / 5 };
        let gone = |stamp: u64| stamp < horizon;
        let mut purged = doc.purge_before(horizon).unwrap();
        purged.check().map_err(TestCaseError::fail)?;
        prop_assert_eq!(seen(&purged), seen(&doc));
        prop_assert_eq!(purged.visible_hash(), doc.visible_hash());
        let reloaded = Document::from_snapshot(&purged.snapshot()).map_err(|e| TestCaseError::fail(e.to_string()))?;
        prop_assert_eq!(reloaded.dump(), purged.dump(), "a snapshot of a purged document lost something");
        prop_assert_eq!(reloaded.state_hash(), purged.state_hash());
        prop_assert_eq!((purged.state_hash(), purged.visible_hash()), purged.hashes_from_scratch());
        prop_assert_eq!(shown_ranges(&purged), shown_ranges(&doc), "a visible range moved or was lost");
        let after: BTreeMap<Id, _> = range_places(&purged).into_iter().map(|place| (place.0, place)).collect();
        for place in range_places(&doc) {
            let both_shown = [place.1, place.2].iter().all(|end| end.is_some_and(|(node, _)| doc.is_shown(node)));
            if let Some(kept) = after.get(&place.0).filter(|_| both_shown) {
                prop_assert_eq!(kept, &place, "a surviving range moved");
            }
        }
        prop_assert_eq!(purged.purge_before(horizon).unwrap().dump(), purged.dump(), "purging twice differs from once");
        let mut dead_left = 0;
        let mut stack = vec![Arc::clone(purged.root())];
        while let Some(node) = stack.pop() {
            match node.body() {
                Body::Blocks(children) => stack.extend(children.iter().map(|child| Arc::clone(child.node()))),
                Body::Inline(runs) => {
                    dead_left +=
                        runs.iter().filter(|run| !run.is_live() && run.deleted_by().stamps().all(|(_, at)| gone(at))).count();
                }
                _ => {}
            }
        }
        prop_assert_eq!(dead_left, 0, "purgeable text was left behind");
        if choice == 0 {
            let mut dead = 0;
            let mut stack = vec![Arc::clone(purged.root())];
            while let Some(node) = stack.pop() {
                match node.body() {
                    Body::Blocks(children) => stack.extend(children.iter().map(|child| Arc::clone(child.node()))),
                    Body::Inline(runs) => dead += runs.iter().filter(|run| !run.is_live()).count(),
                    _ => {}
                }
            }
            prop_assert_eq!(dead, 0, "a horizon past every commit must leave no deleted text");
        }
        // Later edits still apply to the purged copy and keep it well formed. They are not compared with
        // the unpurged copy: an edit that lands next to purged content can come out differently, which is
        // why every replica purges at the same point of the log.
        for step in &later {
            let op = generator.op(&oracle, step);
            let Ok((next, _)) = purged.apply_at(&op, seq + 1) else { continue };
            seq += 1;
            next.check().map_err(|e| TestCaseError::fail(format!("{e} after {op:?}")))?;
            if oracle.clone().apply(&op).is_ok() {
                oracle.apply(&op).unwrap();
            }
            purged = next;
            generator.history.push(op);
        }
    }
}

fn two_blocks() -> Document {
    let root = id(0, 0);
    let text = |id0: Id, block: Id, text: &str| Op::InsertText {
        id0,
        at: Anchor::Start(block),
        text: Arc::from(text),
        props: TextProps::Inherit,
    };
    Document::new(root, KindId(0))
        .apply_all(&[
            Op::InsertNode {
                id: id(0, 1),
                kind: KindId(1),
                shape: Shape::Inline,
                pos: NodePos::FirstIn(root),
            },
            text(id(0, 10), id(0, 1), "ab"),
            Op::InsertNode {
                id: id(0, 2),
                kind: KindId(1),
                shape: Shape::Inline,
                pos: NodePos::After(id(0, 1)),
            },
            text(id(0, 20), id(0, 2), "cd"),
        ])
        .unwrap()
}

fn chars(actor: u64, start: u64, end: u64) -> IdRangeSet {
    let mut elems = IdRangeSet::new();
    elems.insert(IdRange { actor: ActorId::new(actor), start, end });
    elems
}

#[test]
fn text_deleted_twice_survives_until_both_deletions_are_old() {
    let doc = two_blocks()
        .apply_at(&Op::Delete { op: id(1, 1), elems: chars(0, 10, 11) }, 3)
        .unwrap()
        .0
        .apply_at(&Op::Delete { op: id(2, 1), elems: chars(0, 10, 11) }, 7)
        .unwrap()
        .0;
    let exists = |doc: &Document| doc.container_of(id(0, 10)).is_some();
    assert!(exists(&doc.purge_before(3).unwrap()), "nothing is older than commit 3");
    assert!(exists(&doc.purge_before(7).unwrap()), "the second deletion is not older than commit 7");
    assert!(!exists(&doc.purge_before(8).unwrap()), "both deletions are older than commit 8");
    let kept = doc.purge_before(7).unwrap();
    let back = kept.apply(&Op::Restore { op: id(2, 1), elems: chars(0, 10, 11) }).unwrap().0;
    assert_eq!(seen(&back), seen(&kept), "still deleted by the first operation");
}

#[test]
fn a_merged_block_still_forwards_after_its_join_character_is_purged() {
    let merged = two_blocks().apply_at(&Op::Merge { op: id(1, 1), right: id(0, 2) }, 5).unwrap().0;
    assert_eq!(
        merged.node(id(0, 2)).unwrap().merged().unwrap().boundary,
        Anchor::Elem(id(0, 20), Side::Before)
    );
    let cut = merged.apply_at(&Op::Delete { op: id(1, 2), elems: chars(0, 20, 21) }, 2).unwrap().0;
    let purged = cut.purge_before(3).unwrap();
    purged.check().unwrap();
    assert!(purged.contains_node(id(0, 2)), "the merge itself is newer than the horizon");
    let typed = Op::InsertText {
        id0: id(3, 1),
        at: Anchor::Start(id(0, 2)),
        text: Arc::from("X"),
        props: TextProps::Inherit,
    };
    let after = purged.apply(&typed).unwrap().0;
    let Body::Inline(runs) = after.node(id(0, 1)).unwrap().body().clone() else { panic!("a text block") };
    let text: String = runs.iter().filter(|run| run.is_live()).map(ed_model::TextRun::text).collect();
    assert_eq!(text, "abXd");
}

#[test]
fn a_row_held_only_by_a_dead_region_is_purged_with_what_points_into_it() {
    let (doc, grid, rows, cols) = table();
    let a = id(0, 100);
    let doc = doc
        .apply_all(&[
            Op::SetRegion { id: id(5, 1), grid, r1: rows[0], c1: cols[0], r2: rows[0], c2: cols[1] },
            Op::PutRange {
                id: id(5, 2),
                kind: RangeKind(1),
                start: Anchor::Elem(a, Side::Before),
                end: Anchor::Elem(a, Side::After),
                data: None,
            },
        ])
        .unwrap();
    let mut gone = chars(0, 10, 11);
    gone.insert(IdRange { actor: ActorId::new(5), start: 1, end: 2 });
    let cut = doc.apply_at(&Op::Delete { op: id(6, 1), elems: gone }, 2).unwrap().0;
    let purged = cut.purge_before(3).unwrap();
    purged.check().unwrap();
    assert!(purged.container_of(a).is_none(), "the row went with its region");
    assert!(purged.range(id(5, 2)).is_none(), "a range inside the row goes with it");
}

const LOCK: RangeKind = RangeKind(77);

/// The document in reading order: one entry per node start, grid line set, character and node end. Each
/// carries the character id if it is one, and whether a reader sees it.
fn tokens(doc: &Document) -> Vec<(Option<Id>, bool, String)> {
    fn walk(node: &Node, shown: bool, out: &mut Vec<(Option<Id>, bool, String)>) {
        let shown = shown && node.is_live();
        let attrs: Vec<String> =
            node.attrs().filter_map(|(key, value, _)| Some(format!("{}={:?}", key.0, value?))).collect();
        out.push((None, shown, format!("node {} kind={} {attrs:?}", node.id(), node.kind().0)));
        match node.body() {
            Body::Leaf => {}
            Body::Blocks(children) => children.iter().for_each(|child| walk(child.node(), shown, out)),
            Body::Grid(grid) => {
                let live = |lines: Vec<&ed_model::Line>| -> Vec<Id> {
                    lines.into_iter().filter(|line| line.is_live()).map(ed_model::Line::id).collect()
                };
                let regions: Vec<String> = grid
                    .regions()
                    .filter(|(_, region)| region.is_live())
                    .map(|(id, r)| format!("{id} {} {} {} {}", r.r1, r.c1, r.r2, r.c2))
                    .collect();
                let (rows, cols) = (live(grid.rows().collect()), live(grid.cols().collect()));
                out.push((None, shown, format!("lines {rows:?} {cols:?} {regions:?}")));
                for row in grid.rows() {
                    for col in grid.cols() {
                        if let Some(cell) = grid.cell(row.id(), col.id()) {
                            walk(cell, shown && row.is_live() && col.is_live(), out);
                        }
                    }
                }
            }
            Body::Inline(runs) => {
                for run in runs {
                    for (k, c) in run.text().chars().enumerate() {
                        let id = Id::new(run.actor(), run.start() + k as u64).unwrap();
                        out.push((Some(id), shown && run.is_live(), format!("{id} {c:?} {:?}", run.props())));
                    }
                }
            }
        }
        out.push((None, shown, "end".to_owned()));
    }
    let mut out = Vec::new();
    walk(doc.root(), true, &mut out);
    out
}

/// What a reader sees of each live lock: everything between its two ends.
fn locked(doc: &Document) -> BTreeMap<Id, Vec<String>> {
    let all = tokens(doc);
    // An anchor is a boundary between entries: before its character, or after it.
    let at = |anchor: &Anchor| match anchor {
        Anchor::Elem(id, side) => {
            let index = all.iter().position(|(found, ..)| found == &Some(*id))?;
            Some(index + usize::from(*side == Side::After))
        }
        Anchor::Start(_) => None,
    };
    doc.ranges_of(LOCK)
        .filter(|(_, range)| range.is_live())
        .filter_map(|(id, range)| {
            let (a, b) = (at(&range.start)?, at(&range.end)?);
            let inside = &all[a.min(b)..a.max(b)];
            Some((id, inside.iter().filter(|(_, shown, _)| *shown).map(|(.., text)| text.clone()).collect()))
        })
        .collect()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(cases(400)))]

    #[test]
    fn an_editor_cannot_change_what_a_lock_covers(
        steps in prop::collection::vec(step(), 30..160),
        picks in prop::collection::vec((any::<Index>(), any::<Index>()), 2),
    ) {
        let root = id(0, 0);
        let rules = Rules::new(Role::Editor, Some(LOCK)).with(ActorId::new(3), Role::Owner);
        let mut doc = Document::new(root, KindId(0));
        let mut oracle = Oracle::new(root);
        let mut generator = Gen { counters: BTreeMap::new(), last_typed: BTreeMap::new(), deletes: vec![], history: vec![] };
        let mut next_lock = 0;
        for (index, step) in steps.iter().enumerate() {
            if next_lock < picks.len() && index == steps.len() * (next_lock + 1) / 4 {
                let chars: Vec<Id> = tokens(&doc).into_iter().filter_map(|(id, ..)| id).collect();
                let (a, b) = picks[next_lock];
                next_lock += 1;
                if !chars.is_empty() {
                    let (a, b) = (a.index(chars.len()), b.index(chars.len()));
                    let lock = Op::PutRange {
                        id: id(8, next_lock as u64),
                        kind: LOCK,
                        start: Anchor::Elem(chars[a.min(b)], Side::Before),
                        end: Anchor::Elem(chars[a.max(b)], Side::After),
                        data: None,
                    };
                    doc = doc.apply_txn(ActorId::new(3), std::slice::from_ref(&lock), &rules, 1).unwrap();
                    oracle.apply(&lock).unwrap();
                }
            }
            let op = generator.op(&oracle, step);
            let actor = ActorId::new(u64::from(step.actor));
            let before = locked(&doc);
            match doc.apply_txn(actor, std::slice::from_ref(&op), &rules, 1) {
                Ok(next) => {
                    next.check().map_err(TestCaseError::fail)?;
                    if rules.role(actor) == Role::Editor {
                        prop_assert_eq!(&locked(&next), &before, "an editor changed locked content with {:?}\nBEFORE\n{}\nAFTER\n{}", &op, doc.dump(), next.dump());
                    }
                    oracle.apply(&op).unwrap();
                    doc = next;
                    generator.history.push(op);
                }
                Err((Fail::Denied, _)) => {
                    prop_assert_eq!(rules.role(actor), Role::Editor, "the owner was denied {:?}", &op);
                    if let (Op::InsertText { .. }, Ok((forced, _))) = (&op, doc.apply(&op))
                        && seen(&forced) != seen(&doc)
                    {
                        prop_assert_ne!(&locked(&forced), &before, "typing outside a lock was denied: {:?}", &op);
                    }
                }
                Err(_) => prop_assert!(oracle.clone().apply(&op).is_err()),
            }
        }
    }
}

/// True for the operations that can be made under a suggestion.
fn can_be_suggested(op: &Op) -> bool {
    matches!(
        op,
        Op::InsertText { .. }
            | Op::InsertNode { .. }
            | Op::InsertLine { .. }
            | Op::SetRegion { .. }
            | Op::Split { .. }
            | Op::Move { .. }
            | Op::SetProps { .. }
            | Op::SetPropsOn { .. }
            | Op::SetAttr { .. }
            | Op::SetKind { .. }
            | Op::Delete { .. }
            | Op::Merge { .. }
    )
}

fn well_formed(doc: &Document) -> Result<(), TestCaseError> {
    doc.check().map_err(TestCaseError::fail)?;
    let reloaded =
        Document::from_snapshot(&doc.snapshot()).map_err(|e| TestCaseError::fail(e.to_string()))?;
    prop_assert_eq!(reloaded.dump(), doc.dump(), "a snapshot lost or changed something");
    prop_assert_eq!(reloaded.state_hash(), doc.state_hash());
    prop_assert_eq!((doc.state_hash(), doc.visible_hash()), doc.hashes_from_scratch(), "stale hash");
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(cases(400)))]

    /// Accepting a suggestion leaves exactly what doing its edit directly would have; rejecting it leaves
    /// what a reader saw before; reopening either returns to the open suggestion.
    #[test]
    fn a_suggestion_resolves_to_the_edit_or_to_nothing(steps in prop::collection::vec(step(), 1..120)) {
        let root = id(0, 0);
        let mut plain = Document::new(root, KindId(0));
        let mut accepted = plain.clone();
        let mut used = BTreeSet::new();
        let mut oracle = Oracle::new(root);
        let mut generator = Gen { counters: BTreeMap::new(), last_typed: BTreeMap::new(), deletes: vec![], history: vec![] };
        for (n, step) in steps.iter().enumerate() {
            let op = generator.op(&oracle, step);
            let Ok((next, _)) = plain.apply(&op) else { continue };
            oracle.apply(&op).unwrap();
            generator.history.push(op.clone());
            if !can_be_suggested(&op) {
                accepted = accepted.apply(&op).unwrap().0;
                plain = next;
                continue;
            }
            let n = n as u64 + 1;
            let suggestion = id(6, n);
            // Resolving with the id the edit itself would have used makes the two documents comparable in full.
            let (resolver, other) = match &op {
                Op::Delete { op, .. } | Op::Merge { op, .. } => (*op, id(7, 2 * n)),
                _ => (id(7, 2 * n), id(7, 2 * n + 1)),
            };
            let open = [Op::OpenSuggestion { id: suggestion, data: None }, Op::Suggest { id: suggestion, op: Box::new(op.clone()) }];
            let resolve = |accept| Op::Resolve { op: resolver, id: suggestion, accept };
            let reopen = Op::Reopen { op: other, id: suggestion };

            let pending = accepted.apply_all(&open).map_err(|e| TestCaseError::fail(format!("{e} suggesting {op:?}")))?;
            well_formed(&pending)?;
            let done = pending.apply(&resolve(true)).unwrap().0;
            well_formed(&done)?;
            prop_assert_eq!(dump_real(done.root()), dump_real(next.root()), "accepted {:?}", &op);
            prop_assert_eq!(done.apply(&resolve(false)).unwrap().1, Outcome::NoOp, "closed twice");
            let back = done.apply(&reopen).unwrap().0;
            well_formed(&back)?;
            // The generator repeats deletions under one id; reopening then also lifts the earlier one.
            if used.insert(resolver) {
                prop_assert_eq!(reader_view(&back), reader_view(&pending), "accepted then reopened {:?}", &op);
            }

            // A split inside a deleted block, or one that brings a merged block back, cannot be taken back
            // exactly: the model leaves the tail in a live block.
            let exact = match &op {
                Op::Split { at, new_id } => {
                    !accepted.contains_node(*new_id) && accepted.anchor_container(at).is_some_and(|c| accepted.node(c).unwrap().is_live())
                }
                _ => true,
            };
            let undone = pending.apply(&resolve(false)).unwrap().0;
            well_formed(&undone)?;
            if exact {
                prop_assert_eq!(seen(&undone), seen(&accepted), "rejected {:?}", &op);
                let again = undone.apply(&reopen).unwrap().0;
                well_formed(&again)?;
                prop_assert_eq!(seen(&again), seen(&pending), "rejected then reopened {:?}", &op);
            }
            for (x, y) in [(&pending, &done), (&pending, &back), (&done, &undone), (&pending, &undone), (&accepted, &pending)] {
                prop_assert_eq!(x.dump() == y.dump(), x.state_hash() == y.state_hash(), "hash and content disagree");
            }
            accepted = done;
            plain = next;
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(cases(300)))]

    /// Bytes that are cut short, altered, or simply made up are refused or read as something well formed;
    /// reading never fails in any other way.
    #[test]
    fn damaged_bytes_are_refused_cleanly(
        steps in prop::collection::vec(step(), 1..80),
        cut in any::<Index>(),
        flips in prop::collection::vec((any::<Index>(), any::<u8>()), 1..4),
        noise in prop::collection::vec(any::<u8>(), 0..200),
    ) {
        let root = id(0, 0);
        let mut doc = Document::new(root, KindId(0));
        let mut oracle = Oracle::new(root);
        let mut generator = Gen { counters: BTreeMap::new(), last_typed: BTreeMap::new(), deletes: vec![], history: vec![] };
        let mut ops = Vec::new();
        for step in &steps {
            let op = generator.op(&oracle, step);
            if let Ok((next, _)) = doc.apply(&op) {
                oracle.apply(&op).unwrap();
                doc = next;
                generator.history.push(op.clone());
            }
            ops.push(op);
        }
        let whole = doc.snapshot();
        let txn = Txn { actor: ActorId::new(3), id: 7, base_seq: 2, ops: ops.into() };
        let sent = txn.encode();
        prop_assert_eq!(Txn::decode(&sent), Ok(txn.clone()));
        for (is_document, bytes) in [(true, &whole), (false, &sent)] {
            // A proper prefix of something well formed is never well formed itself.
            let short = &bytes[..cut.index(bytes.len())];
            if is_document {
                prop_assert!(Document::from_snapshot(short).is_err());
            } else {
                prop_assert!(Txn::decode(short).is_err());
            }
            let mut altered = bytes.clone();
            for (at, with) in &flips {
                let at = at.index(altered.len());
                altered[at] ^= with | 1;
            }
            for bytes in [&altered, &noise] {
                if let Ok(read) = Document::from_snapshot(bytes) {
                    read.check().map_err(TestCaseError::fail)?;
                }
                let _ = Txn::decode(bytes);
                let _ = Op::decode(bytes);
                let _ = ed_model::Commit::decode(bytes);
            }
        }
    }
}

#[test]
fn every_kind_of_value_survives_the_wire() {
    let values = [
        AttrValue::Null,
        AttrValue::Bool(true),
        AttrValue::Bool(false),
        AttrValue::Int(0),
        AttrValue::Int(-1),
        AttrValue::Int(1),
        AttrValue::Int(-64),
        AttrValue::Int(64),
        AttrValue::Int(i64::MIN),
        AttrValue::Int(i64::MAX),
        AttrValue::Str(Arc::from("")),
        AttrValue::Str(Arc::from("بند ١ — clause 😀")),
    ];
    for value in values {
        let op =
            Op::SetAttr { op: id(1, 1), node: id(0, 0), key: AttrKey(u32::MAX), value: Some(value.clone()) };
        let bytes = op.encode();
        assert_eq!(Op::decode(&bytes), Ok(op.clone()), "{value:?}");
        let mut longer = bytes.clone();
        longer.push(0);
        assert!(Op::decode(&longer).is_err(), "bytes after the end were accepted");
        let txn = Txn { actor: ActorId::new(u64::MAX), id: u64::MAX, base_seq: 0, ops: vec![op].into() };
        let mut longer = txn.encode();
        assert_eq!(Txn::decode(&longer), Ok(txn));
        longer.push(7);
        assert!(Txn::decode(&longer).is_err());
    }
    let doc = table().0;
    let mut bytes = doc.snapshot();
    assert_eq!(Document::from_snapshot(&bytes).unwrap().dump(), doc.dump());
    assert_eq!(cells_text(&Document::from_snapshot(&bytes).unwrap(), id(0, 2)), cells_text(&doc, id(0, 2)));
    bytes.push(0);
    assert!(Document::from_snapshot(&bytes).is_err());
    assert_eq!(Op::decode(&[9, 0]), Err(ed_model::DecodeError::Version));
}

/// What a reader sees, with no ids in it: kinds, attributes, text with its properties, table shape and
/// merged cells, and where each live range shows.
fn content(doc: &Document) -> String {
    use std::fmt::Write as _;
    fn walk(doc: &Document, node: &Node, path: &str, out: &mut String, paths: &mut BTreeMap<Id, String>) {
        if !node.is_live() {
            return;
        }
        paths.insert(node.id(), path.to_owned());
        let attrs: Vec<String> =
            node.attrs().filter_map(|(k, v, _)| v.map(|v| format!("{}={v:?}", k.0))).collect();
        let _ = write!(out, "{path} kind={} {attrs:?}", node.kind().0);
        match node.body() {
            Body::Leaf => out.push('\n'),
            Body::Inline(runs) => {
                let mut pieces: Vec<(String, String)> = Vec::new();
                for run in runs.iter().filter(|run| run.is_live()) {
                    let props = format!(
                        "{:?}",
                        run.props().iter().map(|(k, v)| (k.raw(), v.clone())).collect::<Vec<_>>()
                    );
                    match pieces.last_mut() {
                        Some((text, same)) if *same == props => text.push_str(run.text()),
                        _ => pieces.push((run.text().to_owned(), props)),
                    }
                }
                let _ = writeln!(out, " {pieces:?}");
            }
            Body::Blocks(children) => {
                out.push('\n');
                let live = children.iter().filter(|child| child.node().is_live());
                for (index, child) in live.enumerate() {
                    walk(doc, child.node(), &format!("{path}/{index}"), out, paths);
                }
            }
            Body::Grid(grid) => {
                let rows: Vec<Id> =
                    grid.rows().filter(|line| line.is_live()).map(ed_model::Line::id).collect();
                let cols: Vec<Id> =
                    grid.cols().filter(|line| line.is_live()).map(ed_model::Line::id).collect();
                let _ = writeln!(out, " {}x{}", rows.len(), cols.len());
                for (r, row) in rows.iter().enumerate() {
                    for (c, col) in cols.iter().enumerate() {
                        let mut inside = String::new();
                        if let Some(cell) = grid.cell(*row, *col) {
                            walk(doc, cell, &format!("{path}/{r}.{c}"), &mut inside, paths);
                        }
                        // A cell nobody wrote in reads the same whether or not it was ever created.
                        let child = format!("{path}/{r}.{c}/0 kind={} [] []\n", grid.child_kind().0);
                        let blank = format!("{path}/{r}.{c} kind={} []\n", grid.cell_kind().0);
                        if inside.is_empty() || inside == format!("{blank}{child}") || inside == blank {
                            inside = format!("{path}/{r}.{c} blank\n");
                        }
                        out.push_str(&inside);
                    }
                }
                let mut regions = Vec::new();
                for (region, found) in grid.regions().filter(|(_, region)| region.is_live()) {
                    let _ = found;
                    if let Some((covered_rows, covered_cols)) = doc.region_lines(region) {
                        let at = |lines: &[Id], all: &[Id]| -> Vec<usize> {
                            lines
                                .iter()
                                .filter_map(|line| all.iter().position(|found| found == line))
                                .collect()
                        };
                        // A merged region whose rows or columns are all deleted is not there for a reader.
                        let (over_rows, over_cols) = (at(&covered_rows, &rows), at(&covered_cols, &cols));
                        if !over_rows.is_empty() && !over_cols.is_empty() {
                            regions.push((over_rows, over_cols));
                        }
                    }
                }
                regions.sort();
                let _ = writeln!(out, "{path} regions {regions:?}");
            }
        }
    }
    let mut out = String::new();
    let mut paths = BTreeMap::new();
    walk(doc, doc.root(), "", &mut out, &mut paths);
    let mut ranges = Vec::new();
    for (_, range) in doc.ranges() {
        if let Some(ends) = doc.range_as_seen(range) {
            let place = |(node, offset): (Id, u64)| {
                format!("{}@{offset}", paths.get(&node).cloned().unwrap_or_default())
            };
            ranges.push(format!("{} {:?} {} {}", range.kind.0, range.data, place(ends[0]), place(ends[1])));
        }
    }
    ranges.sort();
    let _ = write!(out, "ranges {ranges:?}");
    out
}

proptest! {
    #![proptest_config(ProptestConfig { cases: cases(256), ..ProptestConfig::default() })]

    /// Restoring an earlier version makes the document read exactly as it did then, whatever was done
    /// since, purges included; restoring again has nothing left to do.
    #[test]
    fn restoring_a_version_brings_back_what_a_reader_saw(
        steps in prop::collection::vec(step(), 1..120),
        cut in any::<Index>(),
        purge in 0..3u64,
    ) {
        let root = id(0, 0);
        let mut doc = Document::new(root, KindId(0));
        let mut oracle = Oracle::new(root);
        let mut generator = Gen { counters: BTreeMap::new(), last_typed: BTreeMap::new(), deletes: vec![], history: vec![] };
        let mut seq = 0u64;
        let at = cut.index(steps.len());
        let mut old = doc.clone();
        for (index, step) in steps.iter().enumerate() {
            if index == at {
                old = doc.clone();
            }
            let op = generator.op(&oracle, step);
            if let Ok((next, _)) = doc.apply_at(&op, seq + 1) {
                seq += 1;
                oracle.apply(&op).unwrap();
                doc = next;
            }
        }
        if purge > 0 {
            doc = doc.purge_before(if purge == 1 { seq + 1 } else { seq / 2 }).unwrap();
        }
        let mut counter = 1u64;
        let mut fresh = |n: u64| {
            let first = id(77, counter);
            counter += n;
            Some(first)
        };
        let ops = doc.restore_ops(&old, &mut fresh).expect("no restore");
        let restored = doc.apply_all(&ops).map_err(|fail| TestCaseError::fail(format!("{fail}: {ops:?}")))?;
        restored.check().map_err(TestCaseError::fail)?;
        prop_assert_eq!(content(&restored), content(&old), "ops: {:?}", ops);
        // Where everything could be brought back under its own id, a second restore finds nothing to do.
        // Where something had to be made again, it has a new id and will be made again each time.
        let remade = |op: &Op| {
            matches!(
                op,
                Op::InsertNode { .. }
                    | Op::InsertText { .. }
                    | Op::InsertLine { .. }
                    | Op::SetRegion { .. }
                    | Op::PutRange { .. }
            )
        };
        if !ops.iter().any(remade) {
            let again = restored.restore_ops(&old, &mut fresh).expect("no restore");
            prop_assert_eq!(again, vec![], "a restored document still differs from the version");
            prop_assert!(restored.redline(&old).is_empty(), "{:?}", restored.redline(&old));
        }
        check_redline(&doc, &old)?;
        check_redline(&restored, &doc)?;
        if at == 0 && purge == 0 {
            prop_assert!(doc.restore_ops(&doc, &mut fresh).unwrap().is_empty());
        }
    }
}

/// Everything a reader sees, id by id: characters with their properties, nodes with kind and attributes,
/// rows and columns, and the nodes in reading order.
#[derive(Default)]
struct SeenIds {
    chars: BTreeMap<Id, String>,
    nodes: BTreeMap<Id, String>,
    lines: BTreeSet<Id>,
    order: Vec<Id>,
}

fn seen_ids(doc: &Document) -> SeenIds {
    fn walk(node: &Node, out: &mut SeenIds) {
        if !node.is_live() {
            return;
        }
        let attrs: Vec<String> =
            node.attrs().filter_map(|(k, v, _)| v.map(|v| format!("{}={v:?}", k.0))).collect();
        out.nodes.insert(node.id(), format!("{} {attrs:?}", node.kind().0));
        out.order.push(node.id());
        match node.body() {
            Body::Leaf => {}
            Body::Inline(runs) => {
                for run in runs.iter().filter(|run| run.is_live()) {
                    let props = format!(
                        "{:?}",
                        run.props().iter().map(|(k, v)| (k.raw(), v.clone())).collect::<Vec<_>>()
                    );
                    for offset in 0..run.len() {
                        out.chars.insert(id(run.actor().get(), run.start() + offset), props.clone());
                    }
                }
            }
            Body::Blocks(children) => children.iter().for_each(|child| walk(child.node(), out)),
            Body::Grid(grid) => {
                let live = |lines: Vec<&ed_model::Line>| -> Vec<Id> {
                    lines.into_iter().filter(|line| line.is_live()).map(ed_model::Line::id).collect()
                };
                let (rows, cols) = (live(grid.rows().collect()), live(grid.cols().collect()));
                out.lines.extend(rows.iter().chain(cols.iter()).copied());
                for row in &rows {
                    for col in &cols {
                        let Some(cell) = grid.cell(*row, *col) else { continue };
                        // A cell nobody wrote in is left out, as if it had never been created.
                        let mut inside = SeenIds::default();
                        walk(cell, &mut inside);
                        let born = ed_model::cell_child_id(node.id(), *row, *col);
                        let blank_cell = format!("{} []", grid.cell_kind().0);
                        let blank_child = format!("{} []", grid.child_kind().0);
                        let untouched = inside.chars.is_empty()
                            && inside.nodes.get(&cell.id()) == Some(&blank_cell)
                            && (inside.order.len() == 1
                                || (inside.order.len() == 2
                                    && inside.nodes.get(&born) == Some(&blank_child)));
                        if !untouched {
                            walk(cell, out);
                        }
                    }
                }
            }
        }
    }
    let mut out = SeenIds::default();
    walk(doc.root(), &mut out);
    out
}

/// The redline of `new` against `old` says exactly what an id-by-id comparison of the two says.
fn check_redline(new: &Document, old: &Document) -> Result<(), TestCaseError> {
    let redline = new.redline(old);
    let (then, now) = (seen_ids(old), seen_ids(new));
    let all = |seen: &SeenIds| -> BTreeSet<Id> {
        seen.chars.keys().chain(seen.nodes.keys()).chain(seen.lines.iter()).copied().collect()
    };
    let flat = |set: &IdRangeSet| -> BTreeSet<Id> { ids_of(set).into_iter().flatten().collect() };
    let (had, has) = (all(&then), all(&now));
    prop_assert_eq!(flat(&redline.inserted), has.difference(&had).copied().collect::<BTreeSet<_>>());
    prop_assert_eq!(flat(&redline.deleted), had.difference(&has).copied().collect::<BTreeSet<_>>());
    let differs = |a: &BTreeMap<Id, String>, b: &BTreeMap<Id, String>| -> BTreeSet<Id> {
        a.iter()
            .filter(|(id, value)| b.get(*id).is_some_and(|other| other != *value))
            .map(|(id, _)| *id)
            .collect()
    };
    prop_assert_eq!(flat(&redline.restyled), differs(&now.chars, &then.chars));
    prop_assert_eq!(
        redline.changed.iter().copied().collect::<BTreeSet<_>>(),
        differs(&now.nodes, &then.nodes)
    );
    // Leaving the moved nodes out, the nodes seen in both are in the same order in both.
    let moved: BTreeSet<Id> = redline.moved.iter().copied().collect();
    let stay = |seen: &SeenIds, other: &SeenIds| -> Vec<Id> {
        seen.order
            .iter()
            .filter(|id| other.nodes.contains_key(*id) && !moved.contains(*id))
            .copied()
            .collect()
    };
    prop_assert_eq!(stay(&now, &then), stay(&then, &now), "moved: {:?}", moved);
    let common = |seen: &SeenIds, other: &SeenIds| -> Vec<Id> {
        seen.order.iter().filter(|id| other.nodes.contains_key(*id)).copied().collect()
    };
    if common(&now, &then) == common(&then, &now) {
        prop_assert!(moved.is_empty(), "nothing moved, yet {:?}", moved);
    }
    Ok(())
}

#[test]
fn cell_replacements_count_unicode_once_even_after_hiding_and_restoring_a_column() {
    let (doc, grid, _, cols) = table();
    let counts = |doc: &Document| {
        let summary = doc.node(grid).unwrap().summary();
        (summary.visible_chars, summary.visible_utf16, summary.total_chars, summary.visible_nodes)
    };
    let before = counts(&doc);
    let write = Op::InsertText {
        id0: id(2, 1),
        at: Anchor::Elem(id(0, 101), Side::After),
        text: Arc::from("س🚲"),
        props: TextProps::Inherit,
    };
    let edited = doc.apply(&write).unwrap().0;
    assert_eq!(counts(&edited), (6, 7, 6, before.3));
    let mut elems = IdRangeSet::new();
    elems.insert_id(cols[1]);
    let hidden = edited.apply(&Op::Delete { op: id(1, 1), elems: elems.clone() }).unwrap().0;
    let hidden = hidden
        .apply(&Op::InsertText {
            id0: id(3, 1),
            at: Anchor::Elem(id(0, 101), Side::After),
            text: Arc::from("A"),
            props: TextProps::Inherit,
        })
        .unwrap()
        .0;
    assert_eq!(counts(&hidden), (2, 2, 7, before.3 - 4));
    let restored = hidden.apply(&Op::Restore { op: id(1, 1), elems }).unwrap().0;
    assert_eq!(counts(&restored), (7, 8, 7, before.3));
    assert_eq!(counts(&doc), before);
}
