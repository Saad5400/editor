//! One page's fragments on the sheet: what to draw, and which text is where.

use ed_base::{Affinity, Au};
use ed_display::{Item, List, Rect};
use ed_model::NodeId;

use crate::fragment::{Fragment, Grid, Payload, Step, Stepped};
use crate::pages::Page;

/// Every fragment of the page with its box on the sheet, parents before their children. Children are
/// placed from the edge where lines start: the left one, or the right one on a right-to-left sheet.
fn boxes(page: &Page) -> Vec<(&Fragment, Rect)> {
    let mut found = flow(page);
    // What stands outside the flow — at the head and the foot of the page — after it.
    for stood in page.stood.iter().chain(&page.notes) {
        found.extend(boxes_of(&stood.fragment, stood.x, stood.y, page.sheet.rtl));
    }
    found
}

/// The fragments a point of the sheet belongs with: those of the part standing outside the flow that
/// the point is in — the head of the page, its foot — or else those of the flow. So a click, and a
/// caret going up and down, stay in the part they are in.
fn around(page: &Page, x: Au, y: Au) -> Vec<(&Fragment, Rect)> {
    for stood in page.stood.iter().chain(&page.notes) {
        let size = stood.fragment.size;
        let inside = outside(x, stood.x, size.inline) == 0 && outside(y, stood.y, size.block) == 0;
        if inside {
            return boxes_of(&stood.fragment, stood.x, stood.y, page.sheet.rtl);
        }
    }
    flow(page)
}

/// The fragments of the page's flow alone, with their boxes.
fn flow(page: &Page) -> Vec<(&Fragment, Rect)> {
    let left = if page.sheet.rtl { page.sheet.end } else { page.sheet.start };
    boxes_of(&page.body, left, page.sheet.top, page.sheet.rtl)
}

