//! One page's fragments on the sheet: what to draw, and which text is where.

use ed_base::{Affinity, Au};
use ed_display::{Item, List, Rect};
use ed_model::NodeId;

use crate::fragment::{Fragment, Payload, Step, Stepped};
use crate::pages::{Geometry, Page};

/// Every fragment of the page with its box on the sheet, parents before their children. Children are
/// placed from the edge where lines start: the left one, or the right one on a right-to-left sheet.
fn boxes<'a>(page: &'a Page, geometry: &Geometry) -> Vec<(&'a Fragment, Rect)> {
    let mut found = flow(page, geometry);
    // What stands outside the flow — at the head and the foot of the page — after it.
    for stood in &page.stood {
        found.extend(boxes_of(&stood.fragment, stood.x, stood.y, geometry.rtl));
    }
    found
}

/// The fragments a point of the sheet belongs with: those of the part standing outside the flow that
/// the point is in — the head of the page, its foot — or else those of the flow. So a click, and a
/// caret going up and down, stay in the part they are in.
fn around<'a>(page: &'a Page, geometry: &Geometry, x: Au, y: Au) -> Vec<(&'a Fragment, Rect)> {
    for stood in &page.stood {
        let size = stood.fragment.size;
        let inside = outside(x, stood.x, size.inline) == 0 && outside(y, stood.y, size.block) == 0;
        if inside {
            return boxes_of(&stood.fragment, stood.x, stood.y, geometry.rtl);
        }
    }
    flow(page, geometry)
}

/// The fragments of the page's flow alone, with their boxes.
fn flow<'a>(page: &'a Page, geometry: &Geometry) -> Vec<(&'a Fragment, Rect)> {
    let left = if geometry.rtl { geometry.end } else { geometry.start };
    boxes_of(&page.body, left, geometry.top, geometry.rtl)
}

