//! Ids, id ranges, order keys and whole-number lengths. Depends on no other workspace crate.

mod digest;
mod id;
mod order;
mod range;
mod units;

pub use digest::Digest;
pub use id::{ActorId, ElemId, IdError, MAX_COUNTER};
pub use order::OrderKey;
pub use range::{IdRange, IdRangeSet};
pub use units::{Affinity, Au, Size};
