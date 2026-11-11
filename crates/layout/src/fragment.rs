//! What layout produces: boxes with a size, placed inside their parent.

use core::any::Any;
use core::fmt;
use std::sync::Arc;

use ed_model::NodeId;

use crate::units::{Au, Size};

/// What a node's layout leaves in its fragment for painting and for finding positions.
pub trait Payload: Any + Send + Sync + fmt::Debug {
    fn as_any(&self) -> &dyn Any;
}

/// The part of one node that sits on one page. Never changed once made, so it can be kept and placed again.
#[derive(Debug)]
pub struct Fragment {
    pub node: NodeId,
    pub size: Size,
    pub children: Vec<Placed>,
    pub payload: Option<Arc<dyn Payload>>,
    /// An earlier page holds the part before this one.
    pub continues: bool,
    /// A later page holds the part after this one.
    pub more: bool,
}

/// A fragment and where it sits, measured from its parent's start corner.
#[derive(Clone, Debug)]
pub struct Placed {
    pub inline: Au,
    pub block: Au,
    pub fragment: Arc<Fragment>,
}
