//! What layout produces: boxes with a size, placed inside their parent.

use core::any::Any;
use core::fmt;
use std::sync::Arc;

use ed_model::NodeId;

use ed_base::{Affinity, Au, Size};
use ed_display::{List, Rect};

/// Artwork which belongs to a physical sheet independently of its storage node.
/// The node and offset still identify the editable object for inspection and deletion.
#[derive(Clone, Debug)]
pub struct SheetObject {
    pub index: usize,
    pub node: NodeId,
    pub offset: u64,
    pub rect: Rect,
    pub payload: Arc<dyn Payload>,
}

/// Room the text beside or under a node keeps out of: what floats from the node and asks the
/// text to go round it. Counted from the left edge of the node's box and down from its top.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Kept {
    pub left: Au,
    pub right: Au,
    pub top: Au,
    pub bottom: Au,
    /// No line stands beside it.
    pub clear: bool,
}

/// The lines of a grid a fragment rules, from its corner: where each of its rows starts and, last,
/// where the last one ends; the number of each row; and where each row's upright lines stand, from
/// the edge its lines are laid from, `rule` thick.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Grid {
    pub tops: Vec<Au>,
    pub rows: Vec<usize>,
    pub edges: Vec<Vec<Au>>,
    pub rule: Au,
}

/// What a node's layout leaves in its fragment for painting and for finding positions.
pub trait Payload: Any + Send + Sync + fmt::Debug {
    fn as_any(&self) -> &dyn Any;

    /// Add what the fragment shows to the page's list. `at` is the fragment's box on the sheet.
    fn paint(&self, at: Rect, list: &mut List) {
        let _ = (at, list);
    }

    /// Fragments drawn with this one that are no part of the page's text: seen where they are placed
    /// in the fragment's box, as its children are, and never clicked, found or counted. What a table
    /// shows again at the top of a page: the rows at its head.
    fn echoes(&self) -> &[Placed] {
        &[]
    }

    /// Whether what `paint` draws is laid out from the edge where lines start, as the fragment's children
    /// are: on a sheet that starts at the right it is then drawn the other way round in the fragment's
    /// box. The lines of a table are; text, which knows its own direction, is not.
    fn laid_from_start(&self) -> bool {
        false
    }

    /// The rows and columns the fragment rules, if it rules any: what a hand that takes hold of a
    /// table's line needs.
    fn grid(&self) -> Option<Grid> {
        None
    }

    /// Room in and under the fragment's box that the text of the nodes after it keeps out of:
    /// what floats from it and asks the text to go round it.
    fn keeps_out(&self) -> Vec<Kept> {
        Vec::new()
    }

    /// Add what the fragment shows over everything else on the page: what floats. Called for every
    /// fragment of the page after all of them have been painted.
    fn over(&self, at: Rect, list: &mut List) {
        let _ = (at, list);
    }

    /// Add what the fragment shows under everything else on the page: what floats behind the text.
    /// Called for every fragment of the page before any of them is painted.
    fn under(&self, at: Rect, list: &mut List) {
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

    /// Where a caret goes from a place in the node's text. Any fragment of the node can answer for the
    /// whole node. `None` if the fragment holds no text or the place is not in it.
    fn step(&self, offset: u64, affinity: Affinity, step: Step) -> Option<Stepped> {
        let _ = (offset, affinity, step);
        None
    }

    /// Report objects anchored to a sheet, separately from objects that follow the text.
    fn sheet_objects(&self, _node: NodeId, _found: &mut Vec<SheetObject>) {}

    /// Add the box of every line of text in this fragment, top to bottom.
    fn lines(&self, at: Rect, lines: &mut Vec<Rect>) {
        let _ = (at, lines);
    }

    /// Add the boxes that cover the node's text between two offsets, as far as it is in this fragment.
    fn cover(&self, at: Rect, from: u64, to: u64, boxes: &mut Vec<Rect>) {
        let _ = (at, from, to, boxes);
    }

    /// Add the box of every object that stands in the node's text in this fragment — a picture, a box
    /// with words in it — with the offset of its character, whether it stands in its line or floats.
    fn objects(&self, at: Rect, found: &mut Vec<(u64, Rect)>) {
        let _ = (at, found);
    }
}

/// A move of the caret that the node's own text decides.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Step {
    /// One sign to the left or right, as the text is seen.
    Left,
    Right,
    /// To the start of a word on that side.
    WordLeft,
    WordRight,
    /// To where the caret's line starts or ends, in the order of the text.
    LineStart,
    LineEnd,
}

/// Where a step leads.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stepped {
    /// A place in the same node.
    At(u64, Affinity),
    /// Out of the node, to the text before it.
    Before,
    /// Out of the node, to the text after it.
    After,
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
