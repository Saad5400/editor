//! Going back to an earlier version: the operations that make a document read as an older one did.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use ed_base::{ActorId, ElemId, IdRange, IdRangeSet};

use crate::doc::Document;
use crate::grid::cell_id;
use crate::node::{Body, Node};
use crate::op::Op;
use crate::text::DelSet;
use crate::types::{
    Anchor, AttrKey, AttrValue, Axis, LineId, NodeId, NodePos, Outcome, PropChange, Props, Shape, Side,
    TextProps,
};

/// Builds the restoring transaction against a working copy, so each step sees what the earlier ones did.
struct Work<'a> {
    doc: Document,
    ops: Vec<Op>,
    fresh: &'a mut dyn FnMut(u64) -> Option<ElemId>,
    /// Old text that had to be typed again: first old id of a piece, its length, first new id.
    copies: BTreeMap<(ActorId, u64), (u64, ElemId)>,
    /// Old node to the node that now stands for it.
    nodes: BTreeMap<NodeId, NodeId>,
}

fn shape_of(body: &Body) -> Shape {
    match body {
        Body::Leaf => Shape::Leaf,
        Body::Blocks(_) => Shape::Blocks,
        Body::Inline(_) => Shape::Inline,
        Body::Grid(grid) => Shape::Grid { cell: grid.cell_kind(), child: grid.child_kind() },
    }
}

fn one(id: ElemId) -> IdRangeSet {
    let mut set = IdRangeSet::new();
    set.insert_id(id);
    set
}

fn prop_changes(now: &Props, then: &Props) -> Vec<PropChange> {
    let mut changes: Vec<PropChange> = Vec::new();
    for (key, value) in then.iter() {
        if now.get(key) != Some(value) {
            changes.push((key, Some(value.clone())));
        }
    }
    changes.extend(now.iter().filter(|(key, _)| then.get(*key).is_none()).map(|(key, _)| (key, None)));
    changes
}

/// Every node and character inside `node` that is not deleted, the node itself included when `whole`.
fn live_inside(node: &Arc<Node>, whole: bool, into: &mut IdRangeSet) {
    let mut stack: Vec<(Arc<Node>, bool)> = vec![(Arc::clone(node), whole)];
    while let Some((node, deletable)) = stack.pop() {
        if !node.is_live() {
            continue;
        }
        if deletable {
            into.insert_id(node.id());
        }
        match node.body() {
            Body::Leaf => {}
            Body::Blocks(children) => {
                stack.extend(children.iter().map(|child| (Arc::clone(child.node()), true)));
            }
            Body::Inline(runs) => {
                for run in runs.iter().filter(|run| run.is_live()) {
                    let end = run.start().saturating_add(run.len());
                    into.insert(IdRange { actor: run.actor(), start: run.start(), end });
                }
            }
            Body::Grid(grid) => {
                for row in grid.rows() {
                    for col in grid.cols() {
                        stack.extend(grid.cell(row.id(), col.id()).map(|cell| (Arc::clone(cell), false)));
                    }
                }
            }
        }
    }
}

