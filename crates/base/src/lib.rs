//! Ids, id ranges and order keys. Depends on no other workspace crate.

mod digest;
mod id;
mod order;
mod range;

pub use digest::Digest;
pub use id::{ActorId, ElemId, IdError, MAX_COUNTER};
pub use order::OrderKey;
pub use range::{IdRange, IdRangeSet};
