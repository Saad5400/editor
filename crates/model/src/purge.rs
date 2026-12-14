//! Dropping deleted content for good, once nobody can bring it back by id.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use ed_base::{ActorId, ElemId};

use crate::doc::{Document, Range};
use crate::grid::{GridBody, Line};
use crate::node::{Body, MergeRecord, Node, child_index};
use crate::seq::Seq;
use crate::suggest::Status;
use crate::text::{DelSet, TextRun};
use crate::types::{Anchor, Axis, Fail, LineId, NodeId, Side};

/// What to anchor to instead of a purged character: the survivor on its left and the one on its right.
#[derive(Clone, Copy, Default)]
struct Neighbours {
    left: Option<Anchor>,
    right: Option<Anchor>,
}

/// What purging does to one anchor.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Moved {
    Stays,
    To(Anchor),
    /// Its character is gone and no text is left in this container, which stays.
    Emptied(NodeId),
    /// Its container is gone too.
    Gone,
}

impl Moved {
    fn or(self, original: Anchor) -> Anchor {
        match self {
            Self::To(anchor) => anchor,
            Self::Stays | Self::Emptied(_) | Self::Gone => original,
        }
    }
}

struct Plan {
    /// Text containers that lose runs.
    prune: Vec<NodeId>,
    /// Nodes that go with everything inside them.
    drop: Vec<Arc<Node>>,
    /// Grids that lose lines or regions.
    grids: Vec<NodeId>,
    /// Merged-away nodes that stay.
    merged: Vec<Arc<Node>>,
    /// Every node that goes, at any depth.
    vanished: BTreeSet<NodeId>,
    /// Purged runs by first id: length, replacement anchors, and the container if it stays.
    lost: BTreeMap<(ActorId, u64), (u64, Neighbours, Option<NodeId>)>,
}

fn dead(del: &DelSet, gone: &dyn Fn(u64) -> bool) -> bool {
    !del.is_empty() && del.stamps().all(|(_, seq)| gone(seq))
}

impl Plan {
    fn lose(&mut self, run: &TextRun, neighbours: Neighbours, home: Option<NodeId>) {
        self.lost.insert((run.actor, run.start), (run.len(), neighbours, home));
    }

    /// Every run inside `node`, to any depth, becomes lost with no replacement.
    fn lose_subtree(&mut self, node: &Arc<Node>) {
        let mut stack = vec![Arc::clone(node)];
        while let Some(current) = stack.pop() {
            self.vanished.insert(current.id);
            match &current.body {
                Body::Leaf => {}
                Body::Blocks(children) => stack.extend(children.iter().map(|child| Arc::clone(&child.0))),
                Body::Grid(grid) => stack.extend(grid.cells.iter().map(|(_, child)| Arc::clone(&child.0))),
                Body::Inline(runs) => runs.iter().for_each(|run| self.lose(run, Neighbours::default(), None)),
            }
        }
    }

    /// Plan the removal of dead runs from one text container.
    fn text(&mut self, container: NodeId, runs: &Seq<TextRun>, gone: &dyn Fn(u64) -> bool) {
        let list: Vec<&TextRun> = runs.iter().collect();
        if !list.iter().any(|run| dead(&run.del, gone)) {
            return;
        }
        self.prune.push(container);
        let mut left: Option<Anchor> = None;
        let mut waiting: Vec<&TextRun> = Vec::new();
        for run in list {
            if dead(&run.del, gone) {
                waiting.push(run);
                continue;
            }
            let right = run.id_at(0).map(|id| Anchor::Elem(id, Side::Before));
            for lost in waiting.drain(..) {
                self.lose(lost, Neighbours { left, right }, Some(container));
            }
            left = run.last_id().map(|id| Anchor::Elem(id, Side::After));
        }
        for lost in waiting {
            self.lose(lost, Neighbours { left, right: None }, Some(container));
        }
    }

    fn replacement(&self, anchor: Anchor) -> Moved {
        let Anchor::Elem(id, side) = anchor else {
            return Moved::Stays;
        };
        let found = self.lost.range(..=(id.actor(), id.counter())).next_back();
        let Some((&(actor, first), (len, near, home))) = found else {
            return Moved::Stays;
        };
        if actor != id.actor() || id.counter() >= first.saturating_add(*len) {
            return Moved::Stays;
        }
        let to = match side {
            Side::Before => near.right.or(near.left),
            Side::After => near.left.or(near.right),
        };
        to.map_or(home.map_or(Moved::Gone, Moved::Emptied), Moved::To)
    }
}

