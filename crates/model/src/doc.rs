use std::collections::BTreeMap;
use std::sync::Arc;

use ed_base::{ActorId, ElemId, OrderKey};

use crate::grid::{Extent, GridBody, Region};
use crate::hash::Cached;
use crate::node::{Body, Child, Node, child_index};
use crate::pmap::PMap;
use crate::seq::Seq;
use crate::suggest::Status;
use crate::text::{DelSet, UNSEQUENCED};
use crate::types::{
    Anchor, AttrValue, Axis, Fail, KindId, LineId, NodeId, OpId, RangeId, RangeKind, RegionId,
};

#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct NodeLoc {
    pub(crate) parent: Option<NodeId>,
    pub(crate) key: OrderKey,
    /// Set for a cell node: its row and column in the parent grid.
    pub(crate) cell: Option<(LineId, LineId)>,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct LineLoc {
    pub(crate) grid: NodeId,
    pub(crate) axis: Axis,
    pub(crate) key: OrderKey,
}

/// A node to check, with the parent and cell position its index entry must name.
type Visit = (Arc<Node>, Option<NodeId>, Option<(LineId, LineId)>);

/// One step down the tree: a child by order key, or a cell by its lines.
enum Step {
    Key(OrderKey),
    Cell(LineId, LineId),
}

fn step_into(node: &Node, step: &Step) -> Result<(Arc<Node>, usize), Fail> {
    match (&node.body, step) {
        (Body::Blocks(children), Step::Key(key)) => {
            let index = child_index(children, key).ok_or(Fail::Invalid)?;
            Ok((Arc::clone(&children.get(index).ok_or(Fail::Invalid)?.0), index))
        }
        (Body::Grid(grid), Step::Cell(row, col)) => {
            Ok((Arc::clone(grid.cell(*row, *col).ok_or(Fail::Invalid)?), 0))
        }
        _ => Err(Fail::Invalid),
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct RunLoc {
    pub(crate) container: NodeId,
    pub(crate) key: OrderKey,
    pub(crate) len: u64,
}

/// Where one character lives.
#[derive(Clone, Debug)]
pub(crate) struct CharLoc {
    pub(crate) container: NodeId,
    pub(crate) key: OrderKey,
    pub(crate) first: u64,
}

/// A stretch of text between two character anchors, with data. It follows its characters wherever they go.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Range {
    pub kind: RangeKind,
    pub start: Anchor,
    pub end: Anchor,
    pub data: Option<AttrValue>,
    /// The operation that last wrote `data`.
    pub data_writer: OpId,
    /// True once an end was moved off purged text onto its nearest survivor.
    pub detached: bool,
    pub(crate) del: DelSet,
}

impl Range {
    pub fn deleted_by(&self) -> &DelSet {
        &self.del
    }

    pub fn is_live(&self) -> bool {
        self.del.is_empty()
    }
}

/// A node's place among its siblings.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Slot {
    pub parent: NodeId,
    /// The sibling right before it, deleted or not.
    pub prev: Option<NodeId>,
    /// The nearest sibling before it that is neither deleted nor merged away.
    pub prev_live: Option<NodeId>,
}

/// One immutable version of a document. Cloning is a pointer copy.
#[derive(Clone, Debug)]
pub struct Document {
    pub(crate) root: Arc<Node>,
    /// Every node: its parent and its order key among siblings.
    pub(crate) nodes: PMap<NodeId, NodeLoc>,
    /// Every text run by its first character id: its container, order key and length.
    pub(crate) runs: PMap<(ActorId, u64), RunLoc>,
    /// Anchored ranges: comments, locks, bookmarks and the like.
    pub(crate) ranges: PMap<RangeId, Range>,
    /// The ranges again, by kind.
    pub(crate) kinds: PMap<(RangeKind, RangeId), ()>,
    /// Every grid line: its grid, axis and order key.
    pub(crate) lines: PMap<LineId, LineLoc>,
    /// Every grid region and the grid that holds it.
    pub(crate) regions: PMap<RegionId, NodeId>,
    /// Suggestions, open and closed.
    pub(crate) suggestions: PMap<crate::suggest::SuggestionId, crate::suggest::Suggestion>,
    /// The commit number being applied; stamps deletions and merges. Not part of the state.
    pub(crate) now: u64,
}

