//! The layout of a table: columns as wide as their cells say or sharing the room that is left, cells
//! that lie over several columns, each row as tall as its tallest cell, ruled.

use core::any::Any;
use std::collections::BTreeMap;
use std::sync::Arc;

use ed_api::base::{Au, Size};
use ed_api::display::{Color, Item, List, Rect};
use ed_api::layout::{
    Appeal, BlockLayout, Cx, Fragment, Grid, Outcome, Paged, Part, Payload, Placed, Prepared, Rest, Rules,
    Space, Token,
};
use ed_api::model::{Body, LineId, Node};

use crate::{Slot, Upright, align_of, fill_of, height_of, lines, shape, widths};

/// The room between a cell's edge and its text, at the sides and above and below.
pub const PAD: Au = Au::points(5);
pub const PAD_V: Au = Au::points(3);
/// How thick the lines of a table are.
pub const RULE: Au = Au(48);

#[derive(Debug)]
struct Rows {
    display: Vec<crate::DisplayRow>,
    gutter: Au,
    /// The height of each row, without the room above and below its cells.
    heights: Vec<Au>,
    /// How wide each column is.
    widths: Vec<Au>,
    /// What stands at each row and column: a cell, or the cell that lies over the place.
    shape: Vec<Vec<Slot>>,
    /// The room above and below what a cell holds.
    pad: Au,
    /// A row stays on one page where a page can hold it.
    whole: bool,
    /// Its first column stands at the other side than its page's text starts at.
    flipped: bool,
}

impl Rows {
    fn column(&self, row: usize, col: LineId) -> LineId {
        self.display.get(row).and_then(|r| r.only).unwrap_or(col)
    }

    /// From the table's edge to where column `c` starts; for the count of columns, the table's width.
    fn offset(&self, c: usize) -> Au {
        self.widths.iter().take(c).fold(Au::ZERO, |all, width| all.plus(*width))
    }

    /// From the table's edge to where a cell stands that starts at column `c` and lies over `span`
    /// columns: counted from the other edge in a table that starts at the other side.
    fn start(&self, c: usize, span: usize) -> Au {
        if self.flipped {
            self.offset(self.widths.len()).minus(self.offset(c.saturating_add(span)))
        } else {
            self.offset(c)
        }
    }

    /// The width of a cell that starts at column `c` and lies over `span` columns.
    fn across(&self, c: usize, span: usize) -> Au {
        self.widths.iter().skip(c).take(span).fold(Au::ZERO, |all, width| all.plus(*width))
    }

    fn content(&self, slot: Slot) -> (Au, Au) {
        let x = self.start(slot.col, slot.cols);
        let width = self.across(slot.col, slot.cols);
        let pad = self.gutter.min(Au(width.0.div_euclid(3)));
        let left = if x == Au::ZERO { Au::ZERO } else { pad };
        let right = if x.plus(width) >= self.offset(self.widths.len()) { Au::ZERO } else { pad };
        (x.plus(left), width.minus(left).minus(right))
    }

    fn slot(&self, r: usize, c: usize) -> Option<Slot> {
        self.shape.get(r).and_then(|row| row.get(c)).copied()
    }

    /// The cell that starts at a row and column, if one does.
    fn starts(&self, r: usize, c: usize) -> Option<Slot> {
        self.slot(r, c).filter(|slot| (slot.row, slot.col) == (r, c))
    }

    /// The height of `count` rows from row `r` on, with the room above and below each.
    fn down(&self, r: usize, count: usize) -> Au {
        self.heights
            .iter()
            .skip(r)
            .take(count)
            .fold(Au::ZERO, |all, height| all.plus(padded(*height, self.pad)))
    }

