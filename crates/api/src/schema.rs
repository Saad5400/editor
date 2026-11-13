//! The rules plugins declare for their nodes, and checking a document against them.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use ed_model::{AttrKey, AttrValue, Body, Document, KindId, Node, NodeId, PropKey, RangeKind, Shape};

use crate::name::Name;

/// What a node may hold.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Content {
    Leaf,
    Text,
    /// Child nodes. Each name is a node name or a group name. At least `min` children that are not deleted.
    Blocks {
        children: Vec<Name>,
        min: usize,
    },
    /// Rows and columns of `cell` nodes; a new cell starts with one `child` text node.
    Grid {
        cell: Name,
        child: Name,
    },
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct NodeSpec {
    pub name: Name,
    pub content: Content,
    pub groups: Vec<Name>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ValueType {
    Bool,
    Int,
    Str,
    Any,
}

impl ValueType {
    pub fn admits(self, value: &AttrValue) -> bool {
        matches!(
            (self, value),
            (Self::Any, _)
                | (Self::Bool, AttrValue::Bool(_))
                | (Self::Int, AttrValue::Int(_))
                | (Self::Str, AttrValue::Str(_))
        )
    }
}

/// Which nodes something applies to. Each name is a node name or a group name.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Scope {
    Everywhere,
    Only(Vec<Name>),
}

/// An attribute any plugin may attach to nodes, its own or another plugin's.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct AttrSpec {
    pub name: Name,
    pub value: ValueType,
    pub on: Scope,
}

/// A property of text. `on` names the text nodes that may carry it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PropSpec {
    pub name: Name,
    pub value: ValueType,
    pub inherits: bool,
    pub on: Scope,
}

#[derive(Clone, Debug)]
pub(crate) struct NodeRule {
    pub(crate) name: Name,
    pub(crate) owner: Name,
    pub(crate) shape: Shape,
    pub(crate) children: BTreeSet<KindId>,
    pub(crate) min: usize,
}

#[derive(Clone, Debug)]
pub(crate) struct ValueRule {
    pub(crate) name: Name,
    pub(crate) owner: Name,
    pub(crate) value: ValueType,
    /// `None` is everywhere.
    pub(crate) on: Option<BTreeSet<KindId>>,
}

impl ValueRule {
    fn admits(&self, kind: KindId, value: &AttrValue) -> bool {
        self.value.admits(value) && self.on.as_ref().is_none_or(|kinds| kinds.contains(&kind))
    }
}

/// One way a node breaks the rules of its kind.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Problem {
    /// The root is not of the kind declared as root.
    Root {
        found: KindId,
    },
    /// The node does not hold what its kind holds.
    Shape {
        node: NodeId,
    },
    Child {
        parent: NodeId,
        child: NodeId,
    },
    TooFew {
        node: NodeId,
        live: usize,
        min: usize,
    },
    /// `chars` characters of a text node carry a property the node may not have, or a value of the wrong
    /// type.
    Prop {
        node: NodeId,
        prop: PropKey,
        chars: u64,
    },
    Attr {
        node: NodeId,
        key: AttrKey,
    },
}

impl Problem {
    /// True if `old` is the same problem and this one is no worse. A user is not held to a problem that
    /// was there before their edit, only to not adding to it.
    pub fn excused_by(&self, old: &Self) -> bool {
        match (self, old) {
            (Self::TooFew { node, live, .. }, Self::TooFew { node: before, live: had, .. }) => {
                node == before && live >= had
            }
            (Self::Prop { node, prop, chars }, Self::Prop { node: before, prop: same, chars: had }) => {
                node == before && prop == same && chars <= had
            }
            _ => self == old,
        }
    }
}

