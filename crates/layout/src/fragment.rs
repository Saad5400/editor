//! What layout produces: boxes with a size, placed inside their parent.

use core::any::Any;
use core::fmt;
use std::sync::Arc;

use ed_model::NodeId;

use ed_base::{Au, Size};
use ed_display::{List, Rect};

/// What a node's layout leaves in its fragment for painting and for finding positions.
pub trait Payload: Any + Send + Sync + fmt::Debug {
    fn as_any(&self) -> &dyn Any;

    /// Add what the fragment shows to the page's list. `at` is the fragment's box on the sheet.
    fn paint(&self, at: Rect, list: &mut List) {
        let _ = (at, list);
    }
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

/// A fragment and where it sits: `inline` from the edge of its parent where lines start, `block` down
/// from its parent's top.
#[derive(Clone, Debug)]
pub struct Placed {
    pub inline: Au,
    pub block: Au,
    pub fragment: Arc<Fragment>,
}
