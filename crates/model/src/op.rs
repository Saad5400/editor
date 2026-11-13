//! The closed set of operations and how each one changes a document.

use std::collections::BTreeMap;
use std::sync::Arc;

use ed_base::{ElemId, IdRange, IdRangeSet, OrderKey};

use crate::doc::{Document, LineLoc, NodeLoc, Range, RunLoc};
use crate::grid::{GridBody, Line, Region, cell_child_id, cell_id, overlaps};
use crate::hash::Cached;
use crate::node::{Body, Child, MergeRecord, Node, child_index, run_index};
use crate::seq::{Bias, Seq};
use crate::suggest::{Proposed, SuggestionId};
use crate::text::{DelSet, RUN_CAP, TextRun, UNSEQUENCED, VisibleUtf16};
use crate::types::{
    Anchor, AttrKey, AttrValue, Axis, Fail, KindId, LineId, NodeId, NodePos, OpId, Outcome, PropChange,
    Props, RangeId, RangeKind, RegionId, Shape, Side, TextProps,
};

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Op {
    /// Characters `id0, id0+1, …` placed on the anchored side of the anchor element, wherever it is now.
    InsertText {
        id0: ElemId,
        at: Anchor,
        text: Arc<str>,
        props: TextProps,
    },
    /// An empty node.
    InsertNode {
        id: NodeId,
        kind: KindId,
        shape: Shape,
        pos: NodePos,
    },
    /// Add `op` to the deletion set of every character and node in `elems`.
    Delete {
        op: OpId,
        elems: IdRangeSet,
    },
    /// Remove `op` from the deletion set of every character and node in `elems`.
    Restore {
        op: OpId,
        elems: IdRangeSet,
    },
    /// Move everything after the anchor into `new_id`, placed right after the container.
    Split {
        at: Anchor,
        new_id: NodeId,
    },
    /// Merge `right` into its previous live sibling; `right` stays as a tombstone with a forwarding record.
    Merge {
        op: OpId,
        right: NodeId,
    },
    Move {
        node: NodeId,
        pos: NodePos,
    },
    /// Change the properties of every character now between each pair of anchors, deleted ones included.
    SetProps {
        spans: Vec<(Anchor, Anchor)>,
        changes: Vec<PropChange>,
    },
    /// Change the properties of exactly these characters.
    SetPropsOn {
        elems: IdRangeSet,
        changes: Vec<PropChange>,
    },
    /// A new range between two character anchors.
    PutRange {
        id: RangeId,
        kind: RangeKind,
        start: Anchor,
        end: Anchor,
        data: Option<AttrValue>,
    },
    /// Register write on a range's data: the last one applied wins.
    SetRangeData {
        op: OpId,
        id: RangeId,
        data: Option<AttrValue>,
    },
    /// A new row or column after line `after`, or first when `after` is `None`.
    InsertLine {
        axis: Axis,
        id: LineId,
        grid: NodeId,
        after: Option<LineId>,
    },
    /// Merge the cells between two corners. Refused if it overlaps a live region.
    SetRegion {
        id: RegionId,
        grid: NodeId,
        r1: LineId,
        c1: LineId,
        r2: LineId,
        c2: LineId,
    },
    /// Create the cell at (row, column) with its first text block, if it does not exist yet. Their ids are
    /// [`cell_id`](crate::cell_id) and [`cell_child_id`](crate::cell_child_id).
    Materialise {
        grid: NodeId,
        row: LineId,
        col: LineId,
    },
    /// Register write: the last one applied wins.
    SetAttr {
        op: OpId,
        node: NodeId,
        key: AttrKey,
        value: Option<AttrValue>,
    },
    /// Register write on a node's kind: the last one applied wins.
    SetKind {
        op: OpId,
        node: NodeId,
        kind: KindId,
    },
    /// A new, open suggestion.
    OpenSuggestion {
        id: SuggestionId,
        data: Option<AttrValue>,
    },
    /// `op` as part of suggestion `id`: a deletion or a merge is only proposed, anything else is done and
    /// recorded so that rejecting the suggestion takes it back.
    Suggest {
        id: SuggestionId,
        op: Box<Op>,
    },
    /// Accept or reject an open suggestion. The first to do so wins.
    Resolve {
        op: OpId,
        id: SuggestionId,
        accept: bool,
    },
    /// Open a closed suggestion again.
    Reopen {
        op: OpId,
        id: SuggestionId,
    },
    /// Withdraw a proposal from an open suggestion.
    Retract {
        id: SuggestionId,
        what: Proposed,
    },
}

/// A resolved insertion point: before character `offset` of the run with this key, or the container start.
pub(crate) struct Place {
    pub(crate) container: NodeId,
    pub(crate) run: Option<(OrderKey, u64)>,
}

pub(crate) fn overlap(first: u64, len: u64, start: u64, end: u64) -> (u64, u64) {
    let low = start.max(first).saturating_sub(first);
    let high = end.min(first.saturating_add(len)).saturating_sub(first);
    (low, high.max(low))
}

/// A run whose properties an operation changed, and what they were before.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PropEdit {
    pub range: IdRange,
    pub old: Props,
}

fn note(run: &TextRun, changes: &[PropChange], edits: &mut Vec<PropEdit>) {
    if run.props.with(changes) != run.props {
        let range = IdRange { actor: run.actor, start: run.start, end: run.start.saturating_add(run.len()) };
        edits.push(PropEdit { range, old: run.props.clone() });
    }
}

/// Where an anchor resolves.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct AnchorPos {
    pub container: NodeId,
    /// UTF-16 units of visible text before the anchor.
    pub offset: u64,
    /// False when the anchored character is deleted; the offset is then where it would be.
    pub on_live_text: bool,
}

fn inline(node: &Node) -> Result<&Seq<TextRun>, Fail> {
    match &node.body {
        Body::Inline(runs) => Ok(runs),
        _ => Err(Fail::Invalid),
    }
}

fn grid_of(node: &Node) -> Result<&GridBody, Fail> {
    match &node.body {
        Body::Grid(grid) => Ok(grid),
        _ => Err(Fail::Invalid),
    }
}