impl Document {
    /// A document holding only a root that contains blocks.
    pub fn new(root: NodeId, kind: KindId) -> Self {
        let key = OrderKey::between(None, None);
        let node = Node {
            id: root,
            key: key.clone(),
            kind,
            kind_writer: None,
            attrs: Arc::new(BTreeMap::new()),
            del: DelSet::default(),
            merged: None,
            body: Body::Blocks(Seq::new()),
            hash: Cached::default(),
        };
        Self {
            root: Arc::new(node),
            nodes: PMap::new().insert(root, NodeLoc { parent: None, key, cell: None }),
            runs: PMap::new(),
            ranges: PMap::new(),
            kinds: PMap::new(),
            lines: PMap::new(),
            regions: PMap::new(),
            suggestions: PMap::new(),
            now: UNSEQUENCED,
        }
    }

    pub fn root(&self) -> &Arc<Node> {
        &self.root
    }

    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    pub fn contains_node(&self, id: NodeId) -> bool {
        self.nodes.contains_key(&id)
    }

    pub fn node(&self, id: NodeId) -> Option<Arc<Node>> {
        self.fetch(id).ok()
    }

    pub fn range(&self, id: RangeId) -> Option<&Range> {
        self.ranges.get(&id)
    }

    /// Every range, deleted ones included, in id order.
    pub fn ranges(&self) -> impl Iterator<Item = (RangeId, &Range)> {
        self.ranges.iter().map(|(id, range)| (*id, range))
    }

    /// Ranges of one kind, deleted ones included, in id order.
    pub fn ranges_of(&self, kind: RangeKind) -> impl Iterator<Item = (RangeId, &Range)> {
        let first = ElemId::new(ActorId::new(0), 0).ok();
        let found = first.map(|first| self.kinds.iter_from(&(kind, first)));
        found
            .into_iter()
            .flatten()
            .take_while(move |((found, _), ())| *found == kind)
            .filter_map(|((_, id), ())| Some((*id, self.ranges.get(id)?)))
    }

    /// Ranges whose ids are `actor`'s counters in `[start, end)`.
    pub(crate) fn ranges_in(&self, actor: ActorId, start: u64, end: u64) -> Vec<RangeId> {
        let Ok(from) = ElemId::new(actor, start) else {
            return Vec::new();
        };
        self.ranges
            .iter_from(&from)
            .map(|(id, _)| *id)
            .take_while(|id| id.actor() == actor && id.counter() < end)
            .collect()
    }

    /// The index ranges (rows, columns) a region covers now, each inclusive.
    pub(crate) fn region_extent(&self, grid: &GridBody, region: &Region) -> Option<Extent> {
        let at = |line: LineId, axis: Axis| {
            let loc = self.lines.get(&line).filter(|loc| loc.axis == axis)?;
            grid.line_index(axis, &loc.key)
        };
        let (r1, r2) = (at(region.r1, Axis::Row)?, at(region.r2, Axis::Row)?);
        let (c1, c2) = (at(region.c1, Axis::Col)?, at(region.c2, Axis::Col)?);
        Some(Extent { rows: (r1.min(r2), r1.max(r2)), cols: (c1.min(c2), c1.max(c2)) })
    }

    pub fn parent_of(&self, id: NodeId) -> Option<NodeId> {
        self.nodes.get(&id)?.parent
    }

    /// The node holding the character `id`, deleted or not.
    pub fn container_of(&self, id: ElemId) -> Option<NodeId> {
        self.locate_char(id).map(|loc| loc.container)
    }

    /// Where a node sits among its siblings. `None` for the root or an unknown id.
    pub fn slot_of(&self, id: NodeId) -> Option<Slot> {
        let loc = self.nodes.get(&id)?;
        let parent = loc.parent?;
        let holder = self.fetch(parent).ok()?;
        let Body::Blocks(children) = &holder.body else {
            return None;
        };
        let index = child_index(children, &loc.key)?;
        let before = |i: usize| children.get(i).map(|child| &child.0);
        let prev = index.checked_sub(1).and_then(before).map(|node| node.id);
        let prev_live = (0..index).rev().filter_map(before).find(|node| node.is_live()).map(|node| node.id);
        Some(Slot { parent, prev, prev_live })
    }

    /// Steps from the root down to `id`; empty for the root.
    fn chain(&self, id: NodeId) -> Result<Vec<Step>, Fail> {
        let limit = self.nodes.len();
        let mut steps = Vec::new();
        let mut current = id;
        loop {
            let loc = self.nodes.get(&current).ok_or(Fail::Dependency)?;
            let Some(parent) = loc.parent else {
                break;
            };
            if steps.len() > limit {
                return Err(Fail::Invalid);
            }
            steps.push(match loc.cell {
                Some((row, col)) => Step::Cell(row, col),
                None => Step::Key(loc.key.clone()),
            });
            current = parent;
        }
        steps.reverse();
        Ok(steps)
    }