impl Work<'_> {
    fn push(&mut self, op: Op) -> Option<()> {
        let (next, outcome) = self.doc.apply(&op).ok()?;
        if outcome == Outcome::Applied {
            self.doc = next;
            self.ops.push(op);
        }
        Some(())
    }

    fn id(&mut self) -> Option<ElemId> {
        (self.fresh)(1)
    }

    fn delete(&mut self, elems: IdRangeSet) -> Option<()> {
        if elems.is_empty() {
            return Some(());
        }
        let op = self.id()?;
        self.push(Op::Delete { op, elems })
    }

    /// Take back every deletion of one element. A deletion is taken back by naming the operation that made
    /// it, so an element deleted twice needs two.
    fn revive(&mut self, id: ElemId, deleters: &DelSet) -> Option<()> {
        for op in deleters.iter() {
            self.push(Op::Restore { op, elems: one(id) })?;
        }
        Some(())
    }

    /// True if `id` is `of` or holds it, so that moving `id` under `of` would make a loop.
    fn holds(&self, id: NodeId, of: NodeId) -> bool {
        let mut current = Some(of);
        for _ in 0..=self.doc.node_count() {
            match current {
                Some(found) if found == id => return true,
                Some(found) => current = self.doc.parent_of(found),
                None => return false,
            }
        }
        true
    }

    /// Make the node `old` exist under `parent`, right after `prev`, with its old kind, attributes and
    /// content. The old node itself is used where it still can be; otherwise a new one is made.
    fn node(&mut self, old: &Node, parent: NodeId, prev: Option<NodeId>, then: &Document) -> Option<NodeId> {
        let pos = prev.map_or(NodePos::FirstIn(parent), NodePos::After);
        let usable =
            |found: &Arc<Node>| found.merged().is_none() && shape_of(found.body()) == shape_of(old.body());
        let found = self.doc.node(old.id()).filter(usable).filter(|_| !self.holds(old.id(), parent));
        let id = if let Some(found) = found {
            self.revive(old.id(), found.deleted_by())?;
            let placed = self
                .doc
                .slot_of(old.id())
                .is_some_and(|slot| slot.parent == parent && slot.prev_live == prev);
            if !placed {
                self.push(Op::Move { node: old.id(), pos })?;
            }
            old.id()
        } else {
            let id = self.id()?;
            self.push(Op::InsertNode { id, kind: old.kind(), shape: shape_of(old.body()), pos })?;
            id
        };
        self.nodes.insert(old.id(), id);
        self.dress(old, id)?;
        match old.body() {
            Body::Leaf => {}
            Body::Inline(_) => self.text(old, id, then)?,
            Body::Blocks(_) => self.children(old, id, then)?,
            Body::Grid(_) => self.grid(old, id, then)?,
        }
        Some(id)
    }

    /// Give node `id` this kind and no attributes.
    fn plain(&mut self, id: NodeId, kind: crate::types::KindId) -> Option<()> {
        let now = self.doc.node(id)?;
        if now.kind() != kind {
            let op = self.id()?;
            self.push(Op::SetKind { op, node: id, kind })?;
        }
        let set: Vec<AttrKey> =
            now.attrs().filter(|(_, value, _)| value.is_some()).map(|(key, _, _)| key).collect();
        for key in set {
            let op = self.id()?;
            self.push(Op::SetAttr { op, node: id, key, value: None })?;
        }
        Some(())
    }

    /// Give node `id` the kind and attributes of `old`.
    fn dress(&mut self, old: &Node, id: NodeId) -> Option<()> {
        let now = self.doc.node(id)?;
        if now.kind() != old.kind() {
            let op = self.id()?;
            self.push(Op::SetKind { op, node: id, kind: old.kind() })?;
        }
        let keys: BTreeSet<AttrKey> = old.attrs().chain(now.attrs()).map(|(key, _, _)| key).collect();
        for key in keys {
            let value: Option<AttrValue> = old.attr(key).cloned();
            if now.attr(key) != value.as_ref() {
                let op = self.id()?;
                self.push(Op::SetAttr { op, node: id, key, value })?;
            }
        }
        Some(())
    }

    /// Make the children of `id` the children `old` had, in order, and delete any others.
    fn children(&mut self, old: &Node, id: NodeId, then: &Document) -> Option<()> {
        let Body::Blocks(children) = old.body() else {
            return Some(());
        };
        let mut prev = None;
        let mut kept = BTreeSet::new();
        for child in children.iter().map(crate::node::Child::node).filter(|child| child.is_live()) {
            let made = self.node(child, id, prev, then)?;
            kept.insert(made);
            prev = Some(made);
        }
        let now = self.doc.node(id)?;
        let mut extra = IdRangeSet::new();
        if let Body::Blocks(children) = now.body() {
            for child in
                children.iter().map(crate::node::Child::node).filter(|child| !kept.contains(&child.id()))
            {
                live_inside(child, true, &mut extra);
            }
        }
        self.delete(extra)
    }

    /// Type `text` again at `at` with new ids; returns the id of its last character.
    fn retype(&mut self, old: IdRange, text: &str, props: &Props, at: Anchor) -> Option<ElemId> {
        let id0 = (self.fresh)(old.len())?;
        self.push(Op::InsertText { id0, at, text: Arc::from(text), props: TextProps::Set(props.clone()) })?;
        self.copies.insert((old.actor, old.start), (old.len(), id0));
        id0.offset(old.len().checked_sub(1)?).ok()
    }

    /// The live text node right after `id` among its siblings.
    fn next_text(&self, id: NodeId) -> Option<Arc<Node>> {
        let parent = self.doc.node(self.doc.parent_of(id)?)?;
        let Body::Blocks(children) = parent.body() else {
            return None;
        };
        let mut after = children.iter().map(crate::node::Child::node).skip_while(|child| child.id() != id);
        after.next()?;
        let next = after.find(|child| child.is_live())?;
        matches!(next.body(), Body::Inline(_)).then(|| Arc::clone(next))
    }

    /// Text of `old` that a later split carried into a following paragraph is joined back, so that it
    /// returns under its own ids. Only a paragraph the old version did not have is joined.
    fn rejoin(&mut self, old: &Node, id: NodeId, then: &Document) -> Option<()> {
        let Body::Inline(runs) = old.body() else {
            return Some(());
        };
        for _ in 0..=self.doc.node_count() {
            let Some(next) = self.next_text(id) else {
                break;
            };
            // Joining puts the next paragraph's text after this one's, so it only helps if that is also
            // the order the old text had.
            let (mut carried, mut in_order) = (false, true);
            for run in runs.iter().filter(|run| run.is_live()) {
                let end = run.start().saturating_add(run.len());
                let whole = IdRange { actor: run.actor(), start: run.start(), end };
                for (piece, _) in self.doc.char_props(whole) {
                    let home = ElemId::new(piece.actor, piece.start)
                        .ok()
                        .and_then(|first| self.doc.container_of(first));
                    carried |= home == Some(next.id());
                    in_order &= !(carried && home == Some(id));
                }
            }
            let carried = carried && in_order;
            let was_there = then.node(next.id()).is_some_and(|node| node.is_live());
            if !carried || was_there {
                break;
            }
            let op = self.id()?;
            self.push(Op::Merge { op, right: next.id() })?;
        }
        Some(())
    }

    /// Take back every deletion of the characters `back` in text node `id`, one operation per deleter.
    fn revive_text(&mut self, id: NodeId, back: &IdRangeSet) -> Option<()> {
        let now = self.doc.node(id)?;
        let mut by_deleter: BTreeMap<ElemId, IdRangeSet> = BTreeMap::new();
        if let Body::Inline(runs) = now.body() {
            for run in runs.iter().filter(|run| !run.is_live()) {
                let end = run.start().saturating_add(run.len());
                let whole = IdRange { actor: run.actor(), start: run.start(), end };
                let mut outside = IdRangeSet::new();
                outside.insert(whole);
                for range in back.iter() {
                    outside.remove(range);
                }
                let mut wanted = IdRangeSet::new();
                wanted.insert(whole);
                for range in outside.iter() {
                    wanted.remove(range);
                }
                for op in run.deleted_by().iter() {
                    let elems = by_deleter.entry(op).or_default();
                    for range in wanted.iter() {
                        elems.insert(range);
                    }
                }
            }
        }
        for (op, elems) in by_deleter {
            if !elems.is_empty() {
                self.push(Op::Restore { op, elems })?;
            }
        }
        Some(())
    }

    /// Make the text of `id` the text `old` had: its characters are kept by id where they are still in this
    /// node, typed again where they are not, and everything else in the node is deleted.
    fn text(&mut self, old: &Node, id: NodeId, then: &Document) -> Option<()> {
        let Body::Inline(runs) = old.body() else {
            return Some(());
        };
        self.rejoin(old, id, then)?;
        let mut live = IdRangeSet::new();
        live_inside(&self.doc.node(id)?, false, &mut live);
        let mut at = Anchor::Start(id);
        // Where the last character kept under its own id is; the next one kept must come after it.
        let mut reached = None;
        let mut keep = IdRangeSet::new();
        let mut back = IdRangeSet::new();
        for run in runs.iter().filter(|run| run.is_live()) {
            let whole = IdRange {
                actor: run.actor(),
                start: run.start(),
                end: run.start().saturating_add(run.len()),
            };
            let slice = |part: IdRange| -> String {
                let skip = usize::try_from(part.start.saturating_sub(whole.start)).unwrap_or(usize::MAX);
                let take = usize::try_from(part.len()).unwrap_or(usize::MAX);
                run.text().chars().skip(skip).take(take).collect()
            };
            let mut cursor = whole.start;
            let mut pieces = self.doc.char_props(whole);
            pieces.push((IdRange { actor: whole.actor, start: whole.end, end: whole.end }, Props::default()));
            for (piece, props) in pieces {
                let gap = IdRange { actor: whole.actor, start: cursor, end: piece.start };
                if !gap.is_empty() {
                    let last = self.retype(gap, &slice(gap), run.props(), at)?;
                    keep.insert(IdRange {
                        actor: last.actor(),
                        start: last.counter().saturating_sub(gap.len().saturating_sub(1)),
                        end: last.counter().saturating_add(1),
                    });
                    at = Anchor::Elem(last, Side::After);
                }
                cursor = piece.end;
                if piece.is_empty() {
                    continue;
                }
                let first = ElemId::new(piece.actor, piece.start).ok()?;
                let last = first.offset(piece.len().checked_sub(1)?).ok()?;
                let from = self.doc.position(&Anchor::Elem(first, Side::Before));
                let in_order = self.doc.container_of(first) == Some(id) && from >= reached;
                if in_order {
                    reached = self.doc.position(&Anchor::Elem(last, Side::After));
                    keep.insert(piece);
                    back.insert(piece);
                    let changes = prop_changes(&props, run.props());
                    if !changes.is_empty() {
                        let mut elems = IdRangeSet::new();
                        elems.insert(piece);
                        self.push(Op::SetPropsOn { elems, changes })?;
                    }
                    at = Anchor::Elem(last, Side::After);
                } else {
                    let last = self.retype(piece, &slice(piece), run.props(), at)?;
                    keep.insert(IdRange {
                        actor: last.actor(),
                        start: last.counter().saturating_sub(piece.len().saturating_sub(1)),
                        end: last.counter().saturating_add(1),
                    });
                    at = Anchor::Elem(last, Side::After);
                }
            }
        }
        for range in live.iter() {
            back.remove(range);
        }
        self.revive_text(id, &back)?;
        let now = self.doc.node(id)?;
        let mut extra = IdRangeSet::new();
        live_inside(&now, false, &mut extra);
        for range in keep.iter() {
            extra.remove(range);
        }
        self.delete(extra)
    }

    /// Make the rows, columns, cells and merged regions of grid `id` those `old` had.
    fn grid(&mut self, old: &Node, id: NodeId, whole: &Document) -> Option<()> {
        let Body::Grid(then) = old.body() else {
            return Some(());
        };
        let mut lines: BTreeMap<LineId, LineId> = BTreeMap::new();
        for axis in [Axis::Row, Axis::Col] {
            let now = self.doc.node(id)?;
            let Body::Grid(grid) = now.body() else {
                return None;
            };
            let known: BTreeMap<LineId, DelSet> =
                grid.lines(axis).iter().map(|line| (line.id(), line.deleted_by().clone())).collect();
            let mut after = None;
            for line in then.lines(axis).iter().filter(|line| line.is_live()) {
                let mapped = if let Some(deleters) = known.get(&line.id()) {
                    self.revive(line.id(), deleters)?;
                    line.id()
                } else {
                    let made = self.id()?;
                    self.push(Op::InsertLine { axis, id: made, grid: id, after })?;
                    made
                };
                lines.insert(line.id(), mapped);
                after = Some(mapped);
            }
            let wanted: BTreeSet<LineId> = lines.values().copied().collect();
            let mut extra = IdRangeSet::new();
            for (line, _) in
                known.iter().filter(|(line, deleters)| deleters.is_empty() && !wanted.contains(line))
            {
                extra.insert_id(*line);
            }
            self.delete(extra)?;
        }
        // Merged regions: clear the ones that should not be there before bringing any back, since two
        // regions may not overlap.
        let now = self.doc.node(id)?;
        let Body::Grid(grid) = now.body() else {
            return None;
        };
        let wanted: BTreeSet<ElemId> =
            then.regions().filter(|(_, region)| region.is_live()).map(|(id, _)| id).collect();
        let known: BTreeMap<ElemId, DelSet> =
            grid.regions().map(|(id, region)| (id, region.deleted_by().clone())).collect();
        let mut extra = IdRangeSet::new();
        for (region, _) in
            known.iter().filter(|(region, deleters)| deleters.is_empty() && !wanted.contains(region))
        {
            extra.insert_id(*region);
        }
        self.delete(extra)?;
        for (region, corners) in then.regions().filter(|(_, region)| region.is_live()) {
            if let Some(deleters) = known.get(&region) {
                self.revive(region, deleters)?;
            } else {
                let line = |old: LineId| lines.get(&old).copied();
                let (Some(r1), Some(c1), Some(r2), Some(c2)) =
                    (line(corners.r1), line(corners.c1), line(corners.r2), line(corners.c2))
                else {
                    continue;
                };
                let made = self.id()?;
                self.push(Op::SetRegion { id: made, grid: id, r1, c1, r2, c2 })?;
            }
        }
        // Cells: the ones the old grid had get their old content; any other cell is emptied.
        let rows: Vec<LineId> =
            then.rows().filter(|line| line.is_live()).map(crate::grid::Line::id).collect();
        let cols: Vec<LineId> =
            then.cols().filter(|line| line.is_live()).map(crate::grid::Line::id).collect();
        for row in &rows {
            for col in &cols {
                let (Some(new_row), Some(new_col)) = (lines.get(row).copied(), lines.get(col).copied())
                else {
                    continue;
                };
                let cell = cell_id(id, new_row, new_col);
                if let Some(old_cell) = then.cell(*row, *col) {
                    self.push(Op::Materialise { grid: id, row: new_row, col: new_col })?;
                    self.dress(old_cell, cell)?;
                    self.children(old_cell, cell, whole)?;
                } else if let Some(now_cell) = self.doc.node(cell) {
                    // A cell the old grid never had reads as blank: nothing set on it, and inside it only
                    // the empty paragraph a cell is born with.
                    self.plain(cell, then.cell_kind())?;
                    let born = crate::grid::cell_child_id(id, new_row, new_col);
                    let mut extra = IdRangeSet::new();
                    if let Body::Blocks(children) = now_cell.body() {
                        for child in children {
                            live_inside(child.node(), child.node().id() != born, &mut extra);
                        }
                    }
                    self.delete(extra)?;
                    if self.doc.node(born).is_some_and(|node| node.is_live()) {
                        self.plain(born, then.child_kind())?;
                    }
                }
            }
        }
        Some(())
    }

    /// A character anchor for a UTF-16 offset of a text node. A range end must be on a character; in a node
    /// with no text one is typed and deleted at once, which is where a purge would leave such an end too.
    fn anchor_for(&mut self, (node, offset): (NodeId, u64)) -> Option<Anchor> {
        let found = self.doc.anchor_at(node, offset, Side::After)?;
        if matches!(found, Anchor::Elem(..)) {
            return Some(found);
        }
        let id0 = self.id()?;
        let props = TextProps::Set(Props::default());
        self.push(Op::InsertText { id0, at: Anchor::Start(node), text: Arc::from(" "), props })?;
        self.delete(one(id0))?;
        Some(Anchor::Elem(id0, Side::After))
    }

    /// Make the live ranges those `old` had, each showing where it showed then. A range that still exists
    /// and shows in the right place is kept; otherwise it is made again at that place.
    fn ranges(&mut self, old: &Document) -> Option<()> {
        let mut wanted = BTreeSet::new();
        for (id, then) in old.ranges().filter(|(_, range)| range.is_live()) {
            let place = |(node, offset): (NodeId, u64)| Some((*self.nodes.get(&node)?, offset));
            let desired = old.range_as_seen(then).and_then(|[from, to]| Some([place(from)?, place(to)?]));
            if let Some(now) = self.doc.range(id).filter(|now| now.kind == then.kind) {
                if desired.is_none() && !now.is_live() {
                    continue;
                }
                let deleters = now.deleted_by().clone();
                self.revive(id, &deleters)?;
                let shown = self.doc.range(id).and_then(|now| self.doc.range_as_seen(now));
                // A range nobody could see then and that shows now is dropped below with the other extras.
                if shown == desired {
                    wanted.insert(id);
                    if self.doc.range(id)?.data != then.data {
                        let op = self.id()?;
                        self.push(Op::SetRangeData { op, id, data: then.data.clone() })?;
                    }
                    continue;
                }
            }
            let Some([from, to]) = desired else {
                continue;
            };
            let (Some(start), Some(end)) = (self.anchor_for(from), self.anchor_for(to)) else {
                continue;
            };
            let made = self.id()?;
            self.push(Op::PutRange { id: made, kind: then.kind, start, end, data: then.data.clone() })?;
            wanted.insert(made);
        }
        let mut extra = IdRangeSet::new();
        for (id, _) in self.doc.ranges().filter(|(id, range)| range.is_live() && !wanted.contains(id)) {
            extra.insert_id(id);
        }
        self.delete(extra)
    }
}

