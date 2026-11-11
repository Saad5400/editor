//! One node's text in lines, ready to be cut into pages and drawn.

use core::any::Any;
use core::ops::Range;
use std::sync::Arc;

use ed_base::Au;
use ed_display::{Color, GlyphAt, Item, List, Rect};
use ed_layout::{Payload, Prepared};
use ed_text::{Break, Line, Shaped, Span, ends_line, next_line, shape};

use crate::style::{Align, BlockStyle, Leading};

/// How the text up to a byte offset is drawn.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Paint {
    pub(crate) end: usize,
    pub(crate) color: Color,
    pub(crate) underline: bool,
    pub(crate) strike: bool,
    pub(crate) size: Au,
}

impl Paint {
    pub(crate) fn same_look(&self, other: &Self) -> bool {
        Self { end: 0, ..*self } == Self { end: 0, ..*other }
    }
}

/// One line and where it sits in the node's box.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Row {
    pub line: Line,
    /// From the top of the whole node to the top of the line.
    pub top: Au,
    pub height: Au,
    /// From the top of the line down to the baseline.
    pub baseline: Au,
    /// From the left edge of the node's box to the left edge of the line's text. Below zero when white
    /// space at the end of a line hangs out of the box.
    pub x: Au,
}

/// A node's text shaped and broken into lines at one width.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Para {
    pub text: Arc<str>,
    pub shaped: Shaped,
    pub rows: Vec<Row>,
    paints: Vec<Paint>,
    pub height: Au,
}

/// The room indents always leave for text, or the whole box if it is narrower.
const KEPT: Au = Au::points(36);

/// No line is less tall than this, whatever it is asked to be: lines must use up a page.
const LEAST: Au = Au::points(1);

fn half(value: i32) -> i32 {
    value.div_euclid(2)
}

fn scaled(length: Au, hundredths: u32) -> Au {
    let scaled = i64::from(length.0).saturating_mul(i64::from(hundredths)).div_euclid(100);
    Au(i32::try_from(scaled).unwrap_or(i32::MAX))
}

struct Setting<'a> {
    style: &'a BlockStyle,
    inline: Au,
    rtl: bool,
    /// The height of a line no font gives a height to.
    size: Au,
}

impl Setting<'_> {
    /// The room empty before the text of a line, at the edge where lines start. However large the
    /// indents, a line keeps some room inside the box.
    fn lead(&self, first: bool) -> Au {
        let asked =
            self.style.indent_start.plus(if first { self.style.first_line } else { self.style.hanging });
        asked.min(self.inline.minus(KEPT))
    }

    fn room(&self, first: bool) -> Au {
        let most = self.inline.minus(self.lead(first));
        most.minus(self.style.indent_end.min(most.minus(KEPT)))
    }

    fn row(&self, line: Line, solid: Au, first: bool, top: Au) -> Row {
        let slack = self.room(first).minus(solid).0;
        let shift = match self.style.align {
            Align::Start => 0,
            Align::Center => half(slack),
            Align::End => slack,
        };
        let from_start = self.lead(first).0.saturating_add(shift);
        // White space at the end of a line stands past the text, on the side the block's lines end.
        let x = if self.rtl {
            self.inline.0.saturating_sub(from_start).saturating_sub(line.width.0)
        } else {
            from_start
        };
        let (ascent, descent) = (line.ascent, line.descent);
        let ascent = if ascent.plus(descent) == Au::ZERO { self.size } else { ascent };
        let natural = ascent.plus(descent);
        let height = match self.style.leading {
            Leading::Font => natural,
            Leading::Percent(hundredths) => scaled(natural, hundredths),
            Leading::Exact(height) => height,
        };
        let height = height.max(LEAST);
        // Room added to a line, or taken from it, is shared equally above and below the text.
        let baseline = Au(ascent.0.saturating_add(half(height.0.saturating_sub(natural.0))));
        Row { line, top, height, baseline, x: Au(x) }
    }
}

impl Para {
    pub(crate) fn build(
        text: &str,
        spans: &[Span],
        paints: Vec<Paint>,
        style: &BlockStyle,
        inline: Au,
        size: Au,
    ) -> Self {
        let shaped = shape(text, spans, style.base);
        let setting = Setting { style, inline, rtl: shaped.base_level % 2 == 1, size };
        let mut rows: Vec<Row> = Vec::new();
        let (mut start, mut top) = (0usize, Au::ZERO);
        loop {
            let first = rows.is_empty();
            let end = next_line(&shaped, start, setting.room(first));
            let row = setting.row(Line::new(&shaped, start, end.end), end.width, first, top);
            top = top.plus(row.height);
            rows.push(row);
            if end.kind == Break::End || end.end <= start {
                break;
            }
            start = end.end;
        }
        // Text that ends by asking for a new line has that line, empty.
        if text.chars().next_back().is_some_and(ends_line) {
            let all = shaped.clusters.len();
            let row = setting.row(Line::new(&shaped, all, all), Au::ZERO, false, top);
            top = top.plus(row.height);
            rows.push(row);
        }
        Self { text: Arc::from(text), shaped, rows, paints, height: top }
    }