fn blocks(node: &Node) -> Result<&Seq<Child>, Fail> {
    match &node.body {
        Body::Blocks(children) => Ok(children),
        _ => Err(Fail::Invalid),
    }
}

fn with_runs(node: &Node, runs: Seq<TextRun>) -> Node {
    Node { body: Body::Inline(runs), ..node.clone() }
}

impl Document {
    /// The document after `op`, or the reason it was refused. `self` is never changed.
    pub fn apply(&self, op: &Op) -> Result<(Self, Outcome), Fail> {
        self.apply_at(op, UNSEQUENCED)
    }

    /// Apply `op` as part of commit number `seq`, which stamps what it deletes.
    pub fn apply_at(&self, op: &Op, seq: u64) -> Result<(Self, Outcome), Fail> {
        let mut stamped = self.clone();
        stamped.now = seq;
        let (mut next, outcome, _) = stamped.apply_recording(op)?;
        next.now = UNSEQUENCED;
        Ok((next, outcome))
    }

    /// All of `ops` or none of them, as commit number `seq`.
    pub fn apply_all_at(&self, ops: &[Op], seq: u64) -> Result<Self, Fail> {
        let mut next = self.clone();
        for op in ops {
            next = next.apply_at(op, seq)?.0;
        }
        Ok(next)
    }

    /// Like [`Document::apply`], and also reports every run whose properties changed, with what they were.
    pub fn apply_recording(&self, op: &Op) -> Result<(Self, Outcome, Vec<PropEdit>), Fail> {
        let mut edits = Vec::new();
        let mut next = self.clone();
        let outcome = match op {
            Op::InsertText { id0, at, text, props } => next.insert_text(*id0, at, text, props)?,
            Op::InsertNode { id, kind, shape, pos } => next.insert_node(*id, *kind, *shape, *pos)?,
            Op::Delete { op, elems } => next.set_deleted(*op, elems, true)?,
            Op::Restore { op, elems } => next.set_deleted(*op, elems, false)?,
            Op::Split { at, new_id } => next.split(at, *new_id)?,
            Op::Merge { op, right } => next.merge(*op, *right)?,
            Op::Move { node, pos } => next.move_node(*node, *pos)?,
            Op::SetProps { spans, changes } => next.set_props(spans, changes, &mut edits)?,
            Op::SetPropsOn { elems, changes } => next.set_props_on(elems, changes, &mut edits)?,
            Op::SetAttr { op, node, key, value } => next.set_attr(*op, *node, *key, value.clone())?,
            Op::PutRange { id, kind, start, end, data } => {
                next.put_range(*id, *kind, *start, *end, data.clone())?
            }
            Op::SetRangeData { op, id, data } => next.set_range_data(*op, *id, data.clone())?,
            Op::InsertLine { axis, id, grid, after } => next.insert_line(*axis, *id, *grid, *after)?,
            Op::SetRegion { id, grid, r1, c1, r2, c2 } => {
                next.set_region(*id, *grid, [*r1, *c1, *r2, *c2])?
            }
            Op::Materialise { grid, row, col } => next.materialise(*grid, *row, *col)?,
            Op::SetKind { op, node, kind } => next.set_kind(*op, *node, *kind)?,
            Op::OpenSuggestion { id, data } => next.open_suggestion(*id, data.clone())?,
            Op::Suggest { id, op } => next.suggest(*id, op, &mut edits)?,
            Op::Resolve { op, id, accept } => next.close_suggestion(*op, *id, *accept)?,
            Op::Reopen { op, id } => next.reopen(*op, *id)?,
            Op::Retract { id, what } => next.retract(*id, what)?,
        };
        // An operation with no effect hands back the very same document, whatever it rebuilt on the way.
        if outcome == Outcome::NoOp {
            return Ok((self.clone(), outcome, edits));
        }
        Ok((next, outcome, edits))
    }

    /// All of `ops` or none of them.
    pub fn apply_all(&self, ops: &[Op]) -> Result<Self, Fail> {
        let mut next = self.clone();
        for op in ops {
            next = next.apply(op)?.0;
        }
        Ok(next)
    }

    /// The properties of the characters in `range`, as maximal pieces in id order. Unknown ids are skipped.
    pub fn char_props(&self, range: IdRange) -> Vec<(IdRange, Props)> {
        let mut found = Vec::new();
        for (first, loc) in self.runs_in(range.actor, range.start, range.end) {
            let (low, high) = overlap(first, loc.len, range.start, range.end);
            let Ok(node) = self.fetch(loc.container) else {
                continue;
            };
            let Body::Inline(runs) = &node.body else {
                continue;
            };
            if let Some(run) = run_index(runs, &loc.key).and_then(|index| runs.get(index)) {
                let piece = IdRange {
                    actor: range.actor,
                    start: first.saturating_add(low),
                    end: first.saturating_add(high),
                };
                found.push((piece, run.props.clone()));
            }
        }
        found
    }

    /// Who took characters out: the actor of the operation that first deleted the first of them
    /// that is deleted, or — where the characters went with what held them — that deleted their
    /// block, or the row or the column of the table they stood in. None while they are all there,
    /// or where the document does not know them.
    pub fn taken_out_by(&self, range: IdRange) -> Option<ed_base::ActorId> {
        let first = |del: &crate::text::DelSet| {
            del.stamps().min_by_key(|(op, seq)| (*seq, *op)).map(|(op, _)| op.actor())
        };
        for (_, loc) in self.runs_in(range.actor, range.start, range.end) {
            let Ok(node) = self.fetch(loc.container) else {
                continue;
            };
            let Body::Inline(runs) = &node.body else {
                continue;
            };
            let run = run_index(runs, &loc.key).and_then(|index| runs.get(index));
            if let Some(who) = run.and_then(|run| first(run.deleted_by())) {
                return Some(who);
            }
            // Up through what holds the block: the block itself, then each holder, and for a
            // cell of a table its row and its column.
            let mut at = Some(loc.container);
            while let Some(id) = at {
                let Ok(held) = self.fetch(id) else {
                    break;
                };
                if let Some(who) = first(held.deleted_by()) {
                    return Some(who);
                }
                at = self.parent_of(id);
                let Some(holder) = at.and_then(|up| self.fetch(up).ok()) else {
                    continue;
                };
                let Body::Grid(grid) = &holder.body else {
                    continue;
                };
                let lines = grid.rows().flat_map(|row| grid.cols().map(move |col| (row, col)));
                let cell = lines
                    .into_iter()
                    .find(|(row, col)| at.is_some_and(|up| cell_id(up, row.id(), col.id()) == id));
                if let Some(who) =
                    cell.and_then(|(row, col)| first(row.deleted_by()).or_else(|| first(col.deleted_by())))
                {
                    return Some(who);
                }
            }
        }
        None
    }

