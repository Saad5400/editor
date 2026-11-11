//! One page's fragments turned into the list of what to draw.

use ed_base::Au;
use ed_display::{List, Rect};

use crate::fragment::Fragment;
use crate::pages::{Geometry, Page};

/// Everything the page shows, parents before their children. Children are placed from the edge where
/// lines start: the left one, or the right one on a right-to-left sheet.
pub fn paint(page: &Page, geometry: &Geometry) -> List {
    let mut list = List::new();
    let left = if geometry.rtl { geometry.end } else { geometry.start };
    let mut waiting: Vec<(&Fragment, Au, Au)> = vec![(&page.body, left, geometry.top)];
    while let Some((fragment, x, y)) = waiting.pop() {
        let size = fragment.size;
        if let Some(payload) = &fragment.payload {
            payload.paint(Rect { x, y, width: size.inline, height: size.block }, &mut list);
        }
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
    list
}
