//! What layout produces: boxes with a size, placed inside their parent.

use core::any::Any;
use core::fmt;
use std::sync::Arc;

use ed_model::NodeId;

use ed_base::{Affinity, Au, Size};
use ed_display::{List, Rect};

/// What a node's layout leaves in its fragment for painting and for finding positions.
pub trait Payload: Any + Send + Sync + fmt::Debug {
    fn as_any(&self) -> &dyn Any;

    /// Add what the fragment shows to the page's list. `at` is the fragment's box on the sheet.
    fn paint(&self, at: Rect, list: &mut List) {
        let _ = (at, list);
    }

    /// The place in the node's text nearest to a point of the sheet: an offset in UTF-16 units and the
    /// side of it. `None` if the fragment holds no text.
    fn hit(&self, at: Rect, x: Au, y: Au) -> Option<(u64, Affinity)> {
        let _ = (at, x, y);
        None
    }

    /// Where a caret at an offset of the node's text stands, as a box of no width. `None` if that place
    /// is not in this fragment.
    fn caret(&self, at: Rect, offset: u64, affinity: Affinity) -> Option<Rect> {
        let _ = (at, offset, affinity);
        None
    }

    /// Add the boxes that cover the node's text between two offsets, as far as it is in this fragment.
    fn cover(&self, at: Rect, from: u64, to: u64, boxes: &mut Vec<Rect>) {
        let _ = (at, from, to, boxes);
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