    /// Where an anchor is now: its container and the UTF-16 offset in that container's visible text.
    pub fn anchor_offset(&self, anchor: &Anchor) -> Option<AnchorPos> {
        let place = self.resolve(anchor).ok()?;
        let node = self.fetch(place.container).ok()?;
        let Body::Inline(runs) = &node.body else {
            return None;
        };
        let Some((key, chars)) = place.run else {
            return Some(AnchorPos { container: place.container, offset: 0, on_live_text: true });
        };
        let index = run_index(runs, &key)?;
        let run = runs.get(index)?;
        let before = runs.summary_before(index).visible_utf16;
        let inside = if run.is_live() { run.utf16_before(chars) } else { 0 };
        Some(AnchorPos {
            container: place.container,
            offset: before.saturating_add(inside),
            on_live_text: run.is_live(),
        })
    }

    /// An anchor for UTF-16 offset `offset` of `container`'s visible text. `Side::After` attaches it to the
    /// character before the offset (typing forwards); `Side::Before` to the character at the offset.
    /// `None` if the offset is past the end or inside a surrogate pair.
    pub fn anchor_at(&self, container: NodeId, offset: u64, attach: Side) -> Option<Anchor> {
        let node = self.fetch(container).ok()?;
        let Body::Inline(runs) = &node.body else {
            return None;
        };
        let total = runs.summary().visible_utf16;
        let previous = || {
            let found = runs.seek(&VisibleUtf16(offset), Bias::Left);
            let run = runs.get(found.index)?;
            let chars = if found.start.0.saturating_add(run.utf16_len()) == offset {
                run.len()
            } else {
                run.char_at_utf16(offset.saturating_sub(found.start.0))?
            };
            Some(Anchor::Elem(run.id_at(chars.checked_sub(1)?)?, Side::After))
        };
        let next = || {
            let found = runs.seek(&VisibleUtf16(offset), Bias::Right);
            let run = runs.get(found.index)?;
            let chars = run.char_at_utf16(offset.saturating_sub(found.start.0))?;
            Some(Anchor::Elem(run.id_at(chars)?, Side::Before))
        };
        let (first, second) = match attach {
            Side::After => (offset > 0, offset < total),
            Side::Before => (offset < total, offset > 0),
        };
        let pick = |want_next: bool| if want_next { next() } else { previous() };
        let wants_next = attach == Side::Before;
        if first {
            return pick(wants_next);
        }
        if second {
            return pick(!wants_next);
        }
        Some(match runs.first().and_then(|run| run.id_at(0)) {
            Some(id) => Anchor::Elem(id, Side::Before),
            None => Anchor::Start(container),
        })
    }

    /// The live rows and live columns a region covers now, in order.
    pub fn region_lines(&self, id: RegionId) -> Option<(Vec<LineId>, Vec<LineId>)> {
        let node = self.fetch(*self.regions.get(&id)?).ok()?;
        let Body::Grid(grid) = &node.body else {
            return None;
        };
        let extent = self.region_extent(grid, grid.regions.get(&id)?)?;
        let live = |lines: &Seq<Line>, (low, high): (usize, usize)| -> Vec<LineId> {
            let count = high.saturating_sub(low).saturating_add(1);
            lines.iter_from(low).take(count).filter(|line| line.is_live()).map(|line| line.id).collect()
        };
        Some((live(&grid.rows, extent.rows), live(&grid.cols, extent.cols)))
    }

    /// The text container an anchor points into now, following merges.
    pub fn anchor_container(&self, anchor: &Anchor) -> Option<NodeId> {
        self.resolve(anchor).ok().map(|place| place.container)
    }

    pub(crate) fn resolve(&self, anchor: &Anchor) -> Result<Place, Fail> {
        let mut anchor = *anchor;
        for _ in 0..=self.nodes.len() {
            match anchor {
                Anchor::Elem(id, side) => {
                    let loc = self.locate_char(id).ok_or(Fail::Dependency)?;
                    let offset =
                        id.counter().saturating_sub(loc.first).saturating_add(u64::from(side == Side::After));
                    return Ok(Place { container: loc.container, run: Some((loc.key, offset)) });
                }
                Anchor::Start(node) => {
                    let found = self.fetch(node)?;
                    if let Some(merge) = &found.merged {
                        anchor = merge.boundary;
                        continue;
                    }
                    inline(&found)?;
                    return Ok(Place { container: node, run: None });
                }
            }
        }
        Err(Fail::Invalid)
    }

    fn index_run(&mut self, container: NodeId, run: &TextRun) {
        let loc = RunLoc { container, key: run.key.clone(), len: run.len() };
        self.runs = self.runs.insert((run.actor, run.start), loc);
    }

