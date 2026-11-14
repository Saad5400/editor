//! What one user's view has folded away: parts of the document that are in it, whole, and on none
//! of this view's pages. Folds are held by the name a plugin knows them by — a clause's — and read
//! again from the document after every change. Nothing here is stored or sent to anyone.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use ed_api::Registry;
use ed_model::{Document, NodeId};

#[derive(Debug, Default)]
pub(crate) struct Folds {
    names: BTreeSet<Arc<str>>,
    /// Every block left out: the fold it is of, and what it held when it was last read.
    left_out: BTreeMap<NodeId, (Arc<str>, u128)>,
    /// The blocks that stay shown of what is folded: set fainter.
    faint: BTreeSet<NodeId>,
}

/// The blocks a fold leaves out as the document stands, each with what it holds.
fn held(doc: &Document, blocks: &[NodeId]) -> BTreeMap<NodeId, u128> {
    let live = |id: &NodeId| doc.node(*id).filter(|node| node.is_live());
    blocks.iter().filter_map(|id| Some((*id, live(id)?.content_hash()))).collect()
}

impl Folds {
    /// The names of what is folded, in the order of the names.
    pub(crate) fn names(&self) -> impl Iterator<Item = &Arc<str>> {
        self.names.iter()
    }

    /// Fold what a name means, or show it again. `false` where that changes nothing: it stood so
    /// already, or nothing of that name can be folded.
    pub(crate) fn set(&mut self, registry: &Registry, doc: &Document, name: &str, folded: bool) -> bool {
        let changed = if folded {
            registry.fold(doc, name).is_some() && self.names.insert(Arc::from(name))
        } else {
            self.names.remove(name)
        };
        if changed {
            self.follow(registry, doc, false);
        }
        changed
    }

    /// Read from the document again what each fold leaves out: a block that came into a clause is
    /// folded with it, one that left is shown, and a fold whose name means nothing any more is
    /// forgotten. After a change of the user's `own`, a fold whose blocks are no longer what they
    /// were — one changed, went or came — is opened: nobody changes what they cannot see.
    pub(crate) fn follow(&mut self, registry: &Registry, doc: &Document, own: bool) {
        let before = std::mem::take(&mut self.left_out);
        let was = |name: &Arc<str>| -> BTreeMap<NodeId, u128> {
            let of = before.iter().filter(|(_, (fold, _))| fold == name);
            of.map(|(id, (_, hash))| (*id, *hash)).collect()
        };
        self.faint.clear();
        let mut names = BTreeSet::new();
        for name in std::mem::take(&mut self.names) {
            let Some(fold) = registry.fold(doc, &name) else { continue };
            let now = held(doc, &fold.left_out);
            if own && now != was(&name) {
                continue;
            }
            self.faint.extend(fold.shown);
            self.left_out.extend(now.into_iter().map(|(id, hash)| (id, (Arc::clone(&name), hash))));
            names.insert(name);
        }
        self.names = names;
    }

    /// The fold that leaves a node out: the node's own, or that of something it stands in.
    fn over(&self, doc: &Document, node: NodeId) -> Option<&Arc<str>> {
        if self.left_out.is_empty() {
            return None;
        }
        let mut above = Some(node);
        while let Some(id) = above {
            if let Some((name, _)) = self.left_out.get(&id) {
                return Some(name);
            }
            above = doc.parent_of(id);
        }
        None
    }

    /// Whether a node is on none of this view's pages because of a fold.
    pub(crate) fn hides(&self, doc: &Document, node: NodeId) -> bool {
        self.over(doc, node).is_some()
    }

    /// Open the fold that leaves a node out. `false` where none does.
    pub(crate) fn open_over(&mut self, registry: &Registry, doc: &Document, node: NodeId) -> bool {
        let Some(name) = self.over(doc, node).cloned() else {
            return false;
        };
        self.set(registry, doc, &name, false)
    }

    /// The blocks left out, for the pages.
    pub(crate) fn blocks(&self) -> BTreeSet<NodeId> {
        self.left_out.keys().copied().collect()
    }

    /// The blocks that stay shown of what is folded.
    pub(crate) fn faint(&self) -> &BTreeSet<NodeId> {
        &self.faint
    }
}