    /// What becomes of row `r` where `room` is left of a page of `full`. Rows that a cell lies over stay
    /// on one page when they fit on one: a row that fits, with rows after it that a cell of it reaches
    /// into and that do not, starts the next page. Rows that no page holds together are set as they
    /// come, the first of them cell by cell, so that the cell over them goes on over the pages.
    fn fit(&self, r: usize, room: Au, full: Au) -> Fit {
        let reach = (0..self.widths.len()).filter_map(|c| self.starts(r, c)).map(|slot| slot.rows).max();
        let together = self.down(r, reach.unwrap_or(1));
        if reach.is_none() {
            // A row in which no cell starts has nothing to split or to move.
            Fit::Whole
        } else if self.whole && self.down(r, 1) > room && together <= full {
            Fit::Next
        } else if self.down(r, 1) > room || together > full {
            Fit::Split
        } else if together > room {
            Fit::Next
        } else {
            Fit::Whole
        }
    }

    /// Where the upright lines of a row stand: where each cell that is in the row starts, and at the
    /// table's end.
    fn edges(&self, r: usize) -> Vec<Au> {
        let starts = |c: usize| self.slot(r, c).filter(|slot| slot.col == c);
        let mut edges: Vec<Au> =
            (0..self.widths.len()).filter_map(starts).map(|slot| self.start(slot.col, slot.cols)).collect();
        edges.push(self.offset(self.widths.len()));
        edges.sort_unstable();
        edges
    }

    /// The stretches of the line above a row: over the cells that start in the row, not through a cell
    /// that comes down from a row above.
    fn above(&self, r: usize) -> Vec<(Au, Au)> {
        let mut stretches: Vec<(Au, Au)> = Vec::new();
        for c in 0..self.widths.len() {
            if self.slot(r, c).is_none_or(|slot| slot.row != r) {
                continue;
            }
            let from = self.start(c, 1);
            stretches.push((from, from.plus(self.across(c, 1))));
        }
        // Side by side they are one stretch, from whichever side the columns are counted.
        stretches.sort_unstable();
        let mut joined: Vec<(Au, Au)> = Vec::new();
        for (from, to) in stretches {
            match joined.last_mut() {
                Some(last) if last.1 == from => last.1 = to,
                _ => joined.push((from, to)),
            }
        }
        joined
    }
}

/// What becomes of a row on a page.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Fit {
    /// It is set whole.
    Whole,
    /// It starts the next page.
    Next,
    /// Each of its cells is set as far as it fits.
    Split,
}

fn padded(height: Au, pad: Au) -> Au {
    height.plus(pad).plus(pad)
}

impl Prepared for Rows {
    fn block_size(&self) -> Au {
        self.heights.iter().fold(Au::ZERO, |all, height| all.plus(padded(*height, self.pad)))
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// Two parts are drawn alike when their lines and colours are, and they show the same cells again at
/// the same places.
impl PartialEq for Ruled {
    fn eq(&self, other: &Self) -> bool {
        let shown = |ruled: &Self| -> Vec<_> {
            ruled
                .echo
                .iter()
                .map(|echo| (echo.inline, echo.block, echo.fragment.node, echo.fragment.size))
                .collect()
        };
        (&self.tops, &self.rows, &self.across, &self.edges, self.lines, self.color, &self.shades)
            == (
                &other.tops,
                &other.rows,
                &other.across,
                &other.edges,
                other.lines,
                other.color,
                &other.shades,
            )
            && shown(self) == shown(other)
    }
}

impl Eq for Ruled {}

/// The lines of the part of a table on one page.
#[derive(Clone, Debug)]
pub struct Ruled {
    /// From the top of the part to the top of each row in it, and last to the bottom of the part.
    pub tops: Vec<Au>,
    /// The number of each row of the part in its table.
    pub rows: Vec<usize>,
    /// For each of those, the stretches of the line across, from the table's edge.
    pub across: Vec<Vec<(Au, Au)>>,
    /// For each row of the part, where its upright lines stand, from the table's edge.
    pub edges: Vec<Vec<Au>>,
    /// Which of the lines are drawn, and in what colour.
    pub lines: Lines,
    pub color: Color,
    /// The cells that have a colour behind them.
    pub shades: Vec<Shade>,
    /// The cells of the rows at the table's head, shown again at the top of a part on a later page.
    pub echo: Vec<Placed>,
}

/// A colour behind a cell, or behind the part of it on one page: from the part's corner.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Shade {
    pub x: Au,
    pub y: Au,
    pub width: Au,
    pub height: Au,
    pub color: Color,
}

/// Which lines a table is drawn with.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Lines {
    #[default]
    All,
    /// Only the lines down between its columns: text set side by side with a line between.
    Between,
    None,
}