    /// Make `at` a boundary between runs, splitting one if needed. Returns the runs and the boundary index.
    fn cut(
        &mut self,
        runs: &Seq<TextRun>,
        container: NodeId,
        at: Option<&(OrderKey, u64)>,
    ) -> Result<(Seq<TextRun>, usize), Fail> {
        let Some((key, offset)) = at else {
            return Ok((runs.clone(), 0));
        };
        let index = run_index(runs, key).ok_or(Fail::Invalid)?;
        let run = runs.get(index).ok_or(Fail::Invalid)?;
        let after = index.saturating_add(1);
        if *offset == 0 {
            return Ok((runs.clone(), index));
        }
        if *offset >= run.len() {
            return Ok((runs.clone(), after));
        }
        let right_key = OrderKey::between(Some(&run.key), runs.get(after).map(|next| &next.key));
        let (left, right) = run.split(*offset, right_key).ok_or(Fail::Invalid)?;
        self.index_run(container, &left);
        self.index_run(container, &right);
        let pair: Seq<TextRun> = [left, right].into_iter().collect();
        let runs = runs.splice(index..after, &pair).map_err(|_| Fail::Invalid)?;
        Ok((runs, after))
    }

    fn insert_text(
        &mut self,
        id0: ElemId,
        at: &Anchor,
        text: &Arc<str>,
        props: &TextProps,
    ) -> Result<Outcome, Fail> {
        let count = u64::try_from(text.chars().count()).map_err(|_| Fail::Invalid)?;
        if count == 0 {
            return Ok(Outcome::NoOp);
        }
        let (actor, start) = (id0.actor(), id0.counter());
        let end = start.saturating_add(count);
        id0.offset(count.saturating_sub(1)).map_err(|_| Fail::Invalid)?;
        let existing = self.runs_in(actor, start, end).iter().fold(0u64, |total, (first, loc)| {
            let (low, high) = overlap(*first, loc.len, start, end);
            total.saturating_add(high.saturating_sub(low))
        });
        if existing == count {
            return Ok(Outcome::NoOp);
        }
        if existing > 0 || self.taken(actor, start, end) || actor.is_derived() {
            return Err(Fail::Invalid);
        }
        let place = self.resolve(at)?;
        let node = self.fetch(place.container)?;
        let runs = inline(&node)?;
        let (runs, index) = self.cut(runs, place.container, place.run.as_ref())?;
        let before = index.checked_sub(1);
        let props = match props {
            TextProps::Set(props) => props.clone(),
            TextProps::Inherit => {
                let left = before
                    .and_then(|last| (0..=last).rev().filter_map(|i| runs.get(i)).find(|run| run.is_live()));
                let neighbour = left.or_else(|| runs.iter_from(index).find(|run| run.is_live()));
                neighbour.map(|run| run.props.inherited()).unwrap_or_default()
            }
        };
        if let Some(last) = before
            && let Some(run) = runs.get(last)
            && run.actor == actor
            && run.start.saturating_add(run.len()) == start
            && run.del.is_empty()
            && run.props == props
            && run.len().saturating_add(count) <= RUN_CAP
        {
            let grown = run.extended(text);
            self.index_run(place.container, &grown);
            let runs = runs.update(last, |_| grown).map_err(|_| Fail::Invalid)?;
            self.replace(place.container, with_runs(&node, runs))?;
            return Ok(Outcome::Applied);
        }
        let previous = before.and_then(|i| runs.get(i)).map(|run| &run.key);
        let key = OrderKey::between(previous, runs.get(index).map(|run| &run.key));
        let run = TextRun::new(key, actor, start, Arc::clone(text), DelSet::default(), props);
        self.index_run(place.container, &run);
        let runs = runs.insert(index, run).map_err(|_| Fail::Invalid)?;
        self.replace(place.container, with_runs(&node, runs))?;
        Ok(Outcome::Applied)
    }

    /// The parent a position names and the key of the sibling to insert after (`None` = first).
    fn node_pos(&self, pos: NodePos) -> Result<(NodeId, Option<OrderKey>), Fail> {
        match pos {
            NodePos::After(sibling) => {
                let loc = self.nodes.get(&sibling).ok_or(Fail::Dependency)?;
                Ok((loc.parent.ok_or(Fail::Invalid)?, Some(loc.key.clone())))
            }
            NodePos::FirstIn(parent) => {
                if !self.nodes.contains_key(&parent) {
                    return Err(Fail::Dependency);
                }
                Ok((parent, None))
            }
        }
    }

    fn insert_child<F>(&mut self, parent: NodeId, after: Option<&OrderKey>, make: F) -> Result<(), Fail>
    where
        F: FnOnce(OrderKey) -> Node,
    {
        let holder = self.fetch(parent)?;
        let children = blocks(&holder)?;
        let index = match after {
            None => 0,
            Some(key) => child_index(children, key).ok_or(Fail::Invalid)?.saturating_add(1),
        };
        let previous = index.checked_sub(1).and_then(|i| children.get(i)).map(|child| &child.0.key);
        let key = OrderKey::between(previous, children.get(index).map(|child| &child.0.key));
        let node = make(key.clone());
        self.nodes = self.nodes.insert(node.id, NodeLoc { parent: Some(parent), key, cell: None });
        let children = children.insert(index, Child(Arc::new(node))).map_err(|_| Fail::Invalid)?;
        self.replace(parent, Node { body: Body::Blocks(children), ..(*holder).clone() })
    }

    fn remove_child(&mut self, parent: NodeId, key: &OrderKey) -> Result<(), Fail> {
        let holder = self.fetch(parent)?;
        let children = blocks(&holder)?;
        let index = child_index(children, key).ok_or(Fail::Invalid)?;
        let children = children.remove(index).map_err(|_| Fail::Invalid)?;
        self.replace(parent, Node { body: Body::Blocks(children), ..(*holder).clone() })
    }

    fn insert_node(&mut self, id: NodeId, kind: KindId, shape: Shape, pos: NodePos) -> Result<Outcome, Fail> {
        if self.nodes.contains_key(&id) {
            return Ok(Outcome::NoOp);
        }
        if self.locate_char(id).is_some() || self.ranges.contains_key(&id) || self.is_line_or_region(id) {
            return Err(Fail::Invalid);
        }
        if id.actor().is_derived() {
            return Err(Fail::Invalid);
        }
        let (parent, after) = self.node_pos(pos)?;
        self.insert_child(parent, after.as_ref(), |key| Node {
            id,
            key,
            kind,
            kind_writer: None,
            attrs: Arc::new(BTreeMap::new()),
            del: DelSet::default(),
            merged: None,
            body: Body::empty(shape),
            hash: Cached::default(),
        })?;
        Ok(Outcome::Applied)
    }

