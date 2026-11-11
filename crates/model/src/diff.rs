//! Where two versions of a document differ, found by following the parts they do not share.

use std::sync::Arc;

use crate::doc::Document;
use crate::node::{Body, Child, Node, child_index};
use crate::types::NodeId;

/// The stretch of shown nodes that differs between two versions. Nodes are counted in reading order, a node
/// before what it holds, the root being 0. Every shown node before `from` is the same in both, and so is
/// every one from `old_to` in the old version onwards, which sits at `new_to` onwards in the new one. The
/// nodes that hold the stretch are the same in kind and attributes; only what they hold differs.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Changed {
    pub from: u64,
    pub old_to: u64,
    pub new_to: u64,
}

fn same_shell(a: &Node, b: &Node) -> bool {
    a.id == b.id
        && a.kind == b.kind
        && a.is_live()
        && b.is_live()
        && (Arc::ptr_eq(&a.attrs, &b.attrs) || a.attrs == b.attrs)
}

fn same_child(a: &Child, b: &Child) -> bool {
    Arc::ptr_eq(&a.0, &b.0)
}

impl Document {
    /// What changed since `old`, as far as the tree of nodes goes; `None` when the tree is the very same.
    /// Costs the depth of the change, not the size of the document. The stretch may be wider than the true
    /// difference, never narrower.
    pub fn changed_since(&self, old: &Self) -> Option<Changed> {
        if Arc::ptr_eq(&self.root, &old.root) {
            return None;
        }
        let (mut was, mut now) = (Arc::clone(&old.root), Arc::clone(&self.root));
        let mut base = 0u64;
        loop {
            let whole = Changed {
                from: base,
                old_to: base.saturating_add(was.summary().visible_nodes),
                new_to: base.saturating_add(now.summary().visible_nodes),
            };
            let (Body::Blocks(a), Body::Blocks(b)) = (&was.body, &now.body) else {
                return Some(whole);
            };
            if !same_shell(&was, &now) {
                return Some(whole);
            }
            let prefix = a.common_prefix(b, &same_child);
            let room = a.len().min(b.len()).saturating_sub(prefix);
            let suffix = a.common_suffix(b, &same_child).min(room);
            let inside = base.saturating_add(1);
            let from = inside.saturating_add(a.summary_before(prefix).visible_nodes);
            let (a_end, b_end) = (a.len().saturating_sub(suffix), b.len().saturating_sub(suffix));
            let only = |end: usize| end.saturating_sub(prefix) == 1;
            if only(a_end)
                && only(b_end)
                && let (Some(x), Some(y)) = (a.get(prefix), b.get(prefix))
                && x.0.id == y.0.id
            {
                let next = (Arc::clone(&x.0), Arc::clone(&y.0));
                (was, now) = next;
                base = from;
                continue;
            }
            return Some(Changed {
                from,
                old_to: inside.saturating_add(a.summary_before(a_end).visible_nodes),
                new_to: inside.saturating_add(b.summary_before(b_end).visible_nodes),
            });
        }
    }

    /// The node holding `id` and where `id` sits among that node's children, deleted ones counted.
    pub fn index_in_parent(&self, id: NodeId) -> Option<(NodeId, usize)> {
        let loc = self.nodes.get(&id)?;
        let parent = loc.parent?;
        let holder = self.fetch(parent).ok()?;
        let Body::Blocks(children) = &holder.body else {
            return None;
        };
        Some((parent, child_index(children, &loc.key)?))
    }
}
