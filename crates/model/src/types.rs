use core::fmt;
use std::collections::BTreeMap;
use std::sync::Arc;

use ed_base::ElemId;

pub type NodeId = ElemId;
pub type OpId = ElemId;

/// Opaque handle to a node kind. The model never interprets it.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct KindId(pub u32);

/// Opaque handle to an attribute name.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct AttrKey(pub u32);

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum AttrValue {
    Null,
    Bool(bool),
    Int(i64),
    Str(Arc<str>),
}

/// Opaque handle to a text property. The top bit marks one that newly typed text does not inherit.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct PropKey(u32);

const NO_INHERIT: u32 = 1 << 31;

impl PropKey {
    pub const fn new(index: u32, inherits: bool) -> Self {
        Self(if inherits { index & !NO_INHERIT } else { index | NO_INHERIT })
    }

    pub const fn inherits(self) -> bool {
        self.0 & NO_INHERIT == 0
    }

    pub const fn raw(self) -> u32 {
        self.0
    }

    pub(crate) const fn from_raw(raw: u32) -> Self {
        Self(raw)
    }
}

/// Set a property (`Some`) or clear it (`None`).
pub type PropChange = (PropKey, Option<AttrValue>);

/// The properties of a run of text. Two equal sets compare equal however they were built.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Props(Option<Arc<BTreeMap<PropKey, AttrValue>>>);

impl Props {
    pub fn is_empty(&self) -> bool {
        self.0.is_none()
    }

    pub fn get(&self, key: PropKey) -> Option<&AttrValue> {
        self.0.as_ref()?.get(&key)
    }

    pub fn iter(&self) -> impl Iterator<Item = (PropKey, &AttrValue)> + '_ {
        self.0.iter().flat_map(|map| map.iter().map(|(key, value)| (*key, value)))
    }

    fn from_map(map: BTreeMap<PropKey, AttrValue>) -> Self {
        Self(if map.is_empty() { None } else { Some(Arc::new(map)) })
    }

    #[must_use]
    pub fn with(&self, changes: &[PropChange]) -> Self {
        let mut map = self.0.as_deref().cloned().unwrap_or_default();
        for (key, value) in changes {
            match value {
                Some(value) => map.insert(*key, value.clone()),
                None => map.remove(key),
            };
        }
        Self::from_map(map)
    }

    /// The properties newly typed text takes from its neighbour.
    #[must_use]
    pub fn inherited(&self) -> Self {
        Self::from_map(
            self.iter().filter(|(key, _)| key.inherits()).map(|(key, value)| (key, value.clone())).collect(),
        )
    }
}

/// The properties of inserted text.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum TextProps {
    /// Copy the inheritable properties of the nearest live character, left first, at the moment of applying.
    Inherit,
    Set(Props),
}

pub type RangeId = ElemId;

/// Opaque handle to a kind of anchored range (comment, lock, bookmark…).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct RangeKind(pub u32);

/// What a node holds.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Shape {
    Leaf,
    Blocks,
    Inline,
    /// Rows and columns; each cell is a `cell` node holding blocks, created with one `child` text block.
    Grid {
        cell: KindId,
        child: KindId,
    },
}

pub type LineId = ElemId;
pub type RegionId = ElemId;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Axis {
    Row,
    Col,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Side {
    Before,
    After,
}

/// A place in text that survives edits.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Anchor {
    Elem(ElemId, Side),
    /// The start of a text container; forwards to the join if the container was merged away.
    Start(NodeId),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NodePos {
    After(NodeId),
    FirstIn(NodeId),
}

/// Why an operation was refused. The document is unchanged.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fail {
    /// It names an id that does not exist.
    Dependency,
    Invalid,
    /// The policy does not allow it.
    Denied,
}

impl fmt::Display for Fail {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Dependency => "operation names an id that does not exist",
            Self::Invalid => "operation is not valid here",
            Self::Denied => "operation is not permitted",
        })
    }
}

impl core::error::Error for Fail {}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Outcome {
    Applied,
    NoOp,
}