    /// True if any id of `actor` in `[start, end)` is already a node or a range.
    fn taken(&self, actor: ed_base::ActorId, start: u64, end: u64) -> bool {
        let within = |id: &ElemId| id.actor() == actor && id.counter() < end;
        let Ok(from) = ElemId::new(actor, start) else {
            return false;
        };
        !self.nodes_in(actor, start, end).is_empty()
            || !self.ranges_in(actor, start, end).is_empty()
            || self.lines.iter_from(&from).next().is_some_and(|(id, _)| within(id))
            || self.regions.iter_from(&from).next().is_some_and(|(id, _)| within(id))
    }

    fn put_range(
        &mut self,
        id: RangeId,
        kind: RangeKind,
        start: Anchor,
        end: Anchor,
        data: Option<AttrValue>,
    ) -> Result<Outcome, Fail> {
        if self.ranges.contains_key(&id) {
            return Ok(Outcome::NoOp);
        }
        if self.nodes.contains_key(&id) || self.locate_char(id).is_some() || self.is_line_or_region(id) {
            return Err(Fail::Invalid);
        }
        if id.actor().is_derived() {
            return Err(Fail::Invalid);
        }
        for anchor in [start, end] {
            let Anchor::Elem(elem, _) = anchor else {
                return Err(Fail::Invalid);
            };
            self.locate_char(elem).ok_or(Fail::Dependency)?;
        }
        let range =
            Range { kind, start, end, data, data_writer: id, detached: false, del: DelSet::default() };
        self.ranges = self.ranges.insert(id, range);
        self.kinds = self.kinds.insert((kind, id), ());
        Ok(Outcome::Applied)
    }

    fn set_range_data(&mut self, op: OpId, id: RangeId, data: Option<AttrValue>) -> Result<Outcome, Fail> {
        let range = self.ranges.get(&id).ok_or(Fail::Dependency)?;
        let changed = Range { data, data_writer: op, ..range.clone() };
        self.ranges = self.ranges.insert(id, changed);
        Ok(Outcome::Applied)
    }

    pub(crate) fn set_deleted(
        &mut self,
        op: OpId,
        elems: &IdRangeSet,
        deleted: bool,
    ) -> Result<Outcome, Fail> {
        let mut nodes = Vec::new();
        let mut ranges = Vec::new();
        let mut lines = Vec::new();
        let mut regions = Vec::new();
        for range in elems.iter() {
            let found = self.nodes_in(range.actor, range.start, range.end);
            let found_ranges = self.ranges_in(range.actor, range.start, range.end);
            let within = |id: &ElemId| id.actor() == range.actor && id.counter() < range.end;
            let from = ElemId::new(range.actor, range.start).map_err(|_| Fail::Invalid)?;
            let found_lines: Vec<LineId> =
                self.lines.iter_from(&from).map(|(id, _)| *id).take_while(within).collect();
            let found_regions: Vec<RegionId> =
                self.regions.iter_from(&from).map(|(id, _)| *id).take_while(within).collect();
            let chars =
                self.runs_in(range.actor, range.start, range.end).iter().fold(0u64, |total, (first, loc)| {
                    let (low, high) = overlap(*first, loc.len, range.start, range.end);
                    total.saturating_add(high.saturating_sub(low))
                });
            let others = found
                .len()
                .saturating_add(found_ranges.len())
                .saturating_add(found_lines.len())
                .saturating_add(found_regions.len());
            let covered = chars.saturating_add(u64::try_from(others).map_err(|_| Fail::Invalid)?);
            if covered != range.len() {
                return Err(Fail::Dependency);
            }
            nodes.extend(found);
            ranges.extend(found_ranges);
            lines.extend(found_lines);
            regions.extend(found_regions);
        }
        let is_cell = |id: &NodeId| self.nodes.get(id).is_some_and(|loc| loc.cell.is_some());
        if nodes.contains(&self.root.id) || nodes.iter().any(is_cell) {
            return Err(Fail::Invalid);
        }
        let now = self.now;
        // Deleting what this operation already deleted, or restoring what it never deleted, changes nothing.
        let touched = core::cell::Cell::new(false);
        let change = |set: &DelSet| {
            let next = if deleted { set.with(op, now) } else { set.without(op) };
            touched.set(touched.get() || next != *set);
            next
        };
        let change_run = |run: &TextRun| run.with_del(change(&run.del));
        for range in elems.iter() {
            self.mark_chars(range, &mut |run| change_run(run))?;
        }
        for id in nodes {
            let node = self.fetch(id)?;
            self.replace(id, Node { del: change(&node.del), ..(*node).clone() })?;
        }
        for id in ranges {
            if let Some(range) = self.ranges.get(&id) {
                let changed = Range { del: change(&range.del), ..range.clone() };
                self.ranges = self.ranges.insert(id, changed);
            }
        }
        for id in lines {
            let loc = self.lines.get(&id).ok_or(Fail::Invalid)?.clone();
            let node = self.fetch(loc.grid)?;
            let grid = grid_of(&node)?;
            let index = grid.line_index(loc.axis, &loc.key).ok_or(Fail::Invalid)?;
            let changed = grid
                .lines(loc.axis)
                .update(index, |line| Line { del: change(&line.del), ..line.clone() })
                .map_err(|_| Fail::Invalid)?;
            self.replace(
                loc.grid,
                Node { body: Body::Grid(grid.with_lines(loc.axis, changed)), ..(*node).clone() },
            )?;
        }
        for id in regions {
            let holder = *self.regions.get(&id).ok_or(Fail::Invalid)?;
            let node = self.fetch(holder)?;
            let grid = grid_of(&node)?;
            let region = grid.regions.get(&id).ok_or(Fail::Invalid)?;
            let changed = Region { del: change(&region.del), ..region.clone() };
            let came_back = !region.is_live() && changed.is_live();
            if came_back && self.overlaps_live(grid, &changed, Some(id))? {
                return Err(Fail::Invalid);
            }
            let body = Body::Grid(grid.with_regions(grid.regions.insert(id, changed)));
            self.replace(holder, Node { body, ..(*node).clone() })?;
        }
        Ok(if touched.get() { Outcome::Applied } else { Outcome::NoOp })
    }

