//! The client side: a replica holding confirmed state, pending transactions and the view.

mod editor;
mod find;
mod fold;
mod replica;
mod session;
mod view;

pub use editor::{Editor, Ran};
pub use find::{MOST_FOUND, Wanted, find_in};
pub use replica::{Received, Replica, ReplicaError};
pub use session::Session;
pub use view::{CARET, FAINT, Look, Marked, Motion, Other, Overlay, PICKED, PICKED_CELLS, Pick, View};