/// Every rule of every registered plugin. A kind, attribute or property nobody registered is left alone:
/// it comes from a plugin this build does not have.
#[derive(Clone, Debug, Default)]
pub struct Schema {
    pub(crate) root: Option<KindId>,
    pub(crate) nodes: BTreeMap<KindId, NodeRule>,
    pub(crate) attrs: BTreeMap<AttrKey, ValueRule>,
    pub(crate) props: BTreeMap<PropKey, ValueRule>,
    pub(crate) ranges: BTreeMap<RangeKind, (Name, Name)>,
    pub(crate) followers: BTreeMap<KindId, KindId>,
    pub(crate) unsplit: BTreeSet<AttrKey>,
    pub(crate) untold: BTreeSet<AttrKey>,
}

fn same_shape(shape: Shape, body: &Body) -> bool {
    match (shape, body) {
        (Shape::Leaf, Body::Leaf) | (Shape::Blocks, Body::Blocks(_)) | (Shape::Inline, Body::Inline(_)) => {
            true
        }
        (Shape::Grid { cell, child }, Body::Grid(grid)) => {
            grid.cell_kind() == cell && grid.child_kind() == child
        }
        _ => false,
    }
}

impl Schema {
    pub fn root(&self) -> Option<KindId> {
        self.root
    }

    /// The kind of an empty block split off the end of a block of `kind`, when it is not `kind` itself.
    pub fn follower(&self, kind: KindId) -> Option<KindId> {
        self.followers.get(&kind).copied()
    }

    /// Whether an attribute belongs to the first half only when a block is split in two: a page break
    /// before the block, the number a list starts again from.
    pub fn stays_at_split(&self, key: AttrKey) -> bool {
        self.unsplit.contains(&key)
    }

    /// Whether an attribute tells two blocks that read the same apart: see
    /// [`crate::Registrar::no_difference`].
    pub fn tells_apart(&self, key: AttrKey) -> bool {
        !self.untold.contains(&key)
    }

    /// Whether a node of `kind` may carry this value of an attribute. One nobody registered may be
    /// anywhere.
    pub fn admits_attr(&self, kind: KindId, key: AttrKey, value: &AttrValue) -> bool {
        self.attrs.get(&key).is_none_or(|rule| rule.admits(kind, value))
    }

    pub fn knows(&self, kind: KindId) -> bool {
        self.nodes.contains_key(&kind)
    }

    pub fn name_of(&self, kind: KindId) -> Option<&Name> {
        self.nodes.get(&kind).map(|rule| &rule.name)
    }

    /// The plugin that registered a kind.
    pub fn owner_of(&self, kind: KindId) -> Option<&Name> {
        self.nodes.get(&kind).map(|rule| &rule.owner)
    }

    /// An attribute's name and the plugin that registered it.
    pub fn attr(&self, key: AttrKey) -> Option<(&Name, &Name)> {
        self.attrs.get(&key).map(|rule| (&rule.name, &rule.owner))
    }

    /// A text property's name and the plugin that registered it.
    pub fn prop(&self, key: PropKey) -> Option<(&Name, &Name)> {
        self.props.get(&key).map(|rule| (&rule.name, &rule.owner))
    }

    /// What a node of this kind holds; `None` for a kind nobody registered.
    pub fn shape(&self, kind: KindId) -> Option<Shape> {
        self.nodes.get(&kind).map(|rule| rule.shape)
    }

    pub fn min_children(&self, kind: KindId) -> usize {
        self.nodes.get(&kind).map_or(0, |rule| rule.min)
    }

    /// False only when both kinds are registered and the parent's rule leaves the child out.
    pub fn allows_child(&self, parent: KindId, child: KindId) -> bool {
        match self.nodes.get(&parent) {
            Some(rule) if self.knows(child) => rule.children.contains(&child),
            _ => true,
        }
    }