impl Document {
    /// A node together with every node and character inside it that is not deleted: what to delete so that
    /// nothing of it comes back when someone splits or moves a part of it at the same time. Table cells
    /// themselves cannot be deleted and are left out; what they hold is included.
    pub fn with_everything_inside(&self, id: NodeId) -> Option<IdRangeSet> {
        let mut found = IdRangeSet::new();
        live_inside(&self.node(id)?, true, &mut found);
        Some(found)
    }

    /// The operations that make this document read as `old` did: the same nodes in the same order with the
    /// same kinds and attributes, the same text with the same properties, the same rows, columns and merged
    /// cells, the same ranges. Whatever still exists is brought back under its own id, so comments and
    /// links to it keep working; what was merged away or purged since is made again with new ids.
    /// `fresh(n)` hands out `n` consecutive unused ids. `None` if it runs out, or `old` is not an earlier
    /// version of this document.
    pub fn restore_ops(&self, old: &Self, fresh: &mut dyn FnMut(u64) -> Option<ElemId>) -> Option<Vec<Op>> {
        if old.root.id != self.root.id || shape_of(&old.root.body) != shape_of(&self.root.body) {
            return None;
        }
        let mut work = Work {
            doc: self.clone(),
            ops: Vec::new(),
            fresh,
            copies: BTreeMap::new(),
            nodes: BTreeMap::new(),
        };
        work.nodes.insert(old.root.id, old.root.id);
        let root = old.root.id;
        work.dress(&old.root, root)?;
        match &old.root.body {
            Body::Leaf => {}
            Body::Inline(_) => work.text(&old.root, root, old)?,
            Body::Blocks(_) => work.children(&old.root, root, old)?,
            Body::Grid(_) => work.grid(&old.root, root, old)?,
        }
        work.ranges(old)?;
        Some(work.ops)
    }

