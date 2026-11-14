//! What was worked out for a node at a width, kept until the node's content changes.

use std::collections::BTreeMap;
use std::sync::Arc;

use ed_model::{Document, NodeId};

use crate::fragment::Fragment;
use crate::layout::Prepared;
use ed_base::Au;

struct Entry {
    hash: u128,
    inline: Au,
    prepared: Arc<dyn Prepared>,
    /// The node placed whole under one label, once that has been asked for.
    whole: Option<(Option<Arc<str>>, Arc<Fragment>)>,
}

/// At most this many widths are remembered for one node.
const KEPT: usize = 2;

#[derive(Default)]
pub(crate) struct Cache {
    by_node: BTreeMap<NodeId, Vec<Entry>>,
}

pub(crate) type Hit = (Arc<dyn Prepared>, Option<Arc<Fragment>>);

impl Cache {
    pub(crate) fn get(&self, node: NodeId, hash: u128, inline: Au, label: Option<&Arc<str>>) -> Option<Hit> {
        let entry = self.by_node.get(&node)?.iter().find(|e| e.hash == hash && e.inline == inline)?;
        let whole = entry.whole.as_ref().filter(|(under, _)| under.as_ref() == label);
        Some((Arc::clone(&entry.prepared), whole.map(|(_, fragment)| Arc::clone(fragment))))
    }

    pub(crate) fn put(&mut self, node: NodeId, hash: u128, inline: Au, prepared: Arc<dyn Prepared>) {
        let entries = self.by_node.entry(node).or_default();
        entries.retain(|e| e.hash == hash);
        if entries.len() >= KEPT {
            entries.remove(0);
        }
        entries.push(Entry { hash, inline, prepared, whole: None });
    }

    pub(crate) fn set_whole(
        &mut self,
        node: NodeId,
        hash: u128,
        inline: Au,
        label: Option<Arc<str>>,
        whole: &Arc<Fragment>,
    ) {
        let found = self.by_node.get_mut(&node);
        let entry = found.and_then(|e| e.iter_mut().find(|e| e.hash == hash && e.inline == inline));
        if let Some(entry) = entry {
            entry.whole = Some((label, Arc::clone(whole)));
        }
    }

    pub(crate) fn len(&self) -> usize {
        self.by_node.len()
    }

    /// Forget what was kept of one node, whatever its content.
    pub(crate) fn forget(&mut self, node: NodeId) {
        self.by_node.remove(&node);
    }

    pub(crate) fn clear(&mut self) {
        self.by_node.clear();
    }

    /// Forget every node that is gone or whose content is no longer what was kept.
    pub(crate) fn sweep(&mut self, doc: &Document) {
        self.by_node.retain(|id, entries| {
            let Some(node) = doc.node(*id).filter(|node| node.is_live()) else {
                return false;
            };
            let hash = node.content_hash();
            entries.retain(|e| e.hash == hash);
            !entries.is_empty()
        });
    }
}