    pub(crate) fn fetch(&self, id: NodeId) -> Result<Arc<Node>, Fail> {
        let mut node = Arc::clone(&self.root);
        for step in self.chain(id)? {
            node = step_into(&node, &step)?.0;
        }
        Ok(node)
    }

    /// Put `replacement` where node `id` is, copying only the path from the root.
    pub(crate) fn replace(&mut self, id: NodeId, replacement: Node) -> Result<(), Fail> {
        let mut path: Vec<(Arc<Node>, Step, usize)> = Vec::new();
        let mut node = Arc::clone(&self.root);
        for step in self.chain(id)? {
            let (child, index) = step_into(&node, &step)?;
            path.push((node, step, index));
            node = child;
        }
        let mut rebuilt = Arc::new(replacement);
        while let Some((parent, step, index)) = path.pop() {
            let body = match (&parent.body, step) {
                (Body::Blocks(children), Step::Key(_)) => {
                    Body::Blocks(children.update(index, |_| Child(rebuilt)).map_err(|_| Fail::Invalid)?)
                }
                (Body::Grid(grid), Step::Cell(row, col)) => Body::Grid(grid.with_cell(row, col, rebuilt)),
                _ => return Err(Fail::Invalid),
            };
            rebuilt = Arc::new(Node { body, ..(*parent).clone() });
        }
        self.root = rebuilt;
        Ok(())
    }

    pub(crate) fn locate_char(&self, id: ElemId) -> Option<CharLoc> {
        let (&(actor, first), loc) = self.runs.floor(&(id.actor(), id.counter()))?;
        let inside = actor == id.actor() && id.counter() < first.saturating_add(loc.len);
        inside.then(|| CharLoc { container: loc.container, key: loc.key.clone(), first })
    }

    /// Runs of `actor` overlapping `[start, end)`, ascending.
    pub(crate) fn runs_in(&self, actor: ActorId, start: u64, end: u64) -> Vec<(u64, RunLoc)> {
        let mut found = Vec::new();
        if let Some((&(owner, first), loc)) = self.runs.floor(&(actor, start))
            && owner == actor
            && first < start
            && first.saturating_add(loc.len) > start
        {
            found.push((first, loc.clone()));
        }
        for (&(owner, first), loc) in self.runs.iter_from(&(actor, start)) {
            if owner != actor || first >= end {
                break;
            }
            found.push((first, loc.clone()));
        }
        found
    }

    /// Nodes whose ids are `actor`'s counters in `[start, end)`.
    pub(crate) fn nodes_in(&self, actor: ActorId, start: u64, end: u64) -> Vec<NodeId> {
        let Ok(from) = ElemId::new(actor, start) else {
            return Vec::new();
        };
        self.nodes
            .iter_from(&from)
            .map(|(id, _)| *id)
            .take_while(|id| id.actor() == actor && id.counter() < end)
            .collect()
    }