    /// [`Self::restore_ops`] for the document's own blocks that `within` picks, and nothing else: they
    /// read as those `old` had that it picks, where the first of them stands now — or, all gone since,
    /// before the nearest block after them then that is still there. With the document as it would read.
    pub fn restore_ops_within(
        &self,
        old: &Self,
        within: &dyn Fn(&Node) -> bool,
        fresh: &mut dyn FnMut(u64) -> Option<ElemId>,
    ) -> Option<(Vec<Op>, Self)> {
        let (Body::Blocks(then), Body::Blocks(now)) = (&old.root.body, &self.root.body) else { return None };
        if old.root.id != self.root.id {
            return None;
        }
        let live = |node: &&Arc<Node>| node.is_live();
        let then: Vec<Arc<Node>> = then.iter().map(crate::node::Child::node).filter(live).cloned().collect();
        let now: Vec<Arc<Node>> = now.iter().map(crate::node::Child::node).filter(live).cloned().collect();
        let olds: Vec<&Arc<Node>> = then.iter().filter(|node| within(node)).collect();
        let ids: BTreeSet<NodeId> = olds.iter().map(|node| node.id()).collect();
        let picked: Vec<NodeId> = now.iter().filter(|node| within(node)).map(|node| node.id()).collect();
        let stays = |node: &&Arc<Node>| !ids.contains(&node.id()) && !picked.contains(&node.id());
        let prev = match (picked.first(), olds.first()) {
            (Some(first), _) => now.iter().take_while(|node| node.id() != *first).filter(stays).last(),
            (None, Some(first)) => {
                let after = then.iter().skip_while(|node| node.id() != first.id()).filter(stays);
                let next = after.map(|node| node.id()).find(|id| now.iter().any(|is| is.id() == *id));
                now.iter().take_while(|node| Some(node.id()) != next).filter(stays).last()
            }
            (None, None) => return Some((Vec::new(), self.clone())),
        };
        let mut work = Work {
            doc: self.clone(),
            ops: Vec::new(),
            fresh,
            copies: BTreeMap::new(),
            nodes: BTreeMap::new(),
        };
        let mut at = prev.map(|node| node.id());
        let mut kept = BTreeSet::new();
        for node in olds {
            let made = work.node(node, self.root.id, at, old)?;
            kept.insert(made);
            at = Some(made);
        }
        let mut extra = IdRangeSet::new();
        for id in picked.into_iter().filter(|id| !kept.contains(id)) {
            if let Some(node) = work.doc.node(id) {
                live_inside(&node, true, &mut extra);
            }
        }
        work.delete(extra)?;
        Some((work.ops, work.doc))
    }
}

