//! One page's fragments on the sheet: what to draw, and which text is where.

use ed_base::{Affinity, Au};
use ed_display::{List, Rect};
use ed_model::NodeId;

use crate::fragment::Fragment;
use crate::pages::{Geometry, Page};

/// Every fragment of the page with its box on the sheet, parents before their children. Children are
/// placed from the edge where lines start: the left one, or the right one on a right-to-left sheet.
fn boxes<'a>(page: &'a Page, geometry: &Geometry) -> Vec<(&'a Fragment, Rect)> {
    let mut found = Vec::new();
    let left = if geometry.rtl { geometry.end } else { geometry.start };
    let mut waiting: Vec<(&Fragment, Au, Au)> = vec![(&page.body, left, geometry.top)];
    while let Some((fragment, x, y)) = waiting.pop() {
        let size = fragment.size;
        found.push((fragment, Rect { x, y, width: size.inline, height: size.block }));
        // Last child first, so that the first child is the next one taken.
        for child in fragment.children.iter().rev() {
            let from_start = if geometry.rtl {
                size.inline.minus(child.inline).minus(child.fragment.size.inline)
            } else {
                child.inline
            };
            waiting.push((&child.fragment, x.plus(from_start), y.plus(child.block)));
        }
    }
    found
}

/// Everything the page shows.
pub fn paint(page: &Page, geometry: &Geometry) -> List {
    let mut list = List::new();
    for (fragment, at) in boxes(page, geometry) {
        if let Some(payload) = &fragment.payload {
            payload.paint(at, &mut list);
        }
    }
    list
}

/// A place in a node's text.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Hit {
    pub node: NodeId,
    /// In UTF-16 units of the node's visible text.
    pub offset: u64,
    pub affinity: Affinity,
}

/// How far a point is from a stretch that starts at `from`: nothing when it is inside. The far end is not
/// part of the stretch, so a point where two stretches meet is in the second.
fn outside(point: Au, from: Au, length: Au) -> i64 {
    let (point, from, to) = (i64::from(point.0), i64::from(from.0), i64::from(from.plus(length).0));
    from.saturating_sub(point).max(point.saturating_sub(to.saturating_sub(1))).max(0)
}

/// The place in the text of the page nearest to a point of the sheet: the text at the point's height, or
/// failing that the nearest above or below, and at that height the nearest sideways.
pub fn hit(page: &Page, geometry: &Geometry, x: Au, y: Au) -> Option<Hit> {
    let mut best: Option<((i64, i64), Hit)> = None;
    for (fragment, at) in boxes(page, geometry) {
        let Some((offset, affinity)) = fragment.payload.as_ref().and_then(|payload| payload.hit(at, x, y))
        else {
            continue;
        };
        let away = (outside(y, at.y, at.height), outside(x, at.x, at.width));
        if best.as_ref().is_none_or(|(least, _)| away < *least) {
            best = Some((away, Hit { node: fragment.node, offset, affinity }));
        }
    }
    best.map(|(_, hit)| hit)
}

/// Where on the page a caret in a node's text stands. `None` if that place is on another page.
pub fn caret(page: &Page, geometry: &Geometry, at: Hit) -> Option<Rect> {
    boxes(page, geometry)
        .into_iter()
        .filter(|(fragment, _)| fragment.node == at.node)
        .find_map(|(fragment, on)| fragment.payload.as_ref()?.caret(on, at.offset, at.affinity))
}

/// The boxes on the page that cover a node's text between two offsets.
pub fn cover(page: &Page, geometry: &Geometry, node: NodeId, from: u64, to: u64) -> Vec<Rect> {
    let mut found = Vec::new();
    for (fragment, at) in boxes(page, geometry) {
        if let (true, Some(payload)) = (fragment.node == node, &fragment.payload) {
            payload.cover(at, from, to, &mut found);
        }
    }
    found
}
