//! The document model. Names no node type.

mod codec;
mod diff;
mod doc;
mod grid;
mod hash;
mod history;
mod node;
mod op;
mod perm;
pub mod pmap;
mod purge;
mod read;
pub mod seq;
mod suggest;
mod text;
mod txn;
mod types;
mod version;

pub use codec::DecodeError;
pub use diff::Changed;
pub use doc::{Document, Range, Slot};
pub use grid::{GridBody, Line, Region, cell_child_id, cell_id};
pub use history::{Did, invert};
pub use node::{Body, Child, MergeRecord, Node};
pub use op::{AnchorPos, Op, PropEdit};
pub use perm::{DocPos, Role, Rules, Touch};
pub use suggest::{Proposed, Status, Suggestion, SuggestionId};
pub use text::{DelSet, RUN_CAP, TextRun, UNSEQUENCED};
pub use txn::{AllowAll, Commit, CommitBody, Policy, Repair, Txn};
pub use types::{
    Anchor, AttrKey, AttrValue, Axis, Fail, KindId, LineId, NodeId, NodePos, OpId, Outcome, PropChange,
    PropKey, Props, RangeId, RangeKind, RegionId, Shape, Side, TextProps,
};
pub use version::Redline;