/// How a document differs from an earlier version of itself, by id. Deleted content that was brought back
/// leaves no mark, and nothing here depends on deleted content still being stored.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Redline {
    /// Characters, nodes, rows and columns a reader sees now and did not see then.
    pub inserted: IdRangeSet,
    /// Those a reader saw then and does not see now.
    pub deleted: IdRangeSet,
    /// Characters seen in both whose properties differ.
    pub restyled: IdRangeSet,
    /// Nodes seen in both whose kind or attributes differ.
    pub changed: Vec<NodeId>,
    /// Nodes seen in both that changed place relative to the other nodes seen in both.
    pub moved: Vec<NodeId>,
}

impl Redline {
    pub fn is_empty(&self) -> bool {
        self == &Self::default()
    }
}

type Facts = (crate::types::KindId, Vec<(AttrKey, AttrValue)>);

/// What a reader sees of a document, by id.
#[derive(Default)]
struct Shown {
    nodes: BTreeMap<NodeId, Facts>,
    /// Nodes in reading order.
    order: Vec<NodeId>,
    lines: IdRangeSet,
    chars: IdRangeSet,
    /// Runs of characters by first id: one past the last counter, and the properties.
    props: BTreeMap<(ActorId, u64), (u64, Props)>,
}

fn shown(doc: &Document) -> Shown {
    let mut found = Shown::default();
    let mut stack: Vec<Arc<Node>> = vec![Arc::clone(&doc.root)];
    while let Some(node) = stack.pop() {
        if !node.is_live() {
            continue;
        }
        let attrs = node.attrs().filter_map(|(key, value, _)| Some((key, value?.clone()))).collect();
        found.nodes.insert(node.id(), (node.kind(), attrs));
        found.order.push(node.id());
        let before = stack.len();
        match node.body() {
            Body::Leaf => {}
            Body::Blocks(children) => stack.extend(children.iter().map(|child| Arc::clone(child.node()))),
            Body::Inline(runs) => {
                for run in runs.iter().filter(|run| run.is_live()) {
                    let end = run.start().saturating_add(run.len());
                    found.chars.insert(IdRange { actor: run.actor(), start: run.start(), end });
                    found.props.insert((run.actor(), run.start()), (end, run.props().clone()));
                }
            }
            Body::Grid(grid) => {
                for line in grid.rows().chain(grid.cols()).filter(|line| line.is_live()) {
                    found.lines.insert_id(line.id());
                }
                for row in grid.rows().filter(|row| row.is_live()) {
                    for col in grid.cols().filter(|col| col.is_live()) {
                        let born = crate::grid::cell_child_id(node.id(), row.id(), col.id());
                        let cell = grid.cell(row.id(), col.id());
                        // A cell nobody wrote in reads the same whether or not it was ever created.
                        stack.extend(cell.filter(|cell| !reads_blank(cell, born, grid)).map(Arc::clone));
                    }
                }
            }
        }
        if let Some(added) = stack.get_mut(before..) {
            added.reverse();
        }
    }
    found
}