    fn is_line_or_region(&self, id: ElemId) -> bool {
        self.lines.contains_key(&id) || self.regions.contains_key(&id)
    }

    /// The location of `line` if it is a line of `grid` on `axis`.
    fn line_in(&self, line: LineId, grid: NodeId, axis: Axis) -> Result<LineLoc, Fail> {
        let loc = self.lines.get(&line).ok_or(Fail::Dependency)?;
        if loc.grid != grid || loc.axis != axis {
            return Err(Fail::Invalid);
        }
        Ok(loc.clone())
    }

    fn overlaps_live(
        &self,
        grid: &GridBody,
        region: &Region,
        except: Option<RegionId>,
    ) -> Result<bool, Fail> {
        let extent = self.region_extent(grid, region).ok_or(Fail::Invalid)?;
        for (id, other) in grid.regions() {
            if other.is_live() && Some(id) != except {
                let taken = self.region_extent(grid, other).ok_or(Fail::Invalid)?;
                if overlaps(&extent, &taken) {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    fn insert_line(
        &mut self,
        axis: Axis,
        id: LineId,
        grid_id: NodeId,
        after: Option<LineId>,
    ) -> Result<Outcome, Fail> {
        if id.actor().is_derived() {
            return Err(Fail::Invalid);
        }
        if self.lines.contains_key(&id) {
            return Ok(Outcome::NoOp);
        }
        let other =
            self.nodes.contains_key(&id) || self.locate_char(id).is_some() || self.ranges.contains_key(&id);
        if other || self.regions.contains_key(&id) {
            return Err(Fail::Invalid);
        }
        let node = self.fetch(grid_id)?;
        let grid = grid_of(&node)?;
        let lines = grid.lines(axis);
        let index = match after {
            None => 0,
            Some(line) => {
                let loc = self.line_in(line, grid_id, axis)?;
                grid.line_index(axis, &loc.key).ok_or(Fail::Invalid)?.saturating_add(1)
            }
        };
        let previous = index.checked_sub(1).and_then(|i| lines.get(i)).map(|line| &line.key);
        let key = OrderKey::between(previous, lines.get(index).map(|line| &line.key));
        let line = Line { id, key: key.clone(), del: DelSet::default() };
        let lines = lines.insert(index, line).map_err(|_| Fail::Invalid)?;
        self.lines = self.lines.insert(id, LineLoc { grid: grid_id, axis, key });
        self.replace(grid_id, Node { body: Body::Grid(grid.with_lines(axis, lines)), ..(*node).clone() })?;
        Ok(Outcome::Applied)
    }

    fn set_region(
        &mut self,
        id: RegionId,
        grid_id: NodeId,
        [r1, c1, r2, c2]: [LineId; 4],
    ) -> Result<Outcome, Fail> {
        if id.actor().is_derived() {
            return Err(Fail::Invalid);
        }
        if self.regions.contains_key(&id) {
            return Ok(Outcome::NoOp);
        }
        let other =
            self.nodes.contains_key(&id) || self.locate_char(id).is_some() || self.ranges.contains_key(&id);
        if other || self.lines.contains_key(&id) {
            return Err(Fail::Invalid);
        }
        let node = self.fetch(grid_id)?;
        let grid = grid_of(&node)?;
        for (line, axis) in [(r1, Axis::Row), (r2, Axis::Row), (c1, Axis::Col), (c2, Axis::Col)] {
            self.line_in(line, grid_id, axis)?;
        }
        let region = Region { r1, c1, r2, c2, del: DelSet::default() };
        if self.overlaps_live(grid, &region, None)? {
            return Err(Fail::Invalid);
        }
        self.regions = self.regions.insert(id, grid_id);
        let body = Body::Grid(grid.with_regions(grid.regions.insert(id, region)));
        self.replace(grid_id, Node { body, ..(*node).clone() })?;
        Ok(Outcome::Applied)
    }

    fn materialise(&mut self, grid_id: NodeId, row: LineId, col: LineId) -> Result<Outcome, Fail> {
        let node = self.fetch(grid_id)?;
        let grid = grid_of(&node)?;
        self.line_in(row, grid_id, Axis::Row)?;
        self.line_in(col, grid_id, Axis::Col)?;
        if grid.cell(row, col).is_some() {
            return Ok(Outcome::NoOp);
        }
        let (cell, child) = (cell_id(grid_id, row, col), cell_child_id(grid_id, row, col));
        let blank = |id, key: OrderKey, kind, body| Node {
            id,
            key,
            kind,
            kind_writer: None,
            attrs: Arc::new(BTreeMap::new()),
            del: DelSet::default(),
            merged: None,
            body,
            hash: Cached::default(),
        };
        let child_key = OrderKey::between(None, None);
        let text = blank(child, child_key.clone(), grid.child_kind, Body::Inline(Seq::new()));
        let holder = blank(
            cell,
            OrderKey::default(),
            grid.cell_kind,
            Body::Blocks(Seq::single(Child(Arc::new(text)))),
        );
        self.nodes = self
            .nodes
            .insert(cell, NodeLoc { parent: Some(grid_id), key: OrderKey::default(), cell: Some((row, col)) })
            .insert(child, NodeLoc { parent: Some(cell), key: child_key, cell: None });
        self.replace(
            grid_id,
            Node { body: Body::Grid(grid.with_cell(row, col, Arc::new(holder))), ..(*node).clone() },
        )?;
        Ok(Outcome::Applied)
    }

    fn mark_chars(
        &mut self,
        range: IdRange,
        change: &mut dyn FnMut(&TextRun) -> TextRun,
    ) -> Result<(), Fail> {
        for (first, loc) in self.runs_in(range.actor, range.start, range.end) {
            let (low, high) = overlap(first, loc.len, range.start, range.end);
            let node = self.fetch(loc.container)?;
            let (runs, _) = self.cut(inline(&node)?, loc.container, Some(&(loc.key.clone(), high)))?;
            let (runs, index) = self.cut(&runs, loc.container, Some(&(loc.key.clone(), low)))?;
            let runs = runs.update(index, |run| change(run)).map_err(|_| Fail::Invalid)?;
            self.replace(loc.container, with_runs(&node, runs))?;
        }
        Ok(())
    }

    fn set_props_on(
        &mut self,
        elems: &IdRangeSet,
        changes: &[PropChange],
        edits: &mut Vec<PropEdit>,
    ) -> Result<Outcome, Fail> {
        let before = edits.len();
        for range in elems.iter() {
            let chars =
                self.runs_in(range.actor, range.start, range.end).iter().fold(0u64, |total, (first, loc)| {
                    let (low, high) = overlap(*first, loc.len, range.start, range.end);
                    total.saturating_add(high.saturating_sub(low))
                });
            if chars != range.len() {
                return Err(Fail::Dependency);
            }
        }
        for range in elems.iter() {
            self.mark_chars(range, &mut |run: &TextRun| {
                note(run, changes, edits);
                run.with_props(changes)
            })?;
        }
        // Setting what is already set changes nothing.
        Ok(if edits.len() > before { Outcome::Applied } else { Outcome::NoOp })
    }

    /// The node after `id` in document order, deleted ones included.
    fn preorder_next(&self, id: NodeId) -> Result<Option<NodeId>, Fail> {
        let first = match &self.fetch(id)?.body {
            Body::Blocks(children) => children.first().map(|child| child.0.id),
            Body::Grid(grid) => grid.cells_in_order().first().map(|cell| cell.id),
            _ => None,
        };
        if first.is_some() {
            return Ok(first);
        }
        let mut current = id;
        for _ in 0..=self.nodes.len() {
            let loc = self.nodes.get(&current).ok_or(Fail::Dependency)?;
            let Some(parent) = loc.parent else {
                return Ok(None);
            };
            let holder = self.fetch(parent)?;
            let next = if let Body::Grid(grid) = &holder.body {
                let cells = grid.cells_in_order();
                let index = cells.iter().position(|cell| cell.id == current).ok_or(Fail::Invalid)?;
                cells.get(index.saturating_add(1)).map(|cell| cell.id)
            } else {
                let siblings = blocks(&holder)?;
                let index = child_index(siblings, &loc.key).ok_or(Fail::Invalid)?;
                siblings.get(index.saturating_add(1)).map(|child| child.0.id)
            };
            if next.is_some() {
                return Ok(next);
            }
            current = parent;
        }
        Err(Fail::Invalid)
    }

    /// Change the runs of `container` between two anchors; `None` is the container's start or end.
    fn mark_span(
        &mut self,
        container: NodeId,
        from: Option<&Anchor>,
        to: Option<&Anchor>,
        changes: &[PropChange],
        edits: &mut Vec<PropEdit>,
    ) -> Result<(), Fail> {
        let node = self.fetch(container)?;
        let mut runs = inline(&node)?.clone();
        let mut bounds = [0usize, 0usize];
        for _ in 0..2 {
            for (slot, anchor) in bounds.iter_mut().zip([from, to]) {
                let Some(anchor) = anchor else {
                    continue;
                };
                let place = self.resolve(anchor)?;
                let (cut, index) = self.cut(&runs, container, place.run.as_ref())?;
                runs = cut;
                *slot = index;
            }
        }
        let [low, high] = bounds;
        let high = if to.is_none() { runs.len() } else { high };
        for index in low.min(high)..low.max(high) {
            if let Some(run) = runs.get(index) {
                note(run, changes, edits);
            }
            runs = runs.update(index, |run| run.with_props(changes)).map_err(|_| Fail::Invalid)?;
        }
        self.replace(container, with_runs(&node, runs))
    }

    fn set_props(
        &mut self,
        spans: &[(Anchor, Anchor)],
        changes: &[PropChange],
        edits: &mut Vec<PropEdit>,
    ) -> Result<Outcome, Fail> {
        let before = edits.len();
        for (from, to) in spans {
            let (start, end) = (self.resolve(from)?.container, self.resolve(to)?.container);
            if start == end {
                self.mark_span(start, Some(from), Some(to), changes, edits)?;
                continue;
            }
            let mut between = Vec::new();
            let mut current = start;
            let mut reached = false;
            for _ in 0..=self.nodes.len() {
                match self.preorder_next(current)? {
                    Some(next) if next == end => {
                        reached = true;
                        break;
                    }
                    Some(next) => {
                        between.push(next);
                        current = next;
                    }
                    None => break,
                }
            }
            if !reached {
                continue;
            }
            self.mark_span(start, Some(from), None, changes, edits)?;
            for id in between {
                if matches!(self.fetch(id)?.body, Body::Inline(_)) {
                    self.mark_span(id, None, None, changes, edits)?;
                }
            }
            self.mark_span(end, None, Some(to), changes, edits)?;
        }
        // Setting what is already set changes nothing.
        Ok(if edits.len() > before { Outcome::Applied } else { Outcome::NoOp })
    }

    fn nothing_live_between(&self, parent: NodeId, low: &OrderKey, high: &OrderKey) -> Result<bool, Fail> {
        let holder = self.fetch(parent)?;
        let children = blocks(&holder)?;
        let from = child_index(children, low).ok_or(Fail::Invalid)?.saturating_add(1);
        let to = child_index(children, high).ok_or(Fail::Invalid)?;
        Ok(children.iter_from(from).take(to.saturating_sub(from)).all(|child| !child.0.is_live()))
    }

    fn split(&mut self, at: &Anchor, new_id: NodeId) -> Result<Outcome, Fail> {
        if self.locate_char(new_id).is_some()
            || self.ranges.contains_key(&new_id)
            || self.is_line_or_region(new_id)
        {
            return Err(Fail::Invalid);
        }
        let reused = if self.nodes.contains_key(&new_id) {
            let existing = self.fetch(new_id)?;
            if existing.merged.is_none() {
                return Ok(Outcome::NoOp);
            }
            Some(existing)
        } else if new_id.actor().is_derived() {
            return Err(Fail::Invalid);
        } else {
            None
        };
        let place = self.resolve(at)?;
        let container = place.container;
        let container_loc = self.nodes.get(&container).ok_or(Fail::Dependency)?.clone();
        let parent = container_loc.parent.ok_or(Fail::Invalid)?;
        let node = self.fetch(container)?;
        let (runs, index) = self.cut(inline(&node)?, container, place.run.as_ref())?;
        let (head, tail) = runs.split_at(index).map_err(|_| Fail::Invalid)?;
        for run in &tail {
            self.index_run(new_id, run);
        }
        self.replace(container, with_runs(&node, head))?;
        let Some(existing) = reused else {
            self.insert_child(parent, Some(&container_loc.key), |key| Node {
                id: new_id,
                key,
                kind: node.kind,
                kind_writer: None,
                attrs: Arc::clone(&node.attrs),
                del: DelSet::default(),
                merged: None,
                body: Body::Inline(tail),
                hash: Cached::default(),
            })?;
            return Ok(Outcome::Applied);
        };
        let existing_loc = self.nodes.get(&new_id).ok_or(Fail::Dependency)?.clone();
        let in_place = existing_loc.parent == Some(parent)
            && existing_loc.key > container_loc.key
            && self.nothing_live_between(parent, &container_loc.key, &existing_loc.key)?;
        if in_place {
            self.replace(new_id, Node { merged: None, body: Body::Inline(tail), ..(*existing).clone() })?;
        } else {
            self.remove_child(existing_loc.parent.ok_or(Fail::Invalid)?, &existing_loc.key)?;
            self.insert_child(parent, Some(&container_loc.key), |key| Node {
                key,
                merged: None,
                body: Body::Inline(tail),
                ..(*existing).clone()
            })?;
        }
        Ok(Outcome::Applied)
    }

    pub(crate) fn merge(&mut self, op: OpId, right: NodeId) -> Result<Outcome, Fail> {
        let right_loc = self.nodes.get(&right).ok_or(Fail::Dependency)?.clone();
        let right_node = self.fetch(right)?;
        let (Body::Inline(right_runs), true, Some(parent)) =
            (&right_node.body, right_node.is_live(), right_loc.parent)
        else {
            return Ok(Outcome::NoOp);
        };
        let holder = self.fetch(parent)?;
        let siblings = blocks(&holder)?;
        let position = child_index(siblings, &right_loc.key).ok_or(Fail::Invalid)?;
        let Some(left) = (0..position).rev().filter_map(|i| siblings.get(i)).find(|child| child.0.is_live())
        else {
            return Ok(Outcome::NoOp);
        };
        let left = Arc::clone(&left.0);
        let Body::Inline(left_runs) = &left.body else {
            return Ok(Outcome::NoOp);
        };
        let boundary = if let Some(id) = right_runs.first().and_then(|run| run.id_at(0)) {
            Anchor::Elem(id, Side::Before)
        } else if let Some(id) = left_runs.last().and_then(TextRun::last_id) {
            Anchor::Elem(id, Side::After)
        } else {
            Anchor::Start(left.id)
        };
        let mut last_key = left_runs.last().map(|run| run.key.clone());
        let mut moved = Vec::with_capacity(right_runs.len());
        for run in right_runs {
            let key = OrderKey::between(last_key.as_ref(), None);
            let run = run.with_key(key.clone());
            self.index_run(left.id, &run);
            moved.push(run);
            last_key = Some(key);
        }
        let joined = left_runs.concat(&moved.into_iter().collect());
        self.replace(left.id, with_runs(&left, joined))?;
        let record = MergeRecord { op, into: left.id, boundary, seq: self.now };
        self.replace(
            right,
            Node { merged: Some(record), body: Body::Inline(Seq::new()), ..(*right_node).clone() },
        )?;
        Ok(Outcome::Applied)
    }

    fn move_node(&mut self, id: NodeId, pos: NodePos) -> Result<Outcome, Fail> {
        let loc = self.nodes.get(&id).ok_or(Fail::Dependency)?.clone();
        let old_parent = loc.parent.ok_or(Fail::Invalid)?;
        if loc.cell.is_some() {
            return Err(Fail::Invalid);
        }
        let (target, after) = self.node_pos(pos)?;
        // Whether the place can hold a node is asked first: it never changes, so a move that is
        // refused here is refused everywhere, whatever others did meanwhile.
        blocks(&*self.fetch(target)?)?;
        if pos == NodePos::After(id) {
            return Ok(Outcome::NoOp);
        }
        let mut ancestor = Some(target);
        for _ in 0..=self.nodes.len() {
            let Some(current) = ancestor else {
                break;
            };
            if current == id {
                return Ok(Outcome::NoOp);
            }
            ancestor = self.nodes.get(&current).and_then(|found| found.parent);
        }
        let node = self.fetch(id)?;
        self.remove_child(old_parent, &loc.key)?;
        self.insert_child(target, after.as_ref(), |key| Node { key, ..(*node).clone() })?;
        Ok(Outcome::Applied)
    }

    fn set_kind(&mut self, op: OpId, id: NodeId, kind: KindId) -> Result<Outcome, Fail> {
        let node = self.fetch(id)?;
        self.replace(id, Node { kind, kind_writer: Some(op), ..(*node).clone() })?;
        Ok(Outcome::Applied)
    }

    fn set_attr(
        &mut self,
        op: OpId,
        id: NodeId,
        key: AttrKey,
        value: Option<AttrValue>,
    ) -> Result<Outcome, Fail> {
        let node = self.fetch(id)?;
        let mut attrs = (*node.attrs).clone();
        attrs.insert(key, (value, op));
        self.replace(id, Node { attrs: Arc::new(attrs), ..(*node).clone() })?;
        Ok(Outcome::Applied)
    }
}
