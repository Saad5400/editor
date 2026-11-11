use std::collections::BTreeMap;
use std::sync::Arc;

use ed_base::{ActorId, ElemId, OrderKey};

use crate::node::{Body, Child, Node, child_index};
use crate::pmap::PMap;
use crate::seq::Seq;
use crate::text::DelSet;
use crate::types::{Anchor, AttrValue, Fail, KindId, NodeId, OpId, RangeId, RangeKind};

#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct NodeLoc {
    pub(crate) parent: Option<NodeId>,
    pub(crate) key: OrderKey,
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
}

impl Document {
    /// A document holding only a root that contains blocks.
    pub fn new(root: NodeId, kind: KindId) -> Self {
        let key = OrderKey::between(None, None);
        let node = Node {
            id: root,
            key: key.clone(),
            kind,
            attrs: Arc::new(BTreeMap::new()),
            del: DelSet::default(),
            merged: None,
            body: Body::Blocks(Seq::new()),
        };
        Self {
            root: Arc::new(node),
            nodes: PMap::new().insert(root, NodeLoc { parent: None, key }),
            runs: PMap::new(),
            ranges: PMap::new(),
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

    /// Order keys from the root's child down to `id`; empty for the root.
    fn chain(&self, id: NodeId) -> Result<Vec<OrderKey>, Fail> {
        let limit = self.nodes.len();
        let mut keys = Vec::new();
        let mut current = id;
        loop {
            let loc = self.nodes.get(&current).ok_or(Fail::Dependency)?;
            let Some(parent) = loc.parent else {
                break;
            };
            if keys.len() > limit {
                return Err(Fail::Invalid);
            }
            keys.push(loc.key.clone());
            current = parent;
        }
        keys.reverse();
        Ok(keys)
    }

    pub(crate) fn fetch(&self, id: NodeId) -> Result<Arc<Node>, Fail> {
        let mut node = Arc::clone(&self.root);
        for key in self.chain(id)? {
            let Body::Blocks(children) = &node.body else {
                return Err(Fail::Invalid);
            };
            let index = child_index(children, &key).ok_or(Fail::Invalid)?;
            let child = Arc::clone(&children.get(index).ok_or(Fail::Invalid)?.0);
            node = child;
        }
        Ok(node)
    }

    /// Put `replacement` where node `id` is, copying only the path from the root.
    pub(crate) fn replace(&mut self, id: NodeId, replacement: Node) -> Result<(), Fail> {
        let mut path: Vec<(Arc<Node>, usize)> = Vec::new();
        let mut node = Arc::clone(&self.root);
        for key in self.chain(id)? {
            let Body::Blocks(children) = &node.body else {
                return Err(Fail::Invalid);
            };
            let index = child_index(children, &key).ok_or(Fail::Invalid)?;
            let child = Arc::clone(&children.get(index).ok_or(Fail::Invalid)?.0);
            path.push((node, index));
            node = child;
        }
        let mut rebuilt = Arc::new(replacement);
        while let Some((parent, index)) = path.pop() {
            let Body::Blocks(children) = &parent.body else {
                return Err(Fail::Invalid);
            };
            let children = children.update(index, |_| Child(rebuilt)).map_err(|_| Fail::Invalid)?;
            rebuilt = Arc::new(Node { body: Body::Blocks(children), ..(*parent).clone() });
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
            for op in node.del.iter() {
                let _ = write!(out, " del={op}");
            }
            if let Some(merge) = &node.merged {
                let _ = write!(out, " merged={merge:?}");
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
            let _ = write!(out, " data={:?}@{}", range.data, range.data_writer);
            for op in range.del.iter() {
                let _ = write!(out, " del={op}");
            }
            out.push('\n');
        }
        out
    }

    /// Structural invariants; `Err` names the first violation.
    #[doc(hidden)]
    pub fn check(&self) -> Result<(), String> {
        let mut seen_nodes = 0usize;
        let mut seen_runs = 0usize;
        let mut stack: Vec<(Arc<Node>, Option<NodeId>)> = vec![(Arc::clone(&self.root), None)];
        while let Some((node, parent)) = stack.pop() {
            seen_nodes = seen_nodes.saturating_add(1);
            let loc = self.nodes.get(&node.id).ok_or_else(|| format!("node {} is not indexed", node.id))?;
            if loc.parent != parent || loc.key != node.key {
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
                        stack.push((Arc::clone(&child.0), Some(node.id)));
                    }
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
        if seen_nodes != self.nodes.len() || seen_runs != self.runs.len() {
            return Err(format!(
                "index holds {} nodes and {} runs, tree holds {seen_nodes} and {seen_runs}",
                self.nodes.len(),
                self.runs.len()
            ));
        }
        for (id, range) in self.ranges.iter() {
            if self.nodes.contains_key(id) || self.locate_char(*id).is_some() {
                return Err(format!("range id {id} is also a node or character id"));
            }
            for anchor in [range.start, range.end] {
                if !matches!(anchor, Anchor::Elem(elem, _) if self.locate_char(elem).is_some()) {
                    return Err(format!("range {id} is not anchored to a character"));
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
