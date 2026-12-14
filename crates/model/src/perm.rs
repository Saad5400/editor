//! Document order, what an operation touches, and the rules built on them: roles and locks.

use std::collections::BTreeMap;

use ed_base::{ActorId, ElemId, IdRange, IdRangeSet, OrderKey};

use crate::doc::Document;
use crate::grid::{GridBody, Region};
use crate::node::{Body, child_index, run_index};
use crate::op::{Op, overlap};
use crate::suggest::Status;
use crate::txn::Policy;
use crate::types::{Anchor, Axis, Fail, LineId, NodeId, NodePos, RangeId, RangeKind, Side};

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Step {
    Key(OrderKey),
    /// Row index, then column index: cells read row by row.
    Cell(usize, usize),
    /// After everything inside the node the path leads to.
    End,
}

/// A place in document order. Deleted content has places too. Within a node, offset 0 is before its opening
/// and offset `n + 1` is after its `n`th character.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct DocPos {
    path: Vec<Step>,
    offset: u64,
}

impl DocPos {
    /// Just past the node's opening.
    fn inside(mut self) -> Self {
        self.offset = 1;
        self
    }

    fn after_all(&self) -> Self {
        let mut path = self.path.clone();
        path.push(Step::End);
        Self { path, offset: 0 }
    }

    fn cell(&self, row: usize, col: usize) -> Self {
        let mut path = self.path.clone();
        path.push(Step::Cell(row, col));
        Self { path, offset: 0 }
    }
}

/// What an operation would change, as stretches of the document and as ranges.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Touch {
    /// Each pair is a stretch from its first place to its second. An insertion point is an empty stretch.
    pub spans: Vec<(DocPos, DocPos)>,
    /// Existing ranges it deletes, restores or rewrites.
    pub ranges: Vec<RangeId>,
    /// The kind of the range it creates.
    pub new_range: Option<RangeKind>,
}

impl Document {
    /// The start of node `id` in document order.
    fn start_of(&self, id: NodeId) -> Result<DocPos, Fail> {
        let mut path = Vec::new();
        let mut current = id;
        for _ in 0..=self.nodes.len() {
            let loc = self.nodes.get(&current).ok_or(Fail::Dependency)?;
            let Some(parent) = loc.parent else {
                path.reverse();
                return Ok(DocPos { path, offset: 0 });
            };
            path.push(match loc.cell {
                None => Step::Key(loc.key.clone()),
                Some((row, col)) => {
                    let holder = self.fetch(parent)?;
                    let Body::Grid(grid) = &holder.body else {
                        return Err(Fail::Invalid);
                    };
                    let row = self.line_at(grid, row, Axis::Row).ok_or(Fail::Invalid)?;
                    let col = self.line_at(grid, col, Axis::Col).ok_or(Fail::Invalid)?;
                    Step::Cell(row, col)
                }
            });
            current = parent;
        }
        Err(Fail::Invalid)
    }

    fn line_at(&self, grid: &GridBody, line: LineId, axis: Axis) -> Option<usize> {
        let loc = self.lines.get(&line).filter(|loc| loc.axis == axis)?;
        grid.line_index(axis, &loc.key)
    }

    /// Where an anchor is in document order. Two anchors compare as their places do.
    pub fn position(&self, anchor: &Anchor) -> Option<DocPos> {
        let place = self.resolve(anchor).ok()?;
        let mut pos = self.start_of(place.container).ok()?.inside();
        if let Some((key, inside)) = place.run {
            let node = self.fetch(place.container).ok()?;
            let Body::Inline(runs) = &node.body else {
                return None;
            };
            let index = run_index(runs, &key)?;
            pos.offset = runs.summary_before(index).total_chars.saturating_add(inside).saturating_add(1);
        }
        Some(pos)
    }

    fn whole(&self, node: NodeId) -> Result<(DocPos, DocPos), Fail> {
        let start = self.start_of(node)?;
        let end = start.after_all();
        Ok((start, end))
    }

    /// The gap a node inserted at `pos` goes into.
    fn gap(&self, pos: NodePos) -> Result<(DocPos, DocPos), Fail> {
        let at = match pos {
            NodePos::After(sibling) => self.start_of(sibling)?.after_all(),
            NodePos::FirstIn(parent) => self.start_of(parent)?.inside(),
        };
        Ok((at.clone(), at))
    }