impl Payload for Ruled {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn laid_from_start(&self) -> bool {
        true
    }

    fn echoes(&self) -> &[Placed] {
        &self.echo
    }

    fn grid(&self) -> Option<Grid> {
        Some(Grid { tops: self.tops.clone(), rows: self.rows.clone(), edges: self.edges.clone(), rule: RULE })
    }

    fn paint(&self, at: Rect, list: &mut List) {
        for shade in &self.shades {
            let rect = Rect {
                x: at.x.plus(shade.x),
                y: at.y.plus(shade.y),
                width: shade.width,
                height: shade.height,
            };
            list.push(Item::Fill { rect, color: shade.color });
        }
        if self.lines == Lines::None {
            return;
        }
        let across = if self.lines == Lines::All { &self.across[..] } else { &[] };
        for (top, stretches) in self.tops.iter().zip(across) {
            for (from, to) in stretches {
                let rect = Rect {
                    x: at.x.plus(*from),
                    y: at.y.plus(*top),
                    width: to.minus(*from).plus(RULE),
                    height: RULE,
                };
                list.push(Item::Fill { rect, color: self.color });
            }
        }
        // An upright line that goes on through the next row is one line, not two.
        let mut open: BTreeMap<Au, (Au, Au)> = BTreeMap::new();
        let mut done: Vec<(Au, Au, Au)> = Vec::new();
        for (row, edges) in self.edges.iter().enumerate() {
            let (Some(top), Some(bottom)) = (self.tops.get(row), self.tops.get(row.saturating_add(1))) else {
                break;
            };
            let ended: Vec<Au> = open.keys().filter(|x| !edges.contains(x)).copied().collect();
            for x in ended {
                if let Some((from, to)) = open.remove(&x) {
                    done.push((x, from, to));
                }
            }
            // Without the lines around the table, the first and the last line down are not drawn.
            let around = usize::from(self.lines != Lines::All);
            let drawn = edges.iter().skip(around).take(edges.len().saturating_sub(around.saturating_mul(2)));
            for x in drawn {
                open.entry(*x).and_modify(|(_, to)| *to = *bottom).or_insert((*top, *bottom));
            }
        }
        done.extend(open.into_iter().map(|(x, (from, to))| (x, from, to)));
        for (x, from, to) in done {
            let rect =
                Rect { x: at.x.plus(x), y: at.y.plus(from), width: RULE, height: to.minus(from).plus(RULE) };
            list.push(Item::Fill { rect, color: self.color });
        }
    }
}

/// Rows of cells in columns. A row that does not fit on a page is split, each cell on its own.
#[derive(Debug)]
pub struct TableLayout {
    /// The room above and below a table.
    pub space: Au,
    /// The colour of the lines of a table that says none.
    pub lines: Color,
}

struct Piece<'a> {
    node: &'a Node,
    inline: Au,
    placed: Vec<Placed>,
    tops: Vec<Au>,
    rows: Vec<usize>,
    across: Vec<Vec<(Au, Au)>>,
    edges: Vec<Vec<Au>>,
    block: Au,
    continues: bool,
    width: Au,
    lines: Lines,
    color: Color,
    shades: Vec<Shade>,
    echo: Vec<Placed>,
}

impl<'a> Piece<'a> {
    /// The part of a table on one page, with nothing in it yet: `width` across, in a room of `inline`.
    fn start(node: &'a Node, inline: Au, continues: bool, (width, lines): (Au, Color)) -> Self {
        Piece {
            node,
            inline,
            placed: Vec::new(),
            tops: Vec::new(),
            rows: Vec::new(),
            across: Vec::new(),
            edges: Vec::new(),
            block: Au::ZERO,
            continues,
            width,
            lines: crate::lines_of(node),
            color: crate::line_color(node, lines),
            shades: Vec::new(),
            echo: Vec::new(),
        }
    }