    /// The kinds a node of kind `parent` may hold, in handle order.
    pub fn children_of(&self, parent: KindId) -> impl Iterator<Item = KindId> + '_ {
        self.nodes.get(&parent).into_iter().flat_map(|rule| rule.children.iter().copied())
    }

    pub fn kinds(&self) -> impl Iterator<Item = KindId> + '_ {
        self.nodes.keys().copied()
    }

    pub fn knows_range(&self, kind: RangeKind) -> bool {
        self.ranges.contains_key(&kind)
    }

    /// Every rule `node` itself breaks, including being somewhere its kind may not be: `parent` is the
    /// node that holds it as a child, if one does. A deleted node breaks nothing. Each check costs no more
    /// than the node's own attributes and text, however many children it has.
    pub fn node_problems(&self, node: &Node, parent: Option<&Node>, found: &mut Vec<Problem>) {
        if !node.is_live() {
            return;
        }
        let id = node.id();
        let kind = node.kind();
        if let Some(parent) = parent.filter(|parent| !self.allows_child(parent.kind(), kind)) {
            found.push(Problem::Child { parent: parent.id(), child: id });
        }
        for (key, value, _) in node.attrs() {
            let bad = |rule: &ValueRule| value.is_some_and(|value| !rule.admits(kind, value));
            if self.attrs.get(&key).is_some_and(bad) {
                found.push(Problem::Attr { node: id, key });
            }
        }
        let Some(rule) = self.nodes.get(&kind) else {
            return;
        };
        if !same_shape(rule.shape, node.body()) {
            found.push(Problem::Shape { node: id });
            return;
        }
        if let Some(live) = node.live_children().and_then(|live| usize::try_from(live).ok())
            && live < rule.min
        {
            found.push(Problem::TooFew { node: id, live, min: rule.min });
        }
        if let Body::Inline(runs) = node.body() {
            let mut bad: BTreeMap<PropKey, u64> = BTreeMap::new();
            for run in runs.iter().filter(|run| run.is_live()) {
                for (prop, value) in run.props().iter() {
                    if self.props.get(&prop).is_some_and(|rule| !rule.admits(kind, value)) {
                        let chars = bad.entry(prop).or_default();
                        *chars = chars.saturating_add(run.len());
                    }
                }
            }
            found.extend(bad.into_iter().map(|(prop, chars)| Problem::Prop { node: id, prop, chars }));
        }
    }

    /// The problems of the nodes in `ids`. A node inside a deleted one is checked like any other, so that
    /// what a restore brings back is already in order.
    pub fn problems_in(&self, doc: &Document, ids: impl IntoIterator<Item = NodeId>) -> Vec<Problem> {
        let mut found: Vec<Problem> = self.root_problem(doc).into_iter().collect();
        for id in ids {
            let Some(node) = doc.node(id) else {
                continue;
            };
            let holder = doc.parent_of(id).and_then(|parent| doc.node(parent));
            let holder = holder.filter(|parent| matches!(parent.body(), Body::Blocks(_)));
            self.node_problems(&node, holder.as_deref(), &mut found);
        }
        found
    }

    fn root_problem(&self, doc: &Document) -> Option<Problem> {
        let found = doc.root().kind();
        self.root.filter(|root| *root != found).map(|_| Problem::Root { found })
    }

    /// Every problem of every node that is not itself deleted, including nodes inside deleted ones and in
    /// the cells of deleted rows and columns.
    pub fn problems(&self, doc: &Document) -> Vec<Problem> {
        let mut found: Vec<Problem> = self.root_problem(doc).into_iter().collect();
        let mut stack: Vec<(Arc<Node>, Option<Arc<Node>>)> = vec![(Arc::clone(doc.root()), None)];
        while let Some((node, parent)) = stack.pop() {
            self.node_problems(&node, parent.as_deref(), &mut found);
            match node.body() {
                Body::Blocks(children) => {
                    let below =
                        children.iter().map(|child| (Arc::clone(child.node()), Some(Arc::clone(&node))));
                    stack.extend(below);
                }
                Body::Grid(grid) => {
                    for row in grid.rows() {
                        for col in grid.cols() {
                            stack.extend(grid.cell(row.id(), col.id()).map(|cell| (Arc::clone(cell), None)));
                        }
                    }
                }
                Body::Leaf | Body::Inline(_) => {}
            }
        }
        found
    }
}