    fn chars(&self, range: IdRange, spans: &mut Vec<(DocPos, DocPos)>) -> Result<(), Fail> {
        for (first, loc) in self.runs_in(range.actor, range.start, range.end) {
            let (low, high) = overlap(first, loc.len, range.start, range.end);
            let node = self.fetch(loc.container)?;
            let Body::Inline(runs) = &node.body else {
                return Err(Fail::Invalid);
            };
            let before = runs.summary_before(run_index(runs, &loc.key).ok_or(Fail::Invalid)?).total_chars;
            let start = self.start_of(loc.container)?;
            let at = |inside: u64| DocPos {
                path: start.path.clone(),
                offset: before.saturating_add(inside).saturating_add(1),
            };
            spans.push((at(low), at(high)));
        }
        Ok(())
    }

    /// The cells of one line, as stretches, whether or not anything was written into them.
    fn line(&self, id: LineId, spans: &mut Vec<(DocPos, DocPos)>) -> Result<(), Fail> {
        let loc = self.lines.get(&id).ok_or(Fail::Dependency)?;
        let holder = self.fetch(loc.grid)?;
        let Body::Grid(grid) = &holder.body else {
            return Err(Fail::Invalid);
        };
        let index = grid.line_index(loc.axis, &loc.key).ok_or(Fail::Invalid)?;
        let base = self.start_of(loc.grid)?;
        spans.push((base.clone(), base.clone().inside()));
        match loc.axis {
            Axis::Row => spans.push((base.cell(index, 0), base.cell(index, usize::MAX).after_all())),
            Axis::Col => {
                for row in 0..grid.rows.len() {
                    spans.push((base.cell(row, index), base.cell(row, index).after_all()));
                }
            }
        }
        Ok(())
    }

    fn region(
        &self,
        grid_id: NodeId,
        region: &Region,
        spans: &mut Vec<(DocPos, DocPos)>,
    ) -> Result<(), Fail> {
        let holder = self.fetch(grid_id)?;
        let Body::Grid(grid) = &holder.body else {
            return Err(Fail::Invalid);
        };
        let extent = self.region_extent(grid, region).ok_or(Fail::Dependency)?;
        let base = self.start_of(grid_id)?;
        spans.push((base.clone(), base.clone().inside()));
        for row in extent.rows.0..=extent.rows.1 {
            spans.push((base.cell(row, extent.cols.0), base.cell(row, extent.cols.1).after_all()));
        }
        Ok(())
    }

    fn new_line(
        &self,
        grid_id: NodeId,
        axis: Axis,
        after: Option<LineId>,
        spans: &mut Vec<(DocPos, DocPos)>,
    ) -> Result<(), Fail> {
        let holder = self.fetch(grid_id)?;
        let Body::Grid(grid) = &holder.body else {
            return Err(Fail::Invalid);
        };
        let previous = match after {
            None => None,
            Some(line) => Some(self.line_at(grid, line, axis).ok_or(Fail::Dependency)?),
        };
        let base = self.start_of(grid_id)?;
        spans.push((base.clone(), base.clone().inside()));
        let mut point = |at: DocPos| spans.push((at.clone(), at));
        match (axis, previous) {
            (Axis::Row, None) => point(base.cell(0, 0)),
            (Axis::Row, Some(row)) => point(base.cell(row, usize::MAX).after_all()),
            (Axis::Col, None) => (0..grid.rows.len()).for_each(|row| point(base.cell(row, 0))),
            (Axis::Col, Some(col)) => {
                (0..grid.rows.len()).for_each(|row| point(base.cell(row, col).after_all()));
            }
        }
        Ok(())
    }

    fn elems(&self, elems: &IdRangeSet, touch: &mut Touch) -> Result<(), Fail> {
        for range in elems.iter() {
            self.chars(range, &mut touch.spans)?;
            for node in self.nodes_in(range.actor, range.start, range.end) {
                touch.spans.push(self.whole(node)?);
            }
            touch.ranges.extend(self.ranges_in(range.actor, range.start, range.end));
            let within = |id: &LineId| id.actor() == range.actor && id.counter() < range.end;
            let Ok(from) = ElemId::new(range.actor, range.start) else {
                continue;
            };
            let lines: Vec<LineId> =
                self.lines.iter_from(&from).map(|(id, _)| *id).take_while(within).collect();
            for line in lines {
                self.line(line, &mut touch.spans)?;
            }
            let regions: Vec<(RangeId, NodeId)> = self
                .regions
                .iter_from(&from)
                .map(|(id, grid)| (*id, *grid))
                .take_while(|(id, _)| within(id))
                .collect();
            for (id, grid_id) in regions {
                let holder = self.fetch(grid_id)?;
                if let Body::Grid(grid) = &holder.body
                    && let Some(region) = grid.regions.get(&id)
                {
                    self.region(grid_id, region, &mut touch.spans)?;
                }
            }
        }
        Ok(())
    }