    /// A row starts here: the line above it, whole above the first row of a part, and its upright lines.
    fn rule(&mut self, table: &Rows, r: usize) {
        let whole = vec![(Au::ZERO, self.width)];
        self.across.push(if self.tops.is_empty() { whole } else { table.above(r) });
        self.tops.push(self.block);
        self.rows.push(table.display.get(r).map_or(r, |row| row.source));
        self.edges.push(table.edges(r));
    }

    /// Set a cell whole at the top of the row that starts where the part ends now: as far down in its
    /// room as it says it stands, with its colour behind it.
    fn whole(&mut self, table: &Rows, cell: &Arc<Node>, slot: Slot, cx: &mut Cx<'_>) {
        let (x, inline) = table.content(slot);
        let space = Space { inline, page: None };
        let Outcome::Placed { fragment, .. } = cx.place(cell, &space, None) else {
            return;
        };
        let room = table.down(slot.row, slot.rows);
        let free = room.minus(table.pad.times(2)).minus(fragment.size.block);
        let drop = match align_of(cell) {
            Upright::Top => Au::ZERO,
            Upright::Middle => Au(free.0.div_euclid(2)),
            Upright::Bottom => free,
        };
        self.shade(cell, x, space.inline, room);
        self.placed.push(Placed { inline: x, block: self.block.plus(table.pad).plus(drop), fragment });
    }

    /// On a later page the rows at the table's head are shown again first: where the table says it
    /// has such rows, the part starts after them, they hold no cell that reaches past them, and they
    /// leave most of the page to the rows that follow. They are seen, not clicked: their text is on
    /// the page the table starts on.
    fn again(
        &mut self,
        table: &Rows,
        grid: &ed_api::model::GridBody,
        (rows, cols): (&[ed_api::model::LineId], &[ed_api::model::LineId]),
        first: usize,
        full: Option<Au>,
        cx: &mut Cx<'_>,
    ) {
        let head = crate::header_of(self.node).min(rows.len());
        let within = (0..head).all(|r| {
            (0..cols.len())
                .all(|c| table.slot(r, c).is_none_or(|slot| slot.row.saturating_add(slot.rows) <= head))
        });
        let short = full.is_none_or(|full| table.down(0, head).0 <= full.0.div_euclid(3));
        if head == 0 || first < head || !within || !short {
            return;
        }
        for (r, row) in rows.iter().enumerate().take(head) {
            let before = self.placed.len();
            for (c, col) in cols.iter().enumerate() {
                if let (Some(slot), Some(cell)) = (table.starts(r, c), grid.cell(*row, table.column(r, *col)))
                {
                    self.whole(table, cell, slot, cx);
                }
            }
            let shown = self.placed.split_off(before);
            self.echo.extend(shown);
            self.rule(table, r);
            self.block =
                self.block.plus(padded(table.heights.get(r).copied().unwrap_or(Au::ZERO), table.pad));
        }
    }

    /// The colour a cell says, behind it: from where the part ends now, `height` down.
    fn shade(&mut self, cell: &Node, x: Au, width: Au, height: Au) {
        if let Some(color) = fill_of(cell) {
            self.shades.push(Shade { x, y: self.block, width, height, color });
        }
    }

    /// End the part before row `r`, which starts the next page.
    fn stop_before(self, r: usize) -> Outcome {
        if self.placed.is_empty() {
            return Outcome::BreakBefore;
        }
        let token = Token::new(self.node.id(), None, u64::try_from(r).unwrap_or(u64::MAX), Vec::new());
        Outcome::Placed { fragment: self.fragment(true), rest: Some(Rest { token, appeal: Appeal::Perfect }) }
    }

    fn fragment(mut self, more: bool) -> Arc<Fragment> {
        self.tops.push(self.block);
        self.across.push(vec![(Au::ZERO, self.width)]);
        let ruled = Ruled {
            tops: self.tops,
            rows: self.rows,
            across: self.across,
            edges: self.edges,
            lines: self.lines,
            color: self.color,
            shades: self.shades,
            echo: self.echo,
        };
        Arc::new(Fragment {
            node: self.node.id(),
            size: Size { inline: self.inline, block: self.block },
            children: self.placed,
            payload: Some(Arc::new(ruled)),
            continues: self.continues,
            more,
        })
    }
}