fn lines_to_purge(grid: &GridBody, axis: Axis, gone: &dyn Fn(u64) -> bool) -> BTreeSet<LineId> {
    let corners: BTreeSet<LineId> = grid
        .regions()
        .filter(|(_, region)| !dead(&region.del, gone))
        .flat_map(|(_, region)| [region.r1, region.r2, region.c1, region.c2])
        .collect();
    let purgeable = |line: &&Line| dead(&line.del, gone) && !corners.contains(&line.id);
    grid.lines(axis).iter().filter(purgeable).map(|line| line.id).collect()
}

impl Document {
    /// A copy without the deleted content whose every deletion was committed before `horizon`. Visible
    /// content and the resolved place of every surviving anchor are unchanged. Operations that name a purged
    /// id fail afterwards, so every replica must purge at the same point of the log.
    pub fn purge_before(&self, horizon: u64) -> Result<Self, Fail> {
        self.purge_where(&|seq| seq < horizon)
    }

    fn purge_where(&self, gone: &dyn Fn(u64) -> bool) -> Result<Self, Fail> {
        let plan = self.plan(gone);
        let mut next = self.clone();
        for container in &plan.prune {
            let node = next.fetch(*container)?;
            let Body::Inline(runs) = &node.body else {
                return Err(Fail::Invalid);
            };
            let kept: Seq<TextRun> = runs.iter().filter(|run| !dead(&run.del, gone)).cloned().collect();
            next.replace(*container, Node { body: Body::Inline(kept), ..(*node).clone() })?;
        }
        for key in plan.lost.keys() {
            next.runs = next.runs.remove(key);
        }
        for node in &plan.drop {
            let loc = next.nodes.get(&node.id).ok_or(Fail::Invalid)?.clone();
            let parent = loc.parent.ok_or(Fail::Invalid)?;
            let holder = next.fetch(parent)?;
            let Body::Blocks(children) = &holder.body else {
                return Err(Fail::Invalid);
            };
            let index = child_index(children, &loc.key).ok_or(Fail::Invalid)?;
            let children = children.remove(index).map_err(|_| Fail::Invalid)?;
            next.replace(parent, Node { body: Body::Blocks(children), ..(*holder).clone() })?;
            next.forget(node);
        }
        for grid in &plan.grids {
            next.purge_grid(*grid, gone)?;
        }
        for kept in &plan.merged {
            let id = &kept.id;
            let node = next.fetch(*id)?;
            if let Some(merge) = node.merged {
                let moved = plan.replacement(merge.boundary);
                if moved != Moved::Stays {
                    let merged = Some(MergeRecord { boundary: moved.or(Anchor::Start(merge.into)), ..merge });
                    next.replace(*id, Node { merged, ..(*node).clone() })?;
                }
            }
        }
        let ranges: Vec<(ElemId, Range)> =
            next.ranges.iter().map(|(id, range)| (*id, range.clone())).collect();
        for (id, range) in ranges {
            let (start, end) = (self.resettle(&plan, range.start), self.resettle(&plan, range.end));
            // An end whose block is gone joins the other end; a range with both ends gone goes.
            let ends = match (start.or(end), end.or(start)) {
                (Some(start), Some(end)) if !dead(&range.del, gone) => Some((start, end)),
                _ => None,
            };
            match ends {
                None => {
                    next.ranges = next.ranges.remove(&id);
                    next.kinds = next.kinds.remove(&(range.kind, id));
                }
                Some((start, end)) if (start, end) != (range.start, range.end) => {
                    next.ranges = next.ranges.insert(id, Range { start, end, detached: true, ..range });
                }
                Some(_) => {}
            }
        }
        let closed: Vec<ElemId> = next
            .suggestions
            .iter()
            .filter(|(_, found)| match found.status {
                Status::Open => false,
                Status::Accepted { seq, .. } | Status::Rejected { seq, .. } => gone(seq),
            })
            .map(|(id, _)| *id)
            .collect();
        for id in closed {
            next.suggestions = next.suggestions.remove(&id);
        }
        Ok(next)
    }

    /// Where a range end points after the purge; `None` when its block is gone.
    fn resettle(&self, plan: &Plan, anchor: Anchor) -> Option<Anchor> {
        let mut anchor = anchor;
        for _ in 0..=self.nodes.len() {
            match (anchor, plan.replacement(anchor)) {
                (_, Moved::To(to)) => return Some(to),
                (_, Moved::Emptied(container)) => return Some(Anchor::Start(container)),
                (_, Moved::Gone) => return None,
                (Anchor::Start(node), Moved::Stays) if plan.vanished.contains(&node) => {
                    anchor = self.fetch(node).ok()?.merged?.boundary;
                }
                (_, Moved::Stays) => return Some(anchor),
            }
        }
        None
    }

