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
    Prop {
        node: NodeId,
        prop: PropKey,
    },
    Attr {
        node: NodeId,
        key: AttrKey,
    },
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

    /// The first rule `node` itself breaks. Deleted children do not count; a deleted node breaks nothing.
    pub fn node_problem(&self, node: &Node) -> Option<Problem> {
        if !node.is_live() {
            return None;
        }
        let id = node.id();
        let kind = node.kind();
        for (key, value, _) in node.attrs() {
            let bad = |rule: &ValueRule| value.is_some_and(|value| !rule.admits(kind, value));
            if self.attrs.get(&key).is_some_and(bad) {
                return Some(Problem::Attr { node: id, key });
            }
        }
        let rule = self.nodes.get(&kind)?;
        if !same_shape(rule.shape, node.body()) {
            return Some(Problem::Shape { node: id });
        }
        match node.body() {
            Body::Blocks(children) => {
                let mut live = 0usize;
                for child in children.iter().map(ed_model::Child::node).filter(|child| child.is_live()) {
                    live = live.saturating_add(1);
                    if !self.allows_child(kind, child.kind()) {
                        return Some(Problem::Child { parent: id, child: child.id() });
                    }
                }
                (live < rule.min).then_some(Problem::TooFew { node: id, live, min: rule.min })
            }
            Body::Inline(runs) => {
                for run in runs.iter().filter(|run| run.is_live()) {
                    for (prop, value) in run.props().iter() {
                        if self.props.get(&prop).is_some_and(|rule| !rule.admits(kind, value)) {
                            return Some(Problem::Prop { node: id, prop });
                        }
                    }
                }
                None
            }
            Body::Leaf | Body::Grid(_) => None,
        }
    }

    /// The problems of the nodes in `ids` that still exist.
    pub fn problems_in(&self, doc: &Document, ids: impl IntoIterator<Item = NodeId>) -> Vec<Problem> {
        let found = ids.into_iter().filter_map(|id| self.node_problem(&*doc.node(id)?));
        self.root_problem(doc).into_iter().chain(found).collect()
    }

    fn root_problem(&self, doc: &Document) -> Option<Problem> {
        let found = doc.root().kind();
        self.root.filter(|root| *root != found).map(|_| Problem::Root { found })
    }

    /// Every problem in what a reader can see: deleted nodes and the cells of deleted rows and columns are
    /// skipped with everything inside them.
    pub fn problems(&self, doc: &Document) -> Vec<Problem> {
        let mut found: Vec<Problem> = self.root_problem(doc).into_iter().collect();
        let mut stack: Vec<Arc<Node>> = vec![Arc::clone(doc.root())];
        while let Some(node) = stack.pop() {
            if !node.is_live() {
                continue;
            }
            found.extend(self.node_problem(&node));
            match node.body() {
                Body::Blocks(children) => {
                    stack.extend(children.iter().map(|child| Arc::clone(child.node())));
                }
                Body::Grid(grid) => {
                    for row in grid.rows().filter(|row| row.is_live()) {
                        for col in grid.cols().filter(|col| col.is_live()) {
                            stack.extend(grid.cell(row.id(), col.id()).map(Arc::clone));
                        }
                    }
                }
                Body::Leaf | Body::Inline(_) => {}
            }
        }
        found
    }
}