impl BlockLayout for TableLayout {
    fn rules(&self, node: &Node) -> Rules {
        // A table that says the room above or below it has that; another has the usual.
        let said = |name: &str| crate::length_of(node, name).unwrap_or(self.space);
        Rules {
            space_before: said(crate::SPACE_BEFORE),
            space_after: said(crate::SPACE_AFTER),
            ..Rules::default()
        }
    }

    fn prepare(&self, node: &Arc<Node>, inline: Au, cx: &mut Cx<'_>) -> Arc<dyn Prepared> {
        let (rows, cols) = lines(node);
        let display = crate::display_rows(node, &rows, &cols);
        let mut slots = shape(node, &rows, &cols);
        if display.iter().any(|row| row.only.is_some()) {
            slots = display
                .iter()
                .enumerate()
                .map(|(row, item)| {
                    if item.only.is_some() {
                        vec![Slot { row, col: 0, rows: 1, cols: cols.len() }; cols.len()]
                    } else {
                        (0..cols.len()).map(|col| Slot { row, col, rows: 1, cols: 1 }).collect()
                    }
                })
                .collect();
        }
        let mut table = Rows {
            heights: vec![Au::ZERO; display.len()],
            widths: widths(node, &rows, &cols, inline),
            display,
            gutter: crate::gutter(node),
            shape: slots,
            pad: crate::pad_of(node),
            whole: crate::whole_of(node),
            flipped: crate::flipped(node),
        };
        let Body::Grid(grid) = node.body() else {
            return Arc::new(table);
        };
        let rows: Vec<_> = table.display.iter().map(|row| row.line).collect();
        // How tall each cell is, and how many rows it lies over.
        let mut tall: Vec<(usize, usize, Au)> = Vec::new();
        for (r, row) in rows.iter().enumerate() {
            for (c, col) in cols.iter().enumerate() {
                if let (Some(slot), Some(cell)) = (table.starts(r, c), grid.cell(*row, table.column(r, *col)))
                {
                    tall.push((r, slot.rows, cx.measure(cell, table.content(slot).1)));
                }
            }
        }
        // A row is as tall as the tallest cell that lies in it alone; a cell that lies over several
        // rows makes the last of them taller if they are not tall enough together.
        for (r, _, height) in tall.iter().filter(|(_, rows, _)| *rows == 1) {
            if let Some(row) = table.heights.get_mut(*r) {
                *row = (*row).max(*height);
            }
        }
        // No row is shorter than the tallest height its cells say.
        for (r, row) in rows.iter().enumerate() {
            let said = cols
                .iter()
                .filter_map(|col| grid.cell(*row, table.column(r, *col)).and_then(|cell| height_of(cell)))
                .max();
            if let (Some(said), Some(height)) = (said, table.heights.get_mut(r)) {
                *height = (*height).max(said.minus(table.pad.times(2)));
            }
        }
        for (r, over, height) in tall.iter().filter(|(_, rows, _)| *rows > 1) {
            let short = padded(*height, table.pad).minus(table.down(*r, *over));
            if let Some(last) = table.heights.get_mut(r.saturating_add(*over).saturating_sub(1)) {
                *last = last.plus(short);
            }
        }
        Arc::new(table)
    }

