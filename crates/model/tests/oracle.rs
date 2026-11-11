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
    reason = "test code"
)]

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use ed_base::{ActorId, ElemId, IdRange, IdRangeSet};
use ed_model::{
    Anchor, AttrKey, AttrValue, Body, Document, Fail, KindId, Node, NodePos, Op, Outcome, PropChange,
    PropKey, Props, RangeKind, Shape, Side, TextProps,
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
    shape: Shape,
    parent: Option<Id>,
    children: Vec<Id>,
    text: Vec<Ch>,
    del: BTreeSet<Id>,
    merged: Option<(Id, Id, Anchor)>,
    attrs: BTreeMap<u32, (Option<AttrValue>, Id)>,
}

impl ONode {
    fn new(kind: u32, shape: Shape, parent: Option<Id>) -> Self {
        Self {
            kind,
            shape,
            parent,
            children: vec![],
            text: vec![],
            del: BTreeSet::new(),
            merged: None,
            attrs: BTreeMap::new(),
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

fn change_props(chars: &mut [Ch], changes: &[PropChange]) {
    for c in chars {
        for (key, value) in changes {
            match value {
                Some(value) => c.props.insert(key.raw(), value.clone()),
                None => c.props.remove(&key.raw()),
            };
        }
    }
}

impl Oracle {
    fn new(root: Id) -> Self {
        Self {
            root,
            nodes: BTreeMap::from([(root, ONode::new(0, Shape::Blocks, None))]),
            home: BTreeMap::new(),
            ranges: BTreeMap::new(),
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
                if existing > 0
                    || ids.iter().any(|i| self.nodes.contains_key(i) || self.ranges.contains_key(i))
                {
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
                for (from, to) in spans {
                    let (b1, i1) = self.resolve(*from)?;
                    let (b2, i2) = self.resolve(*to)?;
                    if b1 == b2 {
                        change_props(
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
                        change_props(&mut text[low..high], changes);
                    }
                }
            }
            Op::SetPropsOn { elems, changes } => {
                let ids: Vec<Id> = ids_of(elems).into_iter().flatten().collect();
                if ids.iter().any(|i| !self.home.contains_key(i)) {
                    return Err(Fail::Dependency);
                }
                for i in ids {
                    let text = &mut self.nodes.get_mut(&self.home[&i]).unwrap().text;
                    change_props(std::slice::from_mut(text.iter_mut().find(|c| c.id == i).unwrap()), changes);
                }
            }
            Op::InsertNode { id, kind, shape, pos } => {
                if self.nodes.contains_key(id) {
                    return Ok(Outcome::NoOp);
                }
                if self.home.contains_key(id) || self.ranges.contains_key(id) {
                    return Err(Fail::Invalid);
                }
                let (parent, after) = self.place(*pos)?;
                if self.nodes[&parent].shape != Shape::Blocks {
                    return Err(Fail::Invalid);
                }
                self.nodes.insert(*id, ONode::new(kind.0, *shape, None));
                self.attach(*id, parent, after);
            }
            Op::Delete { op, elems } => self.set_deleted(*op, elems, true)?,
            Op::Restore { op, elems } => self.set_deleted(*op, elems, false)?,
            Op::Split { at, new_id } => {
                if self.home.contains_key(new_id) || self.ranges.contains_key(new_id) {
                    return Err(Fail::Invalid);
                }
                let reuse = match self.nodes.get(new_id) {
                    Some(n) if n.merged.is_some() => true,
                    Some(_) => return Ok(Outcome::NoOp),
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
                let (parent, after) = self.place(*pos)?;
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
                if self.nodes[&parent].shape != Shape::Blocks {
                    return Err(Fail::Invalid);
                }
                self.detach(*node);
                self.attach(*node, parent, after);
            }
            Op::SetAttr { op, node, key, value } => {
                let n = self.nodes.get_mut(node).ok_or(Fail::Dependency)?;
                n.attrs.insert(key.0, (value.clone(), *op));
            }
            Op::PutRange { id, kind, start, end, data } => {
                if self.ranges.contains_key(id) {
                    return Ok(Outcome::NoOp);
                }
                if self.nodes.contains_key(id) || self.home.contains_key(id) {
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

    fn preorder(&self, n: Id, out: &mut Vec<Id>) {
        out.push(n);
        for child in &self.nodes[&n].children {
            self.preorder(*child, out);
        }
    }

    fn set_deleted(&mut self, op: Id, elems: &IdRangeSet, deleted: bool) -> Result<(), Fail> {
        let ranges = ids_of(elems);
        for range in &ranges {
            let known = |i: &Id| {
                self.home.contains_key(i) || self.nodes.contains_key(i) || self.ranges.contains_key(i)
            };
            if range.iter().any(|i| !known(i)) {
                return Err(Fail::Dependency);
            }
        }
        if ranges.iter().flatten().any(|i| *i == self.root) {
            return Err(Fail::Invalid);
        }
        for i in ranges.iter().flatten() {
            let set = match self.home.get(i) {
                Some(b) => {
                    &mut self.nodes.get_mut(b).unwrap().text.iter_mut().find(|c| c.id == *i).unwrap().del
                }
                None if self.ranges.contains_key(i) => &mut self.ranges.get_mut(i).unwrap().del,
                None => &mut self.nodes.get_mut(i).unwrap().del,
            };
            if deleted {
                set.insert(op);
            } else {
                set.remove(&op);
            }
        }
        Ok(())
    }

    fn dump(&self, n: Id) -> Dump {
        let node = &self.nodes[&n];
        Dump {
            id: n,
            kind: node.kind,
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
            let below = self.totals(*child);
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
    shape: Shape,
    del: Vec<Id>,
    merged: Option<(Id, Id, Anchor)>,
    attrs: Vec<(u32, Option<AttrValue>, Id)>,
    text: Vec<(Id, char, Vec<Id>, Vec<(u32, AttrValue)>)>,
    children: Vec<Dump>,
}

fn dump_real(node: &Node) -> Dump {
    let mut dump = Dump {
        id: node.id(),
        kind: node.kind().0,
        shape: Shape::Leaf,
        del: node.deleted_by().iter().collect(),
        merged: node.merged().map(|m| (m.op, m.into, m.boundary)),
        attrs: node.attrs().map(|(k, v, w)| (k.0, v.cloned(), w)).collect(),
        text: vec![],
        children: vec![],
    };
    match node.body() {
        Body::Leaf => {}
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
    (0..29u8, 1..4u8, any::<Index>(), any::<Index>(), any::<Index>(), any::<bool>(), "[ab م😀]{1,5}")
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
                let shape = [Shape::Inline, Shape::Inline, Shape::Blocks, Shape::Leaf][step.a.index(4)];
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
        for step in &steps {
            let op = generator.op(&oracle, step);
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