    /// Canonical text of everything `apply` can change. Equal states give equal text, however their runs are
    /// fragmented.
    #[doc(hidden)]
    pub fn dump(&self) -> String {
        use core::fmt::Write as _;
        let mut out = String::new();
        let mut stack: Vec<(Arc<Node>, usize)> = vec![(Arc::clone(&self.root), 0)];
        while let Some((node, depth)) = stack.pop() {
            let _ = write!(out, "{:depth$}{} kind={}", "", node.id, node.kind.0);
            if let Some(writer) = node.kind_writer {
                let _ = write!(out, "@{writer}");
            }
            for op in node.del.iter() {
                let _ = write!(out, " del={op}");
            }
            if let Some(merge) = &node.merged {
                let _ = write!(out, " merged={}>{}@{:?}", merge.op, merge.into, merge.boundary);
            }
            for (key, (value, writer)) in node.attrs.iter() {
                let _ = write!(out, " {}={value:?}@{writer}", key.0);
            }
            out.push('\n');
            match &node.body {
                Body::Leaf => {}
                Body::Blocks(children) => {
                    let below = depth.saturating_add(1);
                    let mut children: Vec<(Arc<Node>, usize)> =
                        children.iter().map(|child| (Arc::clone(&child.0), below)).collect();
                    children.reverse();
                    stack.extend(children);
                }
                Body::Grid(grid) => {
                    for (axis, lines) in [("row", &grid.rows), ("col", &grid.cols)] {
                        for line in lines {
                            let _ = write!(out, "{:depth$} {axis} {}", "", line.id);
                            for op in line.del.iter() {
                                let _ = write!(out, " del={op}");
                            }
                            out.push('\n');
                        }
                    }
                    for (id, region) in grid.regions() {
                        let _ = write!(
                            out,
                            "{:depth$} region {id} {} {} {} {}",
                            "", region.r1, region.c1, region.r2, region.c2
                        );
                        for op in region.del.iter() {
                            let _ = write!(out, " del={op}");
                        }
                        out.push('\n');
                    }
                    let below = depth.saturating_add(1);
                    let mut cells: Vec<(Arc<Node>, usize)> =
                        grid.cells_in_order().into_iter().map(|cell| (cell, below)).collect();
                    cells.reverse();
                    stack.extend(cells);
                }
                Body::Inline(runs) => {
                    for run in runs {
                        for (offset, c) in run.text.chars().enumerate() {
                            let counter = run.start.saturating_add(u64::try_from(offset).unwrap_or(u64::MAX));
                            let _ = write!(out, "{:depth$} {}:{counter} {c:?}", "", run.actor.get());
                            for op in run.del.iter() {
                                let _ = write!(out, " del={op}");
                            }
                            for (key, value) in run.props.iter() {
                                let _ = write!(out, " p{}={value:?}", key.raw());
                            }
                            out.push('\n');
                        }
                    }
                }
            }
        }
        for (id, range) in self.ranges.iter() {
            let _ = write!(out, "range {id} kind={} {:?}..{:?}", range.kind.0, range.start, range.end);
            let _ = write!(out, " data={:?}@{} detached={}", range.data, range.data_writer, range.detached);
            for op in range.del.iter() {
                let _ = write!(out, " del={op}");
            }
            out.push('\n');
        }
        for (id, suggestion) in self.suggestions.iter() {
            // Like deletions, without the commit number: a view predicts everything but that.
            let status = match suggestion.status {
                Status::Open => "open".to_owned(),
                Status::Accepted { op, .. } => format!("accepted by {op}"),
                Status::Rejected { op, .. } => format!("rejected by {op}"),
            };
            let _ = write!(out, "suggestion {id} {status} data={:?}", suggestion.data);
            let _ = write!(out, " done={:?} proposed={:?}", suggestion.done, suggestion.proposed);
            let _ = writeln!(out, " resolved={:?}", suggestion.resolved);
        }
        out
    }

    /// Grid part of [`Document::check`]: counts lines and regions into `seen` and queues the cells.
    fn check_grid(
        &self,
        node: &Node,
        grid: &GridBody,
        seen: &mut (usize, usize),
        stack: &mut Vec<Visit>,
    ) -> Result<(), String> {
        for (axis, lines) in [(Axis::Row, &grid.rows), (Axis::Col, &grid.cols)] {
            lines.check().map_err(|e| format!("lines of {}: {e}", node.id))?;
            let mut previous: Option<&OrderKey> = None;
            for line in lines {
                seen.0 = seen.0.saturating_add(1);
                let expected = LineLoc { grid: node.id, axis, key: line.key.clone() };
                if previous.is_some_and(|key| *key >= line.key) || self.lines.get(&line.id) != Some(&expected)
                {
                    return Err(format!("line {} of {} is out of order or not indexed", line.id, node.id));
                }
                previous = Some(&line.key);
            }
        }
        let mut live = Vec::new();
        for (id, region) in grid.regions() {
            seen.1 = seen.1.saturating_add(1);
            if self.regions.get(&id) != Some(&node.id) {
                return Err(format!("region {id} is not indexed"));
            }
            let extent = self
                .region_extent(grid, region)
                .ok_or_else(|| format!("region {id} names a missing line"))?;
            if region.is_live() {
                if live.iter().any(|other| crate::grid::overlaps(other, &extent)) {
                    return Err(format!("region {id} overlaps another live region"));
                }
                live.push(extent);
            }
        }
        for ((row, col), child) in grid.cells.iter() {
            if child.0.id != crate::grid::cell_id(node.id, *row, *col) {
                return Err(format!("cell {} has the wrong id", child.0.id));
            }
            stack.push((Arc::clone(&child.0), Some(node.id), Some((*row, *col))));
        }
        Ok(())
    }