    fn plan(&self, gone: &dyn Fn(u64) -> bool) -> Plan {
        let mut plan = Plan {
            prune: vec![],
            drop: vec![],
            grids: vec![],
            merged: vec![],
            vanished: BTreeSet::new(),
            lost: BTreeMap::new(),
        };
        let mut stack = vec![Arc::clone(&self.root)];
        while let Some(node) = stack.pop() {
            let is_cell = self.nodes.get(&node.id).is_some_and(|loc| loc.cell.is_some());
            let merged_away = node.merged.is_some_and(|merge| gone(merge.seq));
            if node.id != self.root.id && !is_cell && (dead(&node.del, gone) || merged_away) {
                plan.lose_subtree(&node);
                plan.drop.push(node);
                continue;
            }
            if node.merged.is_some() {
                plan.merged.push(Arc::clone(&node));
            }
            match &node.body {
                Body::Leaf => {}
                Body::Blocks(children) => {
                    let mut children: Vec<Arc<Node>> =
                        children.iter().map(|child| Arc::clone(&child.0)).collect();
                    children.reverse();
                    stack.extend(children);
                }
                Body::Grid(grid) => {
                    let rows = lines_to_purge(grid, Axis::Row, gone);
                    let cols = lines_to_purge(grid, Axis::Col, gone);
                    let regions = grid.regions().any(|(_, region)| dead(&region.del, gone));
                    if regions || !rows.is_empty() || !cols.is_empty() {
                        plan.grids.push(node.id);
                    }
                    for ((row, col), cell) in grid.cells.iter() {
                        if rows.contains(row) || cols.contains(col) {
                            plan.lose_subtree(&cell.0);
                        } else {
                            stack.push(Arc::clone(&cell.0));
                        }
                    }
                }
                Body::Inline(runs) => plan.text(node.id, runs, gone),
            }
        }
        // A block merged into one that goes has nothing left to forward to, so it goes too.
        loop {
            let orphan =
                |node: &Arc<Node>| node.merged.is_some_and(|merge| plan.vanished.contains(&merge.into));
            let Some(index) = plan.merged.iter().position(orphan) else {
                break;
            };
            let node = plan.merged.swap_remove(index);
            plan.lose_subtree(&node);
            plan.drop.push(node);
        }
        plan
    }

    /// Remove every index entry for `node` and what is inside it.
    fn forget(&mut self, node: &Arc<Node>) {
        let mut stack = vec![Arc::clone(node)];
        while let Some(current) = stack.pop() {
            self.nodes = self.nodes.remove(&current.id);
            match &current.body {
                Body::Leaf => {}
                Body::Blocks(children) => stack.extend(children.iter().map(|child| Arc::clone(&child.0))),
                Body::Inline(runs) => {
                    for run in runs {
                        self.runs = self.runs.remove(&(run.actor, run.start));
                    }
                }
                Body::Grid(grid) => {
                    for line in grid.rows().chain(grid.cols()) {
                        self.lines = self.lines.remove(&line.id);
                    }
                    for (id, _) in grid.regions() {
                        self.regions = self.regions.remove(&id);
                    }
                    stack.extend(grid.cells.iter().map(|(_, child)| Arc::clone(&child.0)));
                }
            }
        }
    }

    fn purge_grid(&mut self, id: NodeId, gone: &dyn Fn(u64) -> bool) -> Result<(), Fail> {
        let node = self.fetch(id)?;
        let Body::Grid(grid) = &node.body else {
            return Err(Fail::Invalid);
        };
        let mut next = grid.clone();
        for (region, _) in grid.regions().filter(|(_, region)| dead(&region.del, gone)) {
            next.regions = next.regions.remove(&region);
            self.regions = self.regions.remove(&region);
        }
        let rows = lines_to_purge(&next, Axis::Row, gone);
        let cols = lines_to_purge(&next, Axis::Col, gone);
        for ((row, col), cell) in grid.cells.iter() {
            if rows.contains(row) || cols.contains(col) {
                next.cells = next.cells.remove(&(*row, *col));
                self.forget(&cell.0);
            }
        }
        for line in rows.iter().chain(&cols) {
            self.lines = self.lines.remove(line);
        }
        let keep = |lines: &Seq<Line>, purged: &BTreeSet<LineId>| -> Seq<Line> {
            lines.iter().filter(|line| !purged.contains(&line.id)).cloned().collect()
        };
        next.rows = keep(&grid.rows, &rows);
        next.cols = keep(&grid.cols, &cols);
        self.replace(id, Node { body: Body::Grid(next.sealed()), ..(*node).clone() })
    }
}