/// Every fragment under one, itself first, with its box when the one's corner is at `x` and `y`.
fn boxes_of(top: &Fragment, x: Au, y: Au, rtl: bool) -> Vec<(&Fragment, Rect)> {
    let mut found = Vec::new();
    let mut waiting: Vec<(&Fragment, Au, Au)> = vec![(top, x, y)];
    while let Some((fragment, x, y)) = waiting.pop() {
        let size = fragment.size;
        found.push((fragment, Rect { x, y, width: size.inline, height: size.block }));
        // Last child first, so that the first child is the next one taken.
        for child in fragment.children.iter().rev() {
            let from_start = if rtl {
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
    draw(&boxes(page, geometry), geometry.rtl, &mut list);
    list
}

/// Draw a fragment and everything under it with its corner at `x` and `y` of the sheet: what stands on
/// a page besides the document's own flow. On a sheet that starts at the right, children are placed
/// from the right.
pub fn paint_fragment(fragment: &Fragment, x: Au, y: Au, rtl: bool, list: &mut List) {
    draw(&boxes_of(fragment, x, y, rtl), rtl, list);
}

fn draw(found: &[(&Fragment, Rect)], rtl: bool, list: &mut List) {
    for (fragment, at) in found {
        let Some(payload) = &fragment.payload else { continue };
        // What is only shown again is drawn where it is placed, with everything under it.
        for echo in payload.echoes() {
            let from_start =
                if rtl { at.width.minus(echo.inline).minus(echo.fragment.size.inline) } else { echo.inline };
            draw(&boxes_of(&echo.fragment, at.x.plus(from_start), at.y.plus(echo.block), rtl), rtl, list);
        }
        if !(rtl && payload.laid_from_start()) {
            payload.paint(*at, list);
            continue;
        }
        // Drawn from the left, then turned round in the fragment's box.
        let mut own = List::new();
        payload.paint(*at, &mut own);
        let turned = |rect: Rect| {
            let far = at.x.0.saturating_add(at.x.0).saturating_add(at.width.0);
            Rect { x: Au(far.saturating_sub(rect.x.0).saturating_sub(rect.width.0)), ..rect }
        };
        for item in own.items {
            list.push(match item {
                Item::Fill { rect, color } => Item::Fill { rect: turned(rect), color },
                Item::Image { src, rect } => Item::Image { src, rect: turned(rect) },
                glyphs @ Item::Glyphs { .. } => glyphs,
            });
        }
    }
    // What floats is drawn last, over the text of every block.
    for (fragment, at) in found {
        if let Some(payload) = &fragment.payload {
            payload.over(*at, list);
        }
    }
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
    for (fragment, at) in around(page, geometry, x, y) {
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

/// The box on the page of the object that is the character at an offset of a node's text. `None` if
/// that character is no object, or stands on another page.
pub fn object(page: &Page, geometry: &Geometry, node: NodeId, offset: u64) -> Option<Rect> {
    let mut found = Vec::new();
    for (fragment, at) in boxes(page, geometry) {
        if let (true, Some(payload)) = (fragment.node == node, &fragment.payload) {
            payload.objects(at, &mut found);
        }
    }
    found.into_iter().find(|(at, _)| *at == offset).map(|(_, rect)| rect)
}

/// The box a node takes on the page: of the first of its parts there. `None` if it has none on it.
pub fn frame(page: &Page, geometry: &Geometry, node: NodeId) -> Option<Rect> {
    boxes(page, geometry).into_iter().find(|(fragment, _)| fragment.node == node).map(|(_, at)| at)
}

/// Where a caret goes from a place in a node's text, asked of the node's part on this page. `None` if
/// the node has no text here.
pub fn step(page: &Page, geometry: &Geometry, at: Hit, how: Step) -> Option<Stepped> {
    boxes(page, geometry)
        .into_iter()
        .filter(|(fragment, _)| fragment.node == at.node)
        .find_map(|(fragment, _)| fragment.payload.as_ref()?.step(at.offset, at.affinity, how))
}

/// The nodes that have text in the page's flow, in the order they are placed.
pub fn text_nodes(page: &Page, geometry: &Geometry) -> Vec<NodeId> {
    text_nodes_in(flow(page, geometry))
}

/// The nodes that have text anywhere on the page: in its flow, then in what stands outside it.
pub fn text_nodes_all(page: &Page, geometry: &Geometry) -> Vec<NodeId> {
    text_nodes_in(boxes(page, geometry))
}

fn text_nodes_in(boxes: Vec<(&Fragment, Rect)>) -> Vec<NodeId> {
    let mut found: Vec<NodeId> = Vec::new();
    for (fragment, at) in boxes {
        let mut lines = Vec::new();
        if let Some(payload) = &fragment.payload {
            payload.lines(at, &mut lines);
        }
        if !lines.is_empty() && !found.contains(&fragment.node) {
            found.push(fragment.node);
        }
    }
    found
}

/// A line of text on the page: its box, the fragment it is in and that fragment's box.
type Band<'a> = (Rect, &'a Fragment, &'a dyn Payload, Rect);

fn bands(boxes: Vec<(&Fragment, Rect)>) -> Vec<Band<'_>> {
    let mut found = Vec::new();
    for (fragment, at) in boxes {
        let Some(payload) = &fragment.payload else { continue };
        let mut lines = Vec::new();
        payload.lines(at, &mut lines);
        found.extend(lines.into_iter().map(|line| (line, fragment, &**payload, at)));
    }
    found
}

/// The place on a line nearest to `x`.
fn on_band(band: &Band<'_>, x: Au) -> Option<Hit> {
    let (line, fragment, payload, at) = band;
    let middle = line.y.plus(Au(line.height.0.div_euclid(2)));
    let (offset, affinity) = payload.hit(*at, x, middle)?;
    Some(Hit { node: fragment.node, offset, affinity })
}

/// How good a line is to go to: a line that `x` is over before one beside it, then the given order.
fn rank(line: &Rect, x: Au, order: i64) -> (bool, i64, i64) {
    let beside = outside(x, line.x, line.width);
    (beside > 0, order, beside)
}

/// The place one line down or up from a caret's box, as near to `x` as that line allows. `None` if the
/// page has no line of text on that side.
pub fn line_step(page: &Page, geometry: &Geometry, from: Rect, x: Au, down: bool) -> Option<Hit> {
    // Within the part of the page the caret is in: the flow, or the head or the foot.
    let middle = from.y.plus(Au(from.height.0.div_euclid(2)));
    let all = bands(around(page, geometry, from.x, middle));
    let (top, bottom) = (i64::from(from.y.0), i64::from(from.y.plus(from.height).0));
    let side = |line: &Rect| {
        let (y, end) = (i64::from(line.y.0), i64::from(line.y.plus(line.height).0));
        if down { (y >= bottom).then_some(y) } else { (end <= top).then_some(end.saturating_neg()) }
    };
    let best = all.iter().filter_map(|band| Some((rank(&band.0, x, side(&band.0)?), band)));
    on_band(best.min_by_key(|(rank, _)| *rank)?.1, x)
}

/// The place on the first or the last line of a page, as near to `x` as that line allows.
pub fn line_edge(page: &Page, geometry: &Geometry, x: Au, first: bool) -> Option<Hit> {
    let all = bands(flow(page, geometry));
    let order = |line: &Rect| {
        let y = i64::from(line.y.0);
        if first { y } else { y.saturating_neg() }
    };
    on_band(all.iter().min_by_key(|band| rank(&band.0, x, order(&band.0)))?, x)
}