/// True for a cell with nothing set on it that holds nothing, or only the empty paragraph it was born with.
fn reads_blank(cell: &Node, born: NodeId, grid: &crate::grid::GridBody) -> bool {
    let Body::Blocks(children) = cell.body() else {
        return false;
    };
    let plain = |node: &Node, kind| node.kind() == kind && node.attrs().all(|(_, value, _)| value.is_none());
    let mut live = children.iter().map(crate::node::Child::node).filter(|child| child.is_live());
    let inside = match (live.next(), live.next()) {
        (None, _) => true,
        (Some(only), None) => {
            only.id() == born && plain(only, grid.child_kind()) && only.summary().visible_chars == 0
        }
        _ => false,
    };
    inside && plain(cell, grid.cell_kind())
}

fn minus(from: &IdRangeSet, take: &IdRangeSet) -> IdRangeSet {
    let mut left = from.clone();
    for range in take.iter() {
        left.remove(range);
    }
    left
}

/// The positions of a longest increasing run of `values`, as flags.
fn longest_increasing(values: &[usize]) -> Vec<bool> {
    // tails[k] is the index of the smallest value ending an increasing run of length k + 1.
    let mut tails: Vec<usize> = Vec::new();
    let mut before: Vec<Option<usize>> = Vec::with_capacity(values.len());
    for (index, value) in values.iter().enumerate() {
        let at = tails.partition_point(|tail| values.get(*tail).is_some_and(|found| found < value));
        before.push(at.checked_sub(1).and_then(|prev| tails.get(prev).copied()));
        match tails.get_mut(at) {
            Some(slot) => *slot = index,
            None => tails.push(index),
        }
    }
    let mut kept = vec![false; values.len()];
    let mut current = tails.last().copied();
    while let Some(index) = current {
        if let Some(flag) = kept.get_mut(index) {
            *flag = true;
        }
        current = before.get(index).copied().flatten();
    }
    kept
}

