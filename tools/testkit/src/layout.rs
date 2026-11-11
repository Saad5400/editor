//! Toy layouts: text measured by a made-up rule, a box that never splits, a table of equal columns.

use core::any::Any;
use std::sync::Arc;

use ed_api::base::Affinity;
use ed_api::display::{Color, Item, List, Rect};
use ed_api::layout::{
    Appeal, Au, BlockLayout, Cx, Fragment, Outcome, Paged, Part, Payload, Placed, Prepared, Rest, Rules,
    Size, Space, Token,
};
use ed_model::{Body, LineId, Node};

/// The made-up width of a character: six to ten points.
pub fn advance(c: char) -> Au {
    Au::points(6).plus(Au(i32::try_from(u32::from(c) % 5).unwrap_or(0).saturating_mul(64)))
}

/// The characters a reader sees in a text node.
pub fn chars_of(node: &Node) -> Vec<char> {
    match node.body() {
        Body::Inline(runs) => {
            runs.iter().filter(|run| run.is_live()).flat_map(|run| run.text().chars()).collect()
        }
        _ => Vec::new(),
    }
}

/// Where each line of a text node ends, counted in characters.
#[derive(Debug)]
pub struct Lines {
    pub ends: Vec<u32>,
    pub height: Au,
}

impl Prepared for Lines {
    fn block_size(&self) -> Au {
        self.height.times(count(self.ends.len()))
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// The lines of a text node that sit on one page.
#[derive(Debug, PartialEq, Eq)]
pub struct LinePiece {
    pub first_line: u32,
    pub lines: u32,
    /// The characters covered, from and to.
    pub chars: (u32, u32),
}

impl Payload for LinePiece {
    fn as_any(&self) -> &dyn Any {
        self
    }

    /// Its box, filled.
    fn paint(&self, at: Rect, list: &mut List) {
        list.push(Item::Fill { rect: at, color: Color(self.first_line) });
    }

    /// The first character of the piece, wherever in its box the point is.
    fn hit(&self, _: Rect, _: Au, _: Au) -> Option<(u64, Affinity)> {
        Some((u64::from(self.chars.0), Affinity::After))
    }

    /// The piece is one line for moving up and down.
    fn lines(&self, at: Rect, lines: &mut Vec<Rect>) {
        lines.push(at);
    }

    /// The whole box, for any character of the piece.
    fn caret(&self, at: Rect, offset: u64, _: Affinity) -> Option<Rect> {
        (u64::from(self.chars.0)..=u64::from(self.chars.1)).contains(&offset).then_some(at)
    }
}

fn count(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

/// Break text into lines: at the last space that fits, or in the middle of a word too long for a line.
pub fn break_lines(chars: &[char], width: Au) -> Vec<u32> {
    let mut ends = Vec::new();
    let (mut start, mut x, mut after_space) = (0usize, Au::ZERO, None::<usize>);
    let mut at = 0usize;
    while let Some(c) = chars.get(at) {
        let wide = advance(*c);
        if x.plus(wide) > width && at > start {
            let end = after_space.filter(|end| *end > start).unwrap_or(at);
            ends.push(count(end));
            (start, x, after_space, at) = (end, Au::ZERO, None, end);
            continue;
        }
        x = x.plus(wide);
        at = at.saturating_add(1);
        if *c == ' ' {
            after_space = Some(at);
        }
    }
    ends.push(count(chars.len()));
    ends
}

type RulesFn = dyn Fn(&Node) -> Rules + Send + Sync;

/// Lines of one height.
pub struct Text {
    pub height: Au,
    pub rules: Box<RulesFn>,
}

impl core::fmt::Debug for Text {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Text").field("height", &self.height).finish_non_exhaustive()
    }
}

impl BlockLayout for Text {
    fn rules(&self, node: &Node) -> Rules {
        (self.rules)(node)
    }

    fn prepare(&self, node: &Arc<Node>, inline: Au, _: &mut Cx<'_>) -> Arc<dyn Prepared> {
        Arc::new(Lines { ends: break_lines(&chars_of(node), inline), height: self.height })
    }

    fn fragment(
        &self,
        node: &Arc<Node>,
        prepared: &dyn Prepared,
        space: &Space,
        resume: Option<&Token>,
        cx: &mut Cx<'_>,
    ) -> Outcome {
        let Some(lines) = prepared.as_any().downcast_ref::<Lines>() else {
            return Outcome::BreakBefore;
        };
        let total = count(lines.ends.len());
        let first = resume.map_or(0, |token| u32::try_from(token.cursor).unwrap_or(total)).min(total);
        let left = total.saturating_sub(first);
        let mut take = left;
        let mut appeal = Appeal::Perfect;
        if let Some(page) = space.page {
            let fit = u32::try_from(page.left.0.checked_div(lines.height.0).unwrap_or(0)).unwrap_or(0);
            if fit < left {
                // Leave enough lines on both sides, or break nowhere inside.
                take = fit.min(left.saturating_sub(cx.policy.widows));
                let too_few = take == 0 || (first == 0 && take < cx.policy.orphans);
                if too_few {
                    if fit == 0 && !page.at_start {
                        return Outcome::BreakBefore;
                    }
                    take = fit.clamp(1, left);
                    appeal = Appeal::ViolatesWidowsOrphans;
                }
            }
        }
        let last = first.saturating_add(take);
        let end_of = |line: u32| match line.checked_sub(1) {
            None => 0,
            Some(before) => lines.ends.get(usize::try_from(before).unwrap_or(0)).copied().unwrap_or(0),
        };
        let piece = LinePiece { first_line: first, lines: take, chars: (end_of(first), end_of(last)) };
        let fragment = Arc::new(Fragment {
            node: node.id(),
            size: Size { inline: space.inline, block: lines.height.times(take) },
            children: Vec::new(),
            payload: Some(Arc::new(piece)),
            continues: first > 0,
            more: last < total,
        });
        let rest = (last < total)
            .then(|| Rest { token: Token::new(node.id(), None, u64::from(last), Vec::new()), appeal });
        Outcome::Placed { fragment, rest }
    }
}

#[derive(Debug)]
struct Fixed(Au);

impl Prepared for Fixed {
    fn block_size(&self) -> Au {
        self.0
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// A box of one height that is never split.
#[derive(Debug)]
pub struct Stamp {
    pub height: Au,
}

impl BlockLayout for Stamp {
    fn prepare(&self, _: &Arc<Node>, _: Au, _: &mut Cx<'_>) -> Arc<dyn Prepared> {
        Arc::new(Fixed(self.height))
    }

    fn fragment(
        &self,
        node: &Arc<Node>,
        prepared: &dyn Prepared,
        space: &Space,
        _: Option<&Token>,
        _: &mut Cx<'_>,
    ) -> Outcome {
        let block = prepared.block_size();
        if space.page.is_some_and(|page| !page.at_start && block > page.left) {
            return Outcome::BreakBefore;
        }
        let fragment = Fragment {
            node: node.id(),
            size: Size { inline: space.inline, block },
            children: Vec::new(),
            payload: None,
            continues: false,
            more: false,
        };
        Outcome::Placed { fragment: Arc::new(fragment), rest: None }
    }
}

#[derive(Debug)]
struct Rows {
    heights: Vec<Au>,
    column: Au,
}

impl Prepared for Rows {
    fn block_size(&self) -> Au {
        self.heights.iter().fold(Au::ZERO, |all, height| all.plus(*height))
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// Rows of cells in columns of equal width. A row that does not fit is split, each cell on its own.
#[derive(Debug)]
pub struct Table {
    pub space: Au,
}

fn lines_of(node: &Node) -> (Vec<LineId>, Vec<LineId>) {
    let Body::Grid(grid) = node.body() else {
        return (Vec::new(), Vec::new());
    };
    let live = |lines: &mut dyn Iterator<Item = &ed_model::Line>| {
        lines.filter(|line| line.is_live()).map(ed_model::Line::id).collect::<Vec<_>>()
    };
    (live(&mut grid.rows()), live(&mut grid.cols()))
}

struct Piece<'a> {
    node: &'a Node,
    inline: Au,
    placed: Vec<Placed>,
    block: Au,
    continues: bool,
}

impl Piece<'_> {
    fn fragment(self, more: bool) -> Arc<Fragment> {
        Arc::new(Fragment {
            node: self.node.id(),
            size: Size { inline: self.inline, block: self.block },
            children: self.placed,
            payload: None,
            continues: self.continues,
            more,
        })
    }
}

impl BlockLayout for Table {
    fn rules(&self, _: &Node) -> Rules {
        Rules { space_before: self.space, space_after: self.space, ..Rules::default() }
    }

    fn prepare(&self, node: &Arc<Node>, inline: Au, cx: &mut Cx<'_>) -> Arc<dyn Prepared> {
        let (rows, cols) = lines_of(node);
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
        let (rows, cols) = lines_of(node);
        let first = resume.map_or(0, |token| usize::try_from(token.cursor).unwrap_or(usize::MAX));
        let mut state = resume.map(|token| token.parts.clone()).filter(|parts| parts.len() == cols.len());
        let mut piece = Piece {
            node,
            inline: space.inline,
            placed: Vec::new(),
            block: Au::ZERO,
            continues: resume.is_some(),
        };
        let offset = |c: usize| table.column.times(count(c));
        for (r, row) in rows.iter().enumerate().skip(first) {
            let height = table.heights.get(r).copied().unwrap_or(Au::ZERO);
            let parts = state.take();
            let page = space.page.filter(|page| parts.is_some() || height > page.left.minus(piece.block));
            let Some(page) = page else {
                let whole = Space { inline: table.column, page: None };
                for (c, col) in cols.iter().enumerate() {
                    let cell = grid.cell(*row, *col);
                    if let Some(Outcome::Placed { fragment, .. }) =
                        cell.map(|cell| cx.place(cell, &whole, None))
                    {
                        piece.placed.push(Placed { inline: offset(c), block: piece.block, fragment });
                    }
                }
                piece.block = piece.block.plus(height);
                continue;
            };
            // The row does not fit, or part of it is on an earlier page: every cell goes on by itself.
            let at_start = page.at_start && piece.placed.is_empty();
            let left = page.left.minus(piece.block);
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
                        piece.placed.push(Placed { inline: offset(c), block: piece.block, fragment });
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
            piece.block = piece.block.plus(tallest);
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