/// Every fragment under one, itself first, with its box when the one's corner is at `x` and `y`.
pub(crate) fn boxes_of(top: &Fragment, x: Au, y: Au, rtl: bool) -> Vec<(&Fragment, Rect)> {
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
pub fn paint(page: &Page) -> List {
    let mut list = List::new();
    for object in &page.pinned {
        object.payload.under(object.rect, &mut list);
    }
    draw(&boxes(page), page.sheet.rtl, &mut list);
    for object in &page.pinned {
        object.payload.paint(object.rect, &mut list);
    }
    // A short line over what is set at the page's foot, from the side its lines start at.
    if let Some(first) = page.notes.first() {
        let wide = Au(first.fragment.size.inline.0.div_euclid(3));
        let x = if page.sheet.rtl { first.x.plus(first.fragment.size.inline).minus(wide) } else { first.x };
        let rect = Rect { x, y: first.y.minus(crate::pages::OVER_NOTES), width: wide, height: Au(32) };
        list.push(Item::Fill { rect, color: ed_display::Color(0x8686_86FF) });
    }
    list
}

/// Draw a fragment and everything under it with its corner at `x` and `y` of the sheet: what stands on
/// a page besides the document's own flow. On a sheet that starts at the right, children are placed
/// from the right.
pub fn paint_fragment(fragment: &Fragment, x: Au, y: Au, rtl: bool, list: &mut List) {
    draw(&boxes_of(fragment, x, y, rtl), rtl, list);
}

fn draw(found: &[(&Fragment, Rect)], rtl: bool, list: &mut List) {
    // What floats behind the text is drawn first, under the text of every block.
    for (fragment, at) in found {
        if let Some(payload) = &fragment.payload {
            payload.under(*at, list);
        }
    }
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
pub fn hit(page: &Page, x: Au, y: Au) -> Option<Hit> {
    let found = around(page, x, y);
    // In a table the cell under the point holds the place, however far from it its words stand.
    let cell = cell_at(&found, page.sheet.rtl, x, y);
    let within = |at: &Rect| {
        cell.is_none_or(|cell| {
            at.x >= cell.x
                && at.x.plus(at.width) <= cell.x.plus(cell.width)
                && at.y >= cell.y
                && at.y < cell.y.plus(cell.height)
        })
    };
    nearest(&found, x, y, within).or_else(|| cell.and_then(|_| nearest(&found, x, y, |_| true)))
}

/// The box of the cell of a ruled grid a point is in — of the innermost grid, where one is in another —
/// from its lines: between the lines down around the point and the lines across above and under it.
fn cell_at(found: &[(&Fragment, Rect)], rtl: bool, x: Au, y: Au) -> Option<Rect> {
    let inside = |at: &Rect| x >= at.x && x < at.x.plus(at.width) && y >= at.y && y < at.y.plus(at.height);
    let grids = grids_in(found, rtl);
    let (_, at, grid) = grids.iter().filter(|(_, at, _)| inside(at)).min_by_key(|(_, at, _)| at.height)?;
    let band = grid.tops.iter().skip(1).position(|top| y < at.y.plus(*top))?;
    let (top, bottom) =
        (at.y.plus(*grid.tops.get(band)?), at.y.plus(*grid.tops.get(band.saturating_add(1))?));
    let edges = grid.edges.get(band)?;
    let left = edges.iter().map(|edge| at.x.plus(*edge)).filter(|edge| *edge <= x).max().unwrap_or(at.x);
    let right = edges
        .iter()
        .map(|edge| at.x.plus(*edge))
        .filter(|edge| *edge > x)
        .min()
        .unwrap_or(at.x.plus(at.width));
    Some(Rect { x: left, y: top, width: right.minus(left).plus(grid.rule), height: bottom.minus(top) })
}

/// The place in text nearest a point, among the fragments whose box `keep` takes.
fn nearest(found: &[(&Fragment, Rect)], x: Au, y: Au, keep: impl Fn(&Rect) -> bool) -> Option<Hit> {
    let mut best: Option<((i64, i64), Hit)> = None;
    for (fragment, at) in found.iter().filter(|(_, at)| keep(at)).map(|(fragment, at)| (*fragment, *at)) {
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
pub fn caret(page: &Page, at: Hit) -> Option<Rect> {
    caret_in(&boxes(page), at)
}

/// Every fragment of a page with its box: what many questions about one page are answered from,
/// made once for them all.
pub type Boxes<'a> = Vec<(&'a Fragment, Rect)>;

/// The boxes of a page, for [`caret_in`], [`object_in`] and [`frame_in`].
pub fn boxes_of_page(page: &Page) -> Boxes<'_> {
    boxes(page)
}

/// As [`caret`], from the boxes of the page.
pub fn caret_in(boxes: &[(&Fragment, Rect)], at: Hit) -> Option<Rect> {
    boxes
        .iter()
        .filter(|(fragment, _)| fragment.node == at.node)
        .find_map(|(fragment, on)| fragment.payload.as_ref()?.caret(*on, at.offset, at.affinity))
}

/// As [`object`], from the boxes of the page.
pub fn object_in(boxes: &[(&Fragment, Rect)], node: NodeId, offset: u64) -> Option<Rect> {
    let mut found = Vec::new();
    for (fragment, at) in boxes {
        if let (true, Some(payload)) = (fragment.node == node, &fragment.payload) {
            payload.objects(*at, &mut found);
        }
    }
    found.into_iter().find(|(at, _)| *at == offset).map(|(_, rect)| rect)
}

/// Every box on the page of the object at an offset of a node's text: one whose words flow with
/// its line has one on each line they are on.
pub(crate) fn objects_in(boxes: &[(&Fragment, Rect)], node: NodeId, offset: u64) -> Vec<Rect> {
    let mut found = Vec::new();
    for (fragment, at) in boxes {
        if let (true, Some(payload)) = (fragment.node == node, &fragment.payload) {
            payload.objects(*at, &mut found);
        }
    }
    found.into_iter().filter(|(at, _)| *at == offset).map(|(_, rect)| rect).collect()
}

/// As [`frame`], from the boxes of the page.
pub fn frame_in(boxes: &[(&Fragment, Rect)], node: NodeId) -> Option<Rect> {
    boxes.iter().find(|(fragment, _)| fragment.node == node).map(|(_, at)| *at)
}

/// The grids ruled on a page, from the boxes of the page: each with its node and its box, its upright
/// lines from the box's left edge — turned round on a sheet that starts at the right, as they are drawn.
pub fn grids_in(boxes: &[(&Fragment, Rect)], rtl: bool) -> Vec<(NodeId, Rect, Grid)> {
    let mut found = Vec::new();
    for (fragment, at) in boxes {
        let Some(payload) = &fragment.payload else { continue };
        let Some(mut grid) = payload.grid() else { continue };
        if rtl && payload.laid_from_start() {
            let rule = grid.rule;
            for edges in &mut grid.edges {
                for x in edges.iter_mut() {
                    *x = at.width.minus(*x).minus(rule);
                }
                edges.sort_unstable();
            }
        }
        found.push((fragment.node, *at, grid));
    }
    found
}

/// The boxes on the page that cover a node's text between two offsets.
pub fn cover(page: &Page, node: NodeId, from: u64, to: u64) -> Vec<Rect> {
    let mut found = Vec::new();
    for (fragment, at) in boxes(page) {
        if let (true, Some(payload)) = (fragment.node == node, &fragment.payload) {
            payload.cover(at, from, to, &mut found);
        }
    }
    found
}

/// The box on the page of the object that is the character at an offset of a node's text. `None` if
/// that character is no object, or stands on another page.
pub fn object(page: &Page, node: NodeId, offset: u64) -> Option<Rect> {
    if let Some(object) = page.pinned.iter().find(|object| object.node == node && object.offset == offset) {
        return Some(object.rect);
    }
    let mut found = Vec::new();
    for (fragment, at) in boxes(page) {
        if let (true, Some(payload)) = (fragment.node == node, &fragment.payload) {
            payload.objects(at, &mut found);
        }
    }
    found.into_iter().find(|(at, _)| *at == offset).map(|(_, rect)| rect)
}

/// The box a node takes on the page: of the first of its parts there. `None` if it has none on it.
pub fn frame(page: &Page, node: NodeId) -> Option<Rect> {
    boxes(page).into_iter().find(|(fragment, _)| fragment.node == node).map(|(_, at)| at)
}

/// Where a caret goes from a place in a node's text, asked of the node's part on this page. `None` if
/// the node has no text here.
pub fn step(page: &Page, at: Hit, how: Step) -> Option<Stepped> {
    boxes(page)
        .into_iter()
        .filter(|(fragment, _)| fragment.node == at.node)
        .find_map(|(fragment, _)| fragment.payload.as_ref()?.step(at.offset, at.affinity, how))
}

/// The nodes that have text in the page's flow, in the order they are placed.
pub fn text_nodes(page: &Page) -> Vec<NodeId> {
    text_nodes_in(flow(page))
}

/// The nodes that have text anywhere on the page: in its flow, then in what stands outside it.
pub fn text_nodes_all(page: &Page) -> Vec<NodeId> {
    text_nodes_in(boxes(page))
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

/// The columns the text of a page is set in, each with its box, in reading order: none where the
/// page has one column. A page of columns is its root's parts side by side.
fn columns(page: &Page) -> Vec<Rect> {
    let body = &page.body;
    let set = body.payload.is_none()
        && body.children.len() > 1
        && body.children.iter().all(|child| child.fragment.node == body.node && child.block == Au::ZERO);
    if !set {
        return Vec::new();
    }
    let left = if page.sheet.rtl { page.sheet.end } else { page.sheet.start };
    body.children
        .iter()
        .map(|child| {
            let size = child.fragment.size;
            let across = if page.sheet.rtl {
                body.size.inline.minus(child.inline).minus(size.inline)
            } else {
                child.inline
            };
            // A column reaches down the whole page for whoever asks which one a place is in.
            Rect { x: left.plus(across), y: page.sheet.top, width: size.inline, height: body.size.block }
        })
        .collect()
}

/// The column a place across the sheet is in, or the nearest: its number.
fn column_at(columns: &[Rect], x: Au) -> Option<usize> {
    (0..columns.len())
        .min_by_key(|at| columns.get(*at).map_or(i64::MAX, |column| outside(x, column.x, column.width)))
}

/// The lines of one column, and `x` moved from the column it is in to that one.
fn in_column<'a, 'b>(
    all: &'a [Band<'b>],
    columns: &[Rect],
    to: usize,
    x: Au,
) -> Option<(Vec<&'a Band<'b>>, Au)> {
    let target = columns.get(to)?;
    let from = columns.get(column_at(columns, x)?)?;
    let inside = |band: &&Band<'_>| {
        let middle = band.0.x.plus(Au(band.0.width.0.div_euclid(2)));
        outside(middle, target.x, target.width) == 0
    };
    Some((all.iter().filter(inside).collect(), x.minus(from.x).plus(target.x)))
}

/// The place one line down or up from a caret's box, as near to `x` as that line allows. `None` if the
/// page has no line of text on that side.
pub fn line_step(page: &Page, from: Rect, x: Au, down: bool) -> Option<Hit> {
    // Within the part of the page the caret is in: the flow, or the head or the foot.
    let middle = from.y.plus(Au(from.height.0.div_euclid(2)));
    let all = bands(around(page, from.x, middle));
    // On a page of columns the next line is the next of the caret's own column; past its last the
    // first of the column after it, and before its first the last of the column before.
    let set = columns(page);
    let in_flow = set.first().is_some_and(|first| outside(middle, first.y, first.height) == 0);
    if let (true, Some(here)) = (in_flow, column_at(&set, from.x)) {
        let (top, bottom) = (i64::from(from.y.0), i64::from(from.y.plus(from.height).0));
        let side = |line: &Rect| {
            let (y, end) = (i64::from(line.y.0), i64::from(line.y.plus(line.height).0));
            if down { (y >= bottom).then_some(y) } else { (end <= top).then_some(end.saturating_neg()) }
        };
        let (own, _) = in_column(&all, &set, here, x)?;
        let near = own.iter().filter_map(|band| Some((rank(&band.0, x, side(&band.0)?), *band)));
        if let Some((_, band)) = near.min_by_key(|(rank, _)| *rank) {
            return on_band(band, x);
        }
        let next = if down { here.checked_add(1) } else { here.checked_sub(1) }?;
        let (other, moved) = in_column(&all, &set, next, x)?;
        let order = |line: &Rect| {
            let y = i64::from(line.y.0);
            if down { y } else { y.saturating_neg() }
        };
        return on_band(other.into_iter().min_by_key(|band| rank(&band.0, moved, order(&band.0)))?, moved);
    }
    let (top, bottom) = (i64::from(from.y.0), i64::from(from.y.plus(from.height).0));
    let side = |line: &Rect| {
        let (y, end) = (i64::from(line.y.0), i64::from(line.y.plus(line.height).0));
        if down { (y >= bottom).then_some(y) } else { (end <= top).then_some(end.saturating_neg()) }
    };
    let best = all.iter().filter_map(|band| Some((rank(&band.0, x, side(&band.0)?), band)));
    on_band(best.min_by_key(|(rank, _)| *rank)?.1, x)
}

/// The place on the first or the last line of a page, as near to `x` as that line allows.
pub fn line_edge(page: &Page, x: Au, first: bool) -> Option<Hit> {
    let all = bands(flow(page));
    // On a page of columns the first line is the first column's and the last the last column's
    // that has any.
    let set = columns(page);
    if !set.is_empty() {
        let order = |line: &Rect| {
            let y = i64::from(line.y.0);
            if first { y } else { y.saturating_neg() }
        };
        let numbers: Vec<usize> =
            if first { (0..set.len()).collect() } else { (0..set.len()).rev().collect() };
        for to in numbers {
            let (lines, moved) = in_column(&all, &set, to, x)?;
            if let Some(band) = lines.into_iter().min_by_key(|band| rank(&band.0, moved, order(&band.0))) {
                return on_band(band, moved);
            }
        }
        return None;
    }
    let order = |line: &Rect| {
        let y = i64::from(line.y.0);
        if first { y } else { y.saturating_neg() }
    };
    on_band(all.iter().min_by_key(|band| rank(&band.0, x, order(&band.0)))?, x)
}