impl Document {
    /// How this document differs from `old`, an earlier version of it.
    pub fn redline(&self, old: &Self) -> Redline {
        let (then, now) = (shown(old), shown(self));
        let ids = |shown: &Shown| {
            let mut all = shown.chars.clone();
            for id in shown.nodes.keys() {
                all.insert_id(*id);
            }
            for range in shown.lines.iter() {
                all.insert(range);
            }
            all
        };
        let (had, has) = (ids(&then), ids(&now));
        let mut redline =
            Redline { inserted: minus(&has, &had), deleted: minus(&had, &has), ..Redline::default() };
        for (id, facts) in &now.nodes {
            if then.nodes.get(id).is_some_and(|before| before != facts) {
                redline.changed.push(*id);
            }
        }
        // Properties: walk the runs seen now against the runs seen then.
        for ((actor, start), (end, props)) in &now.props {
            let earlier = then.props.range(..(*actor, *end)).rev();
            for ((_, from), (to, before)) in
                earlier.take_while(|((owner, _), (to, _))| owner == actor && to > start)
            {
                let both = IdRange { actor: *actor, start: (*start).max(*from), end: (*end).min(*to) };
                if !both.is_empty() && before != props {
                    redline.restyled.insert(both);
                }
            }
        }
        let place: BTreeMap<NodeId, usize> =
            then.order.iter().enumerate().map(|(at, id)| (*id, at)).collect();
        let common: Vec<(NodeId, usize)> =
            now.order.iter().filter_map(|id| Some((*id, *place.get(id)?))).collect();
        let places: Vec<usize> = common.iter().map(|(_, at)| *at).collect();
        let still = longest_increasing(&places);
        redline.moved = common.iter().zip(still).filter(|(_, kept)| !kept).map(|((id, _), _)| *id).collect();
        redline
    }
}