    /// Structural invariants; `Err` names the first violation.
    #[doc(hidden)]
    pub fn check(&self) -> Result<(), String> {
        let mut seen_nodes = 0usize;
        let mut seen_runs = 0usize;
        let mut seen_lines = 0usize;
        let mut seen_regions = 0usize;
        let mut stack: Vec<Visit> = vec![(Arc::clone(&self.root), None, None)];
        while let Some((node, parent, cell)) = stack.pop() {
            seen_nodes = seen_nodes.saturating_add(1);
            let loc = self.nodes.get(&node.id).ok_or_else(|| format!("node {} is not indexed", node.id))?;
            if loc.parent != parent || loc.key != node.key || loc.cell != cell {
                return Err(format!("node {} is indexed under the wrong parent or key", node.id));
            }
            if self.locate_char(node.id).is_some() {
                return Err(format!("node id {} is also a character id", node.id));
            }
            if let Some(merge) = &node.merged {
                if !matches!(&node.body, Body::Inline(runs) if runs.is_empty()) {
                    return Err(format!("merged node {} still has content", node.id));
                }
                if !self.nodes.contains_key(&merge.into) {
                    return Err(format!("merged node {} points at a missing node", node.id));
                }
            }
            match &node.body {
                Body::Leaf => {}
                Body::Blocks(children) => {
                    children.check().map_err(|e| format!("children of {}: {e}", node.id))?;
                    let mut previous: Option<&OrderKey> = None;
                    for child in children {
                        if previous.is_some_and(|key| *key >= child.0.key) {
                            return Err(format!("children of {} are out of key order", node.id));
                        }
                        previous = Some(&child.0.key);
                        stack.push((Arc::clone(&child.0), Some(node.id), None));
                    }
                }
                Body::Grid(grid) => {
                    let mut seen = (seen_lines, seen_regions);
                    self.check_grid(&node, grid, &mut seen, &mut stack)?;
                    (seen_lines, seen_regions) = seen;
                }
                Body::Inline(runs) => {
                    runs.check().map_err(|e| format!("runs of {}: {e}", node.id))?;
                    let mut previous: Option<&OrderKey> = None;
                    for run in runs {
                        seen_runs = seen_runs.saturating_add(1);
                        if previous.is_some_and(|key| *key >= run.key) {
                            return Err(format!("runs of {} are out of key order", node.id));
                        }
                        previous = Some(&run.key);
                        let expected = RunLoc { container: node.id, key: run.key.clone(), len: run.len() };
                        if run.is_empty() || self.runs.get(&(run.actor, run.start)) != Some(&expected) {
                            return Err(format!(
                                "run {}:{} of {} is not indexed",
                                run.actor.get(),
                                run.start,
                                node.id
                            ));
                        }
                    }
                }
            }
        }
        if seen_lines != self.lines.len() || seen_regions != self.regions.len() {
            return Err("line or region index does not match the tree".to_owned());
        }
        if seen_nodes != self.nodes.len() || seen_runs != self.runs.len() {
            return Err(format!(
                "index holds {} nodes and {} runs, tree holds {seen_nodes} and {seen_runs}",
                self.nodes.len(),
                self.runs.len()
            ));
        }
        if self.kinds.len() != self.ranges.len() {
            return Err("the index of ranges by kind does not match the ranges".to_owned());
        }
        for (id, range) in self.ranges.iter() {
            if !self.kinds.contains_key(&(range.kind, *id)) {
                return Err(format!("range {id} is not indexed by kind"));
            }
            if self.nodes.contains_key(id) || self.locate_char(*id).is_some() {
                return Err(format!("range id {id} is also a node or character id"));
            }
            for anchor in [range.start, range.end] {
                let known = match anchor {
                    Anchor::Elem(elem, _) => self.locate_char(elem).is_some(),
                    Anchor::Start(node) => self.nodes.contains_key(&node),
                };
                if !known {
                    return Err(format!("range {id} is anchored to something that does not exist"));
                }
            }
        }
        let mut previous: Option<(ActorId, u64)> = None;
        for (&(actor, first), loc) in self.runs.iter() {
            if previous.is_some_and(|(owner, end)| owner == actor && end > first) {
                return Err(format!("runs of actor {} overlap at {first}", actor.get()));
            }
            previous = Some((actor, first.saturating_add(loc.len)));
        }
        Ok(())
    }
}
