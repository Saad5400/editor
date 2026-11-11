//! The layout of a table: columns of equal width, each row as tall as its tallest cell, ruled.

use core::any::Any;
use std::sync::Arc;

use ed_api::base::{Au, Size};
use ed_api::display::{Color, Item, List, Rect};
use ed_api::layout::{
    Appeal, BlockLayout, Cx, Fragment, Outcome, Paged, Part, Payload, Placed, Prepared, Rest, Rules, Space,
    Token,
};
use ed_api::model::{Body, Node};

use crate::lines;

/// The room between a cell's edge and its text, at the sides and above and below.
pub const PAD: Au = Au::points(5);
pub const PAD_V: Au = Au::points(3);
/// How thick the lines of a table are.
pub const RULE: Au = Au(48);

#[derive(Debug)]
struct Rows {
    /// The height of each row's tallest cell, without the room above and below it.
    heights: Vec<Au>,
    column: Au,
}

fn padded(height: Au) -> Au {
    height.plus(PAD_V).plus(PAD_V)
}

impl Prepared for Rows {
    fn block_size(&self) -> Au {
        self.heights.iter().fold(Au::ZERO, |all, height| all.plus(padded(*height)))
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// The lines of the part of a table on one page: where each row starts, where the last one ends, and
/// the columns.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Ruled {
    /// From the top of the part to the top of each row in it, and last to the bottom of the part.
    pub tops: Vec<Au>,
    pub columns: usize,
    pub column: Au,
}

impl Payload for Ruled {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn paint(&self, at: Rect, list: &mut List) {
        let (Some(first), Some(end)) = (self.tops.first(), self.tops.last()) else {
            return;
        };
        let width = self.column.times(u32::try_from(self.columns).unwrap_or(0));
        for top in &self.tops {
            let rect = Rect { x: at.x, y: at.y.plus(*top), width: width.plus(RULE), height: RULE };
            list.push(Item::Fill { rect, color: Color::BLACK });
        }
        for column in 0..=self.columns {
            let x = at.x.plus(self.column.times(u32::try_from(column).unwrap_or(0)));
            let rect = Rect { x, y: at.y.plus(*first), width: RULE, height: end.minus(*first).plus(RULE) };
            list.push(Item::Fill { rect, color: Color::BLACK });
        }
    }
}

/// Rows of cells in columns of equal width. A row that does not fit on a page is split, each cell on
/// its own.
#[derive(Debug)]
pub struct TableLayout {
    /// The room above and below a table.
    pub space: Au,
}

struct Piece<'a> {
    node: &'a Node,
    inline: Au,
    placed: Vec<Placed>,
    tops: Vec<Au>,
    block: Au,
    continues: bool,
    columns: usize,
    column: Au,
}

impl Piece<'_> {
    fn fragment(mut self, more: bool) -> Arc<Fragment> {
        self.tops.push(self.block);
        let ruled = Ruled { tops: self.tops, columns: self.columns, column: self.column };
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

fn wide(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

impl BlockLayout for TableLayout {
    fn rules(&self, _: &Node) -> Rules {
        Rules { space_before: self.space, space_after: self.space, ..Rules::default() }
    }

    fn prepare(&self, node: &Arc<Node>, inline: Au, cx: &mut Cx<'_>) -> Arc<dyn Prepared> {
        let (rows, cols) = lines(node);
        let column = Au(inline.0.checked_div(i32::try_from(cols.len()).unwrap_or(i32::MAX)).unwrap_or(0));
        let Body::Grid(grid) = node.body() else {
            return Arc::new(Rows { heights: Vec::new(), column });
        };
        let mut heights = Vec::new();
        for row in &rows {
            let mut tallest = Au::ZERO;
            for col in &cols {
                if let Some(cell) = grid.cell(*row, *col) {
                    tallest = tallest.max(cx.measure(cell, column));
                }
            }
            heights.push(tallest);
        }
        Arc::new(Rows { heights, column })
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
        let (rows, cols) = lines(node);
        let first = resume.map_or(0, |token| usize::try_from(token.cursor).unwrap_or(usize::MAX));
        let mut state = resume.map(|token| token.parts.clone()).filter(|parts| parts.len() == cols.len());
        let mut piece = Piece {
            node,
            inline: space.inline,
            placed: Vec::new(),
            tops: Vec::new(),
            block: Au::ZERO,
            continues: resume.is_some(),
            columns: cols.len(),
            column: table.column,
        };
        let offset = |c: usize| table.column.times(wide(c));
        for (r, row) in rows.iter().enumerate().skip(first) {
            let height = padded(table.heights.get(r).copied().unwrap_or(Au::ZERO));
            let parts = state.take();
            let page = space.page.filter(|page| parts.is_some() || height > page.left.minus(piece.block));
            let top = piece.block.plus(PAD_V);
            let Some(page) = page else {
                let whole = Space { inline: table.column, page: None };
                for (c, col) in cols.iter().enumerate() {
                    let cell = grid.cell(*row, *col);
                    if let Some(Outcome::Placed { fragment, .. }) =
                        cell.map(|cell| cx.place(cell, &whole, None))
                    {
                        piece.placed.push(Placed { inline: offset(c), block: top, fragment });
                    }
                }
                piece.tops.push(piece.block);
                piece.block = piece.block.plus(height);
                continue;
            };
            // The row does not fit, or part of it is on an earlier page: every cell goes on by itself.
            let at_start = page.at_start && piece.placed.is_empty();
            let left = page.left.minus(piece.block).minus(PAD_V).minus(PAD_V);
            let within =
                Space { inline: table.column, page: Some(Paged { full: page.full, left, at_start }) };
            let (mut next, mut tallest, mut any, mut appeal) = (Vec::new(), Au::ZERO, false, Appeal::Perfect);
            for (c, col) in cols.iter().enumerate() {
                let part = parts.as_ref().and_then(|parts| parts.get(c)).cloned().unwrap_or(Part::Fresh);
                let (Some(cell), false) = (grid.cell(*row, *col), part == Part::Done) else {
                    next.push(Part::Done);
                    continue;
                };
                let token = if let Part::At(token) = &part { Some(&**token) } else { None };
                match cx.place(cell, &within, token) {
                    Outcome::Placed { fragment, rest } => {
                        any = true;
                        tallest = tallest.max(fragment.size.block);
                        piece.placed.push(Placed { inline: offset(c), block: top, fragment });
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
            piece.tops.push(piece.block);
            piece.block = piece.block.plus(padded(tallest));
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