    fn fragment(
        &self,
        node: &Arc<Node>,
        prepared: &dyn Prepared,
        space: &Space,
        resume: Option<&Token>,
        cx: &mut Cx<'_>,
    ) -> Outcome {
        let (Some(table), Body::Grid(grid)) = (prepared.as_any().downcast_ref::<Rows>(), node.body()) else {
            return Outcome::BreakBefore;
        };
        let (_, cols) = lines(node);
        let rows: Vec<_> = table.display.iter().map(|row| row.line).collect();
        let first = resume.map_or(0, |token| usize::try_from(token.cursor).unwrap_or(usize::MAX));
        let mut state = resume.map(|token| token.parts.clone()).filter(|parts| parts.len() == cols.len());
        let mut piece =
            Piece::start(node, space.inline, resume.is_some(), (table.offset(cols.len()), self.lines));
        piece.again(table, grid, (&rows, &cols), first, space.page.map(|page| page.full), cx);
        // The rows shown again take their room of every page the table goes on to.
        let shown_again = piece.block;
        for (r, row) in rows.iter().enumerate().skip(first) {
            // A row in which no cell starts takes no more room than there is: what it stands for was
            // set with the cell that lies over it.
            let own = (0..cols.len()).any(|c| table.starts(r, c).is_some());
            let most = space.page.filter(|_| !own).map_or(Au::MAX, |page| page.left.minus(piece.block));
            let height = padded(table.heights.get(r).copied().unwrap_or(Au::ZERO), table.pad).min(most);
            let parts = state.take();
            let fit = |page: &Paged| table.fit(r, page.left.minus(piece.block), page.full.minus(shown_again));
            let first_here = piece.placed.is_empty();
            let next =
                |page: &Paged| parts.is_none() && fit(page) == Fit::Next && !(page.at_start && first_here);
            if space.page.is_some_and(|page| next(&page)) {
                return piece.stop_before(r);
            }
            let page = space.page.filter(|page| parts.is_some() || fit(page) == Fit::Split);
            let top = piece.block.plus(table.pad);
            let Some(page) = page else {
                for (c, col) in cols.iter().enumerate() {
                    if let (Some(slot), Some(cell)) =
                        (table.starts(r, c), grid.cell(*row, table.column(r, *col)))
                    {
                        piece.whole(table, cell, slot, cx);
                    }
                }
                piece.rule(table, r);
                piece.block = piece.block.plus(height);
                continue;
            };
            // The row does not fit, or part of it is on an earlier page: every cell goes on by itself.
            let at_start = page.at_start && piece.placed.is_empty();
            let left = page.left.minus(piece.block).minus(table.pad).minus(table.pad);
            let paged = Paged { full: page.full, left, at_start };
            let (mut next, mut tallest, mut any, mut appeal) = (Vec::new(), Au::ZERO, false, Appeal::Perfect);
            let mut shaded: Vec<(&Arc<Node>, Au, Au)> = Vec::new();
            for (c, col) in cols.iter().enumerate() {
                let part = parts.as_ref().and_then(|parts| parts.get(c)).cloned().unwrap_or(Part::Fresh);
                let (Some(slot), Some(cell), false) =
                    (table.starts(r, c), grid.cell(*row, table.column(r, *col)), part == Part::Done)
                else {
                    next.push(Part::Done);
                    continue;
                };
                let token = if let Part::At(token) = &part { Some(&**token) } else { None };
                let (x, inline) = table.content(slot);
                let within = Space { inline, page: Some(paged) };
                match cx.place(cell, &within, token) {
                    Outcome::Placed { fragment, rest } => {
                        any = true;
                        shaded.push((cell, x, within.inline));
                        tallest = tallest.max(fragment.size.block);
                        piece.placed.push(Placed { inline: x, block: top, fragment });
                        next.push(rest.map_or(Part::Done, |rest| {
                            appeal = appeal.min(rest.appeal);
                            Part::At(rest.token)
                        }));
                    }
                    Outcome::BreakBefore => next.push(Part::Fresh),
                }
            }
            let row_number = u64::try_from(r).unwrap_or(u64::MAX);
            if !any {
                if piece.placed.is_empty() {
                    return Outcome::BreakBefore;
                }
                let token = Token::new(node.id(), None, row_number, Vec::new());
                return Outcome::Placed {
                    fragment: piece.fragment(true),
                    rest: Some(Rest { token, appeal: Appeal::Perfect }),
                };
            }
            piece.rule(table, r);
            for (cell, x, width) in shaded {
                piece.shade(cell, x, width, padded(tallest, table.pad));
            }
            piece.block = piece.block.plus(padded(tallest, table.pad));
            if next.iter().any(|part| *part != Part::Done) {
                let token = Token::new(node.id(), None, row_number, next);
                return Outcome::Placed {
                    fragment: piece.fragment(true),
                    rest: Some(Rest { token, appeal }),
                };
            }
        }
        Outcome::Placed { fragment: piece.fragment(false), rest: None }
    }
}
