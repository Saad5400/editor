use core::fmt;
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

/// What a node holds.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Shape {
    Leaf,
    Blocks,
    Inline,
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
