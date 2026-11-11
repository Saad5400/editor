//! The client side: a replica holding confirmed state, pending transactions and the view.

mod replica;

pub use replica::{Received, Replica, ReplicaError};