    /// The two sides of the join a merge of `right` would remove, if it would merge at all.
    fn join(&self, right: NodeId) -> Result<Option<(DocPos, DocPos)>, Fail> {
        let loc = self.nodes.get(&right).ok_or(Fail::Dependency)?;
        let node = self.fetch(right)?;
        let (Body::Inline(_), true, Some(parent)) = (&node.body, node.is_live(), loc.parent) else {
            return Ok(None);
        };
        let holder = self.fetch(parent)?;
        let Body::Blocks(siblings) = &holder.body else {
            return Ok(None);
        };
        let index = child_index(siblings, &loc.key).ok_or(Fail::Invalid)?;
        let Some(left) = (0..index).rev().filter_map(|i| siblings.get(i)).find(|child| child.0.is_live())
        else {
            return Ok(None);
        };
        let Body::Inline(runs) = &left.0.body else {
            return Ok(None);
        };
        let mut end = self.start_of(left.0.id)?;
        end.offset = runs.summary().total_chars.saturating_add(1);
        Ok(Some((end, self.start_of(right)?.inside())))
    }

    /// What `op` would change. An operation that names something missing touches nothing; it fails when
    /// applied.
    pub fn touch(&self, op: &Op) -> Touch {
        let mut touch = Touch::default();
        let _ = self.touch_into(op, &mut touch);
        touch
    }

    fn touch_into(&self, op: &Op, touch: &mut Touch) -> Result<(), Fail> {
        let point = |anchor: &Anchor| {
            let at = self.position(anchor).ok_or(Fail::Dependency)?;
            Ok::<_, Fail>((at.clone(), at))
        };
        match op {
            Op::InsertText { at, .. } => touch.spans.push(point(at)?),
            Op::Split { at, new_id } => {
                let (from, mut to) = point(at)?;
                // What follows the point changes visibility when it leaves a deleted block for a live one,
                // and changes place when the split brings back a merged block, which may sit further on.
                let container = self.fetch(self.resolve(at)?.container)?;
                let moves = !container.is_live() || self.nodes.contains_key(new_id);
                if moves {
                    to = self.start_of(container.id)?.after_all();
                }
                touch.spans.push((from.clone(), from.clone()));
                if from != to {
                    touch.spans.push((from, to));
                }
                if self.nodes.contains_key(new_id) {
                    touch.spans.push(self.whole(*new_id)?);
                    let after = self.start_of(container.id)?.after_all();
                    touch.spans.push((after.clone(), after));
                }
            }
            Op::InsertNode { pos, .. } => touch.spans.push(self.gap(*pos)?),
            Op::Delete { elems, .. } | Op::Restore { elems, .. } => self.elems(elems, touch)?,
            Op::Merge { right, .. } => touch.spans.extend(self.join(*right)?),
            Op::Move { node, pos } => {
                touch.spans.push(self.whole(*node)?);
                touch.spans.push(self.gap(*pos)?);
            }
            Op::SetProps { spans, .. } => {
                for (from, to) in spans {
                    let (from, to) = (point(from)?.0, point(to)?.0);
                    touch.spans.push(if from <= to { (from, to) } else { (to, from) });
                }
            }
            Op::SetPropsOn { elems, .. } => {
                for range in elems.iter() {
                    self.chars(range, &mut touch.spans)?;
                }
            }
            Op::SetAttr { node, .. } | Op::SetKind { node, .. } => touch.spans.push(self.whole(*node)?),
            Op::PutRange { kind, .. } => touch.new_range = Some(*kind),
            Op::SetRangeData { id, .. } => touch.ranges.push(*id),
            Op::InsertLine { axis, grid, after, .. } => {
                self.new_line(*grid, *axis, *after, &mut touch.spans)?;
            }
            Op::SetRegion { grid, r1, c1, r2, c2, .. } => {
                let region =
                    Region { r1: *r1, c1: *c1, r2: *r2, c2: *c2, del: crate::text::DelSet::default() };
                self.region(*grid, &region, &mut touch.spans)?;
            }
            Op::Materialise { grid, row, col } => {
                let holder = self.fetch(*grid)?;
                let Body::Grid(body) = &holder.body else {
                    return Err(Fail::Invalid);
                };
                let row = self.line_at(body, *row, Axis::Row).ok_or(Fail::Dependency)?;
                let col = self.line_at(body, *col, Axis::Col).ok_or(Fail::Dependency)?;
                let at = self.start_of(*grid)?.cell(row, col);
                touch.spans.push((at.clone(), at));
            }
            Op::OpenSuggestion { .. } | Op::Retract { .. } => {}
            // A suggestion inside a suggestion is refused when applied; do not follow it down.
            Op::Suggest { op, .. } if matches!(**op, Op::Suggest { .. }) => {}
            Op::Suggest { op, .. } => self.touch_into(op, touch)?,
            Op::Resolve { id, .. } | Op::Reopen { id, .. } => {
                let (elems, nodes) = self.suggestion_reach(*id);
                self.elems(&elems, touch)?;
                for node in nodes {
                    touch.spans.push(self.whole(node)?);
                }
            }
        }
        Ok(())
    }

