use std::collections::BTreeMap;
use std::sync::Arc;

use ed_base::OrderKey;

use crate::grid::GridBody;
use crate::hash::Cached;
use crate::seq::{Bias, Dimension, Item, Seq, Summary};
use crate::text::{ByKey, DelSet, TextRun};
use crate::types::{Anchor, AttrKey, AttrValue, KindId, NodeId, OpId, Shape};

/// Left on a text container that was merged into its previous sibling.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct MergeRecord {
    pub op: OpId,
    pub into: NodeId,
    pub boundary: Anchor,
    /// The commit number the merge was applied at.
    pub seq: u64,
}

pub(crate) type Attrs = Arc<BTreeMap<AttrKey, (Option<AttrValue>, OpId)>>;

#[derive(Clone, Debug)]
pub struct Node {
    pub(crate) id: NodeId,
    pub(crate) key: OrderKey,
    pub(crate) kind: KindId,
    /// The operation that last changed the kind; `None` while it is the kind the node was created with.
    pub(crate) kind_writer: Option<OpId>,
    pub(crate) attrs: Attrs,
    pub(crate) del: DelSet,
    pub(crate) merged: Option<MergeRecord>,
    pub(crate) body: Body,
    pub(crate) hash: Cached,
}

#[derive(Clone, Debug)]
pub enum Body {
    Leaf,
    Blocks(Seq<Child>),
    Inline(Seq<TextRun>),
    Grid(GridBody),
}

impl Body {
    pub(crate) fn empty(shape: Shape) -> Self {
        match shape {
            Shape::Leaf => Self::Leaf,
            Shape::Blocks => Self::Blocks(Seq::new()),
            Shape::Inline => Self::Inline(Seq::new()),
            Shape::Grid { cell, child } => Self::Grid(GridBody::empty(cell, child)),
        }
    }
}

impl Node {
    pub fn id(&self) -> NodeId {
        self.id
    }

    pub fn kind(&self) -> KindId {
        self.kind
    }

    pub fn kind_writer(&self) -> Option<OpId> {
        self.kind_writer
    }

    pub fn body(&self) -> &Body {
        &self.body
    }

    pub fn deleted_by(&self) -> &DelSet {
        &self.del
    }

    pub fn merged(&self) -> Option<&MergeRecord> {
        self.merged.as_ref()
    }

    /// Neither deleted nor merged away. Says nothing about its ancestors.
    pub fn is_live(&self) -> bool {
        self.del.is_empty() && self.merged.is_none()
    }

    /// Every attribute register: the value (`None` when unset) and the operation that wrote it.
    pub fn attrs(&self) -> impl Iterator<Item = (AttrKey, Option<&AttrValue>, OpId)> + '_ {
        self.attrs.iter().map(|(key, (value, writer))| (*key, value.as_ref(), *writer))
    }

    pub fn attr(&self, key: AttrKey) -> Option<&AttrValue> {
        self.attrs.get(&key).and_then(|(value, _)| value.as_ref())
    }

    /// The operation that last wrote attribute `key`, if any did.
    pub fn attr_writer(&self, key: AttrKey) -> Option<OpId> {
        self.attrs.get(&key).map(|(_, writer)| *writer)
    }

    /// Hash of what a reader sees of this node and everything inside it; zero for a node that is not shown.
    /// Remembered per node, so asking again after an edit elsewhere costs nothing.
    pub fn content_hash(self: &Arc<Self>) -> u128 {
        crate::hash::content_hash(self)
    }

    /// How many child nodes are neither deleted nor merged away; `None` if it does not hold child nodes.
    pub fn live_children(&self) -> Option<u64> {
        match &self.body {
            Body::Blocks(children) => Some(children.summary().live_items),
            _ => None,
        }
    }

    pub fn summary(&self) -> NodeSummary {
        let mut summary =
            NodeSummary { max_key: Some(self.key.clone()), total_nodes: 1, ..NodeSummary::default() };
        match &self.body {
            Body::Leaf => {}
            Body::Blocks(children) => {
                let below = children.summary();
                summary.total_nodes = summary.total_nodes.saturating_add(below.total_nodes);
                summary.total_chars = below.total_chars;
                summary.visible_nodes = below.visible_nodes;
                summary.visible_chars = below.visible_chars;
                summary.visible_utf16 = below.visible_utf16;
            }
            Body::Inline(runs) => {
                let below = runs.summary();
                summary.total_chars = below.total_chars;
                summary.visible_chars = below.visible_chars;
                summary.visible_utf16 = below.visible_utf16;
            }
            Body::Grid(grid) => {
                summary.total_nodes = summary.total_nodes.saturating_add(grid.below.total_nodes);
                summary.total_chars = grid.below.total_chars;
                summary.visible_nodes = grid.below.visible_nodes;
                summary.visible_chars = grid.below.visible_chars;
                summary.visible_utf16 = grid.below.visible_utf16;
            }
        }
        if self.is_live() {
            summary.visible_nodes = summary.visible_nodes.saturating_add(1);
            summary.live_items = 1;
        } else {
            summary.visible_nodes = 0;
            summary.visible_chars = 0;
            summary.visible_utf16 = 0;
        }
        summary
    }
}

/// A node as an item of its parent's sequence.
#[derive(Clone, Debug)]
pub struct Child(pub(crate) Arc<Node>);

impl Child {
    pub fn node(&self) -> &Arc<Node> {
        &self.0
    }
}

/// What a subtree adds up to. `visible_*` skip deleted and merged-away content.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct NodeSummary {
    pub(crate) max_key: Option<OrderKey>,
    pub visible_nodes: u64,
    /// How many of the items themselves are neither deleted nor merged away, whatever is inside them.
    pub live_items: u64,
    pub visible_chars: u64,
    pub visible_utf16: u64,
    pub total_nodes: u64,
    pub total_chars: u64,
}

impl Summary for NodeSummary {
    fn add(&mut self, other: &Self) {
        if other.max_key.is_some() {
            self.max_key.clone_from(&other.max_key);
        }
        self.visible_nodes = self.visible_nodes.saturating_add(other.visible_nodes);
        self.live_items = self.live_items.saturating_add(other.live_items);
        self.visible_chars = self.visible_chars.saturating_add(other.visible_chars);
        self.visible_utf16 = self.visible_utf16.saturating_add(other.visible_utf16);
        self.total_nodes = self.total_nodes.saturating_add(other.total_nodes);
        self.total_chars = self.total_chars.saturating_add(other.total_chars);
    }
}

impl Item for Child {
    type Summary = NodeSummary;

    fn summary(&self) -> NodeSummary {
        self.0.summary()
    }
}

impl Dimension<NodeSummary> for ByKey {
    fn of(summary: &NodeSummary) -> Self {
        Self(summary.max_key.clone())
    }

    fn plus(self, other: Self) -> Self {
        self.plus_key(other)
    }
}

pub(crate) fn child_index(children: &Seq<Child>, key: &OrderKey) -> Option<usize> {
    let index = children.seek(&ByKey(Some(key.clone())), Bias::Left).index;
    children.get(index).filter(|child| child.0.key == *key).map(|_| index)
}

pub(crate) fn run_index(runs: &Seq<TextRun>, key: &OrderKey) -> Option<usize> {
    let index = runs.seek(&ByKey(Some(key.clone())), Bias::Left).index;
    runs.get(index).filter(|run| run.key == *key).map(|_| index)
}