    fn paint_at(&self, byte: usize) -> usize {
        self.paints.partition_point(|paint| paint.end <= byte).min(self.paints.len().saturating_sub(1))
    }

    /// The height of rows `[from, to)`.
    pub fn span(&self, rows: &Range<usize>) -> Au {
        let top = self.rows.get(rows.start).map_or(self.height, |row| row.top);
        let bottom = self.rows.get(rows.end).map_or(self.height, |row| row.top);
        bottom.minus(top)
    }

    /// Draw some of the rows into a box whose top is the top of the first of them.
    pub fn paint(&self, rows: &Range<usize>, at: Rect, list: &mut List) {
        let first_top = self.rows.get(rows.start).map_or(Au::ZERO, |row| row.top);
        for row in self.rows.get(rows.clone()).unwrap_or(&[]) {
            let x = Au(at.x.0.saturating_add(row.x.0));
            let baseline = at.y.plus(row.top.minus(first_top)).plus(row.baseline);
            self.paint_row(row, x, baseline, list);
        }
    }

    fn paint_row(&self, row: &Row, x: Au, baseline: Au, list: &mut List) {
        // Glyphs that follow one another in one font and one look make one item.
        let mut run: Option<(usize, usize, Vec<GlyphAt>)> = None;
        let mut lines: Vec<(usize, Au, Au)> = Vec::new();
        for seen in &row.line.seen {
            let Some(cluster) = self.shaped.clusters.get(seen.cluster) else { continue };
            let paint = self.paint_at(cluster.start);
            match lines.last_mut() {
                Some((look, _, end)) if *look == paint => *end = seen.x.plus(seen.width),
                _ => lines.push((paint, seen.x, seen.x.plus(seen.width))),
            }
            if cluster.tab {
                continue;
            }
            if run.as_ref().is_none_or(|(item, look, _)| (*item, *look) != (cluster.item, paint)) {
                self.flush(run.take(), x, baseline, list);
                run = Some((cluster.item, paint, Vec::new()));
            }
            let glyphs =
                self.shaped.items.get(cluster.item).and_then(|item| item.glyphs.get(cluster.glyphs.clone()));
            let mut pen = seen.x;
            for glyph in glyphs.unwrap_or(&[]) {
                if let Some((_, _, placed)) = &mut run {
                    let at = Au(pen.0.saturating_add(glyph.dx.0));
                    placed.push(GlyphAt { id: glyph.id, x: at, y: Au(glyph.dy.0.saturating_neg()) });
                }
                pen = pen.plus(glyph.advance);
            }
        }
        self.flush(run, x, baseline, list);
        for (paint, from, to) in lines {
            let Some(paint) = self.paints.get(paint) else { continue };
            let thick = Au(paint.size.0.div_euclid(16).max(1));
            let mut rule = |up: i32| {
                let rect = Rect {
                    x: Au(x.0.saturating_add(from.0)),
                    y: Au(baseline.0.saturating_sub(up)),
                    width: to.minus(from),
                    height: thick,
                };
                list.push(Item::Fill { rect, color: paint.color });
            };
            if paint.underline {
                rule(paint.size.0.div_euclid(8).saturating_neg());
            }
            if paint.strike {
                rule(paint.size.0.div_euclid(4).saturating_add(half(thick.0)));
            }
        }
    }

    fn flush(&self, run: Option<(usize, usize, Vec<GlyphAt>)>, x: Au, y: Au, list: &mut List) {
        let Some((item, paint, glyphs)) = run.filter(|(_, _, glyphs)| !glyphs.is_empty()) else {
            return;
        };
        let (Some(item), Some(paint)) = (self.shaped.items.get(item), self.paints.get(paint)) else {
            return;
        };
        if let Some(font) = &item.font {
            list.push(Item::Glyphs {
                font: font.digest(),
                size: item.size,
                color: paint.color,
                x,
                y,
                glyphs,
            });
        }
    }
}

/// What the layout keeps for a node at a width.
#[derive(Debug)]
pub(crate) struct Ready(pub(crate) Arc<Para>);

impl Prepared for Ready {
    fn block_size(&self) -> Au {
        self.0.height
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// The lines of a node that sit on one page.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct TextPiece {
    pub para: Arc<Para>,
    pub rows: Range<usize>,
}

impl Payload for TextPiece {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn paint(&self, at: Rect, list: &mut List) {
        self.para.paint(&self.rows, at, list);
    }
}