    /// The first live range of `kind` that `touch` reaches into. Changing what is next to a range is not
    /// reaching into it; inserting at its edge is, when that edge is anchored to the character outside.
    pub fn blocked_by(&self, touch: &Touch, kind: RangeKind) -> Option<RangeId> {
        if touch.spans.is_empty() {
            return None;
        }
        for (id, range) in self.ranges_of(kind).filter(|(_, range)| range.is_live()) {
            let (Some(a), Some(b)) = (self.position(&range.start), self.position(&range.end)) else {
                continue;
            };
            // An end anchored to the character outside it takes in whatever is inserted at that edge. With
            // both ends at one place, that is so when they are anchored to the characters on either side.
            let before = |anchor: &Anchor| matches!(anchor, Anchor::Elem(_, Side::Before));
            let (start, end, grows_low, grows_high) = match a.cmp(&b) {
                core::cmp::Ordering::Less => (a, b, !before(&range.start), before(&range.end)),
                core::cmp::Ordering::Greater => (b, a, !before(&range.end), before(&range.start)),
                core::cmp::Ordering::Equal => {
                    let apart = before(&range.start) != before(&range.end);
                    (a, b, apart, apart)
                }
            };
            let reaches = |(from, to): &(DocPos, DocPos)| {
                if from == to {
                    (*from < end || (grows_high && *from == end))
                        && (start < *from || (grows_low && start == *from))
                } else {
                    *from < end && start < *to
                }
            };
            if touch.spans.iter().any(reaches) {
                return Some(id);
            }
        }
        None
    }
}

/// What an actor may do.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Role {
    /// Everything, locked content and the locks themselves included.
    Owner,
    /// Everything outside locked content; may not create, change or remove a lock.
    Editor,
    /// May change the text only through their own open suggestions, and withdraw those; may annotate, but
    /// change only their own annotations. Locks apply as they do to an editor.
    Suggester,
    /// Nothing.
    Reader,
}

/// Roles per actor, and the kind of range that locks what it covers.
#[derive(Clone, Debug)]
pub struct Rules {
    roles: BTreeMap<ActorId, Role>,
    fallback: Role,
    lock: Option<RangeKind>,
}

impl Rules {
    /// Every actor not given a role has `fallback`.
    pub fn new(fallback: Role, lock: Option<RangeKind>) -> Self {
        Self { roles: BTreeMap::new(), fallback, lock }
    }

    #[must_use]
    pub fn with(mut self, actor: ActorId, role: Role) -> Self {
        self.roles.insert(actor, role);
        self
    }

    pub fn role(&self, actor: ActorId) -> Role {
        self.roles.get(&actor).copied().unwrap_or(self.fallback)
    }
}

/// Whether `actor`, who may only suggest, may apply `op`.
fn may_suggest(actor: ActorId, op: &Op, state: &Document) -> bool {
    let open = |id: &ElemId| {
        id.actor() == actor && state.suggestion(*id).is_some_and(|found| found.status == Status::Open)
    };
    match op {
        Op::OpenSuggestion { id, .. } | Op::PutRange { id, .. } | Op::SetRangeData { id, .. } => {
            id.actor() == actor
        }
        Op::Suggest { id, .. } | Op::Retract { id, .. } | Op::Resolve { id, accept: false, .. } => open(id),
        Op::Materialise { .. } => true,
        _ => false,
    }
}

impl Policy for Rules {
    fn allows(&self, actor: ActorId, op: &Op, state: &Document) -> bool {
        let role = self.role(actor);
        match role {
            Role::Reader => return false,
            Role::Owner => return true,
            Role::Suggester if !may_suggest(actor, op, state) => return false,
            Role::Suggester | Role::Editor => {}
        }
        let Some(lock) = self.lock else {
            return true;
        };
        if state.ranges_of(lock).next().is_none() {
            return !matches!(op, Op::PutRange { kind, .. } if *kind == lock);
        }
        let touch = state.touch(op);
        let is_lock = |id: &RangeId| state.range(*id).is_some_and(|range| range.kind == lock);
        touch.new_range != Some(lock)
            && !touch.ranges.iter().any(is_lock)
            && state.blocked_by(&touch, lock).is_none()
    }
}
