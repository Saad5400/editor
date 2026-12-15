//! One node's text in lines, ready to be cut into pages and drawn.

use core::any::Any;
use core::ops::Range;
use std::sync::Arc;

use ed_base::{Affinity, Au};
use ed_display::{Color, GlyphAt, Item, List, Rect};
use ed_layout::{Payload, Prepared, Step, Stepped};
use ed_text::{Break, Line, Shaped, Span, ends_line, next_line, shape, word_starts};

use crate::style::{Align, BlockStyle, Leading};

/// How the text up to a byte offset is drawn.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Paint {
    pub(crate) end: usize,
    pub(crate) color: Color,
    pub(crate) underline: bool,
    pub(crate) strike: bool,
    pub(crate) highlight: Option<Color>,
    pub(crate) target: Option<u32>,
    pub(crate) size: Au,
    /// How far above the baseline its glyphs stand.
    pub(crate) rise: Au,
    /// What each character of the stretch stands for, as it is drawn.
    pub(crate) object: Option<Drawn>,
}

/// An object as it is drawn.
#[allow(clippy::struct_excessive_bools, reason = "separate facts about where an object stands")]
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Drawn {
    pub(crate) what: What,
    pub(crate) width: Au,
    pub(crate) height: Au,
    /// Where it floats, from the corner of its block, if it does.
    pub(crate) float: Option<(Au, Au)>,
    pub(crate) page_relative: bool,
    pub(crate) sheet_index: Option<usize>,
    /// Floating, it takes room from the lines of its block.
    pub(crate) wrap: bool,
    /// And has none of them beside it.
    pub(crate) clear: bool,
    /// Floating, it is drawn under the page's text.
    pub(crate) behind: bool,
    /// Centred on its line: how far it reaches below the baseline. Nothing for one that stands on it.
    pub(crate) under: Au,
}

/// Room in a block that its lines keep out of: what floats there and asks the text to go round
/// it. Counted across from the edge the block's lines start at, and down from the block's top.
#[derive(Clone, Copy, Debug)]
struct Hole {
    from: Au,
    to: Au,
    top: Au,
    bottom: Au,
    clear: bool,
}

/// The room left between a hole and the text beside it.
const BESIDE: Au = Au::points(8);

#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) enum What {
    Picture(Arc<str>),
    Boxed {
        text: Arc<Para>,
        fill: Color,
        descent: Option<Au>,
    },
    /// A square to tick: its outline, and filled inside where it is ticked.
    Tick(bool),
}

/// The colour a square to tick is drawn in.
const TICK: Color = Color(0x4950_57FF);

impl Paint {
    pub(crate) fn same_look(&self, other: &Self) -> bool {
        Self { end: 0, ..self.clone() } == Self { end: 0, ..other.clone() }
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
    /// How wide the box is that the lines were set in.
    pub inline: Au,
    /// Stretches of `text`, in order, that each stand for one character of the node's text: the
    /// words of an object that flow with the line. No caret stands inside one.
    stood: Vec<(usize, usize)>,
    /// Where the text that stands for the node's ends; after it, on lines of their own, objects
    /// that float on the printed page, set to be read: the byte each line starts at and the place
    /// of its character in the node's text.
    own: usize,
    floated: Vec<(usize, u64)>,
    /// The block's lines start at the right.
    pub rtl: bool,
    /// The room left empty before the text of the first line, from the edge where lines start.
    pub lead: Au,
    /// A line of this colour is drawn across the block, through the middle of its first line.
    pub ruled: Option<Color>,
    /// A line of this colour is drawn down the block, this far from the edge its lines start at.
    pub barred: Option<(Color, Au)>,
    /// A colour behind the whole block, and lines along its edges.
    pub fill: Option<Color>,
    pub edges: Option<(Color, u8)>,
}

/// How thick the line across a ruled block is.
pub const RULE: Au = Au(48);
/// A dot of those that lead over a tab, and how far one stands from the next.
const DOT: Au = Au(48);
const DOT_STEP: Au = Au(192);
/// How thick the line down a block is.
pub const BAR: Au = Au(128);

/// The room between a label and the text it stands beside.
pub const LABEL_GAP: Au = Au::points(6);

/// The room indents always leave for text, or the whole box if it is narrower.
pub const KEPT: Au = Au::points(36);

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

    /// What the holes take from a line that would stand from `top` down for `tall`: how much at
    /// the edge lines start at and how much at the other. Where what is left is too narrow for
    /// text, the height under which the line must stand instead.
    fn beside(&self, holes: &[Hole], top: Au, tall: Au, first: bool) -> Result<(Au, Au), Au> {
        let (lead, room) = (self.lead(first), self.room(first));
        let ends = lead.plus(room);
        let (mut at_start, mut at_end, mut under) = (Au::ZERO, Au::ZERO, top);
        let mut clear = false;
        for hole in holes.iter().filter(|hole| hole.top < top.plus(tall) && hole.bottom > top) {
            clear |= hole.clear;
            // A hole takes the side its middle is nearer to.
            let middle = hole.from.0.saturating_add(hole.to.0).div_euclid(2);
            if middle < self.inline.0.div_euclid(2) {
                at_start = at_start.max(hole.to.plus(BESIDE).minus(lead));
            } else {
                at_end = at_end.max(ends.minus(hole.from.minus(BESIDE)));
            }
            under = under.max(hole.bottom);
        }
        let (at_start, at_end) = (at_start.max(Au::ZERO), at_end.max(Au::ZERO));
        if (clear || room.minus(at_start).minus(at_end) < KEPT.min(room)) && under > top {
            return Err(under);
        }
        Ok((at_start, at_end))
    }

    /// `filled`: the line ends because the text went on, not because the text or the paragraph ended.
    /// `aside`: the room holes take from the line at the edge lines start at and at the other.
    fn row(
        &self,
        shaped: &Shaped,
        mut line: Line,
        solid: Au,
        (first, filled): (bool, bool),
        top: Au,
        aside: (Au, Au),
    ) -> Row {
        let room = self.room(first).minus(aside.0).minus(aside.1);
        let slack = room.minus(solid).0;
        let shift = match self.style.align {
            Align::Start => 0,
            Align::Center => half(slack),
            Align::End => slack,
            Align::Justify => {
                if filled {
                    line.justify(shaped, room);
                }
                0
            }
        };
        let from_start = self.lead(first).0.saturating_add(aside.0.0).saturating_add(shift);
        // White space at the end of a line stands past the text, on the side the block's lines end.
        let x = if self.rtl {
            self.inline.0.saturating_sub(from_start).saturating_sub(line.width.0)
        } else {
            from_start
        };
        let (ascent, descent) = (line.ascent, line.descent);
        let ascent = if ascent.plus(descent) == Au::ZERO { self.size } else { ascent };
        let natural = ascent.plus(descent);
        let asked = match self.style.leading {
            Leading::Font => natural,
            Leading::Percent(hundredths) => scaled(natural, hundredths),
            Leading::Exact(height) => height,
            Leading::OfSize(thousandths) => {
                let asked = i64::from(line.size.0).saturating_mul(i64::from(thousandths)).div_euclid(1000);
                Au(i32::try_from(asked).unwrap_or(i32::MAX)).max(line.tall)
            }
        };
        let height = asked.max(LEAST).max(self.style.least);
        let raised = height.minus(asked);
        let baseline = match self.style.leading {
            // A share's room is under the text, a least height's above it, as Word's lines are set.
            Leading::Font | Leading::Percent(_) => ascent.plus(raised),
            // Four fifths of an exact line are above its baseline, as LibreOffice sets Word's.
            Leading::Exact(_) => {
                Au(i32::try_from(i64::from(asked.0).saturating_mul(4).div_euclid(5)).unwrap_or(0))
                    .plus(raised)
            }
            // As a web page sets a line: half the room above the text, half below.
            Leading::OfSize(_) => Au(ascent.0.saturating_add(half(height.0.saturating_sub(natural.0)))),
        };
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
        outside: &[ed_layout::Kept],
    ) -> Self {
        let mut shaped = shape(text, spans, style.base);
        let setting = Setting { style, inline, rtl: shaped.base_level % 2 == 1, size };
        shaped.tabs = style.tabs;
        shaped.leads = (setting.lead(true), setting.lead(false));
        // What floats from the block and asks its text to go round it.
        let own =
            paints.iter().filter_map(|paint| paint.object.as_ref()).filter(|drawn| drawn.wrap).filter_map(
                |drawn| {
                    let (across, down) = drawn.float?;
                    Some(Hole {
                        from: across,
                        to: across.plus(drawn.width),
                        top: down,
                        bottom: down.plus(drawn.height),
                        clear: drawn.clear,
                    })
                },
            );
        // And what floats out of the blocks before this one: told from the box's left edge, and
        // counted here from the edge this block's lines start at.
        let others = outside.iter().map(|kept| {
            let (from, to) = if setting.rtl {
                (inline.minus(kept.right), inline.minus(kept.left))
            } else {
                (kept.left, kept.right)
            };
            Hole { from, to, top: kept.top, bottom: kept.bottom, clear: kept.clear }
        });
        let holes: Vec<Hole> = own.chain(others).collect();
        let mut rows: Vec<Row> = Vec::new();
        let (mut start, mut top) = (0usize, Au::ZERO);
        // The room stepped over since the last line, to stand under a hole.
        let mut over = Au::ZERO;
        loop {
            let first = rows.is_empty();
            // A line is taken to be as tall as the one before it, or as its text's size, when it
            // is asked what stands beside it; one that has no room beside a hole stands under it.
            let tall = rows.last().map_or(size, |row: &Row| row.height);
            let aside = match setting.beside(&holes, top, tall, first) {
                Ok(aside) => aside,
                Err(under) => {
                    // The room it steps over is the line's own, above its text: lines stand
                    // one under another without room that is nobody's.
                    over = over.plus(under.minus(top));
                    top = under;
                    continue;
                }
            };
            let end = next_line(&shaped, start, setting.room(first).minus(aside.0).minus(aside.1));
            let filled = end.kind == Break::Soft;
            let line = Line::new(&shaped, start, end.end);
            let mut row = setting.row(&shaped, line, end.width, (first, filled), top.minus(over), aside);
            row.height = row.height.plus(over);
            row.baseline = row.baseline.plus(over);
            over = Au::ZERO;
            top = row.top.plus(row.height);
            rows.push(row);
            if end.kind == Break::End || end.end <= start {
                break;
            }
            start = end.end;
        }
        // Text that ends by asking for a new line has that line, empty.
        if text.chars().next_back().is_some_and(ends_line) {
            let all = shaped.clusters.len();
            let row = setting.row(
                &shaped,
                Line::new(&shaped, all, all),
                Au::ZERO,
                (false, false),
                top,
                (Au::ZERO, Au::ZERO),
            );
            top = top.plus(row.height);
            rows.push(row);
        }
        let (rtl, lead) = (setting.rtl, setting.lead(true));
        Self {
            text: Arc::from(text),
            shaped,
            rows,
            paints,
            height: top,
            inline,
            stood: Vec::new(),
            own: text.len(),
            floated: Vec::new(),
            rtl,
            lead,
            ruled: style.ruled,
            barred: style.barred,
            fill: style.fill,
            edges: style.edges,
        }
    }

    /// The same text, in which these stretches each stand for one character of the node's.
    #[must_use]
    pub(crate) fn standing(mut self, stood: Vec<(usize, usize)>) -> Self {
        self.stood = stood;
        self
    }

    /// The same text, whose objects from byte `own` on each stand at a place of the node's text.
    #[must_use]
    pub(crate) fn floated(mut self, own: usize, floated: Vec<(usize, u64)>) -> Self {
        self.own = own;
        self.floated = floated;
        self
    }

    /// Whether a row is one of the objects set after the node's own text.
    fn set_after(&self, row: &Row) -> bool {
        self.bytes(row).0 > self.own
    }

    /// Whether a byte offset is inside a stretch that stands for one character.
    fn inside(&self, byte: usize) -> bool {
        self.around(byte).is_some()
    }

    /// How far along a row the part of a stretch on it reaches: from where to where.
    fn reach(&self, row: &Row, (start, end): (usize, usize)) -> Option<(Au, Au)> {
        let on_row = row.line.seen.iter().filter(|seen| {
            let cluster = self.shaped.clusters.get(seen.cluster);
            cluster.is_some_and(|cluster| start <= cluster.start && cluster.start < end)
        });
        on_row.fold(None, |ends: Option<(Au, Au)>, seen| {
            let (from, to) = (seen.x, seen.x.plus(seen.width));
            Some(ends.map_or((from, to), |(low, high)| (low.min(from), high.max(to))))
        })
    }

    /// Where on a row a caret stands that is beside what stands for one character, on the side
    /// that belongs to it: before it, at the side the block's lines start at; after it, at the
    /// other. Its words read their own way, and where their letters end says nothing of that.
    fn beside_stood(&self, row: &Row, byte: usize, affinity: Affinity) -> Option<Au> {
        let stood = self.stood.iter().copied().find(|(start, end)| match affinity {
            Affinity::After => *start == byte,
            Affinity::Before => *end == byte,
        })?;
        let (low, high) = self.reach(row, stood)?;
        Some(if (affinity == Affinity::After) == self.rtl { high } else { low })
    }

    /// The stretch standing for one character that a byte offset is inside of.
    fn around(&self, byte: usize) -> Option<(usize, usize)> {
        self.stood.iter().copied().find(|(start, end)| *start < byte && byte < *end)
    }

    /// A byte offset of the text as an offset of the node's text in UTF-16 units. Inside a stretch
    /// that stands for one character: the nearer of that character's two sides.
    pub fn units(&self, byte: usize) -> u64 {
        if byte > self.own
            && let Some(&(_, units)) = self.floated.iter().rfind(|(start, _)| *start < byte)
        {
            return units;
        }
        let count = |from: usize, to: usize| {
            let part = self.text.get(from..to).unwrap_or_else(|| self.text.get(from..).unwrap_or(""));
            u64::try_from(part.encode_utf16().count()).unwrap_or(u64::MAX)
        };
        let (mut units, mut at) = (0u64, 0usize);
        for &(start, end) in &self.stood {
            if byte <= start {
                break;
            }
            units = units.saturating_add(count(at, start));
            at = end;
            if byte < end {
                let past = byte.saturating_sub(start) >= end.saturating_sub(byte);
                return units.saturating_add(u64::from(past));
            }
            units = units.saturating_add(1);
        }
        units.saturating_add(count(at, byte.max(at)))
    }

    /// An offset of the node's text in UTF-16 units as a byte offset. `None` past the end or inside a
    /// character.
    pub fn byte(&self, units: u64) -> Option<usize> {
        // The byte in a stretch of plain text that `left` units lead to, or how many units it holds.
        let walk = |from: usize, to: usize, left: u64| -> Result<Option<usize>, u64> {
            let mut passed = 0u64;
            for (at, c) in self.text.get(from..to).unwrap_or("").char_indices() {
                if passed >= left {
                    return Ok((passed == left).then_some(from.saturating_add(at)));
                }
                passed = passed.saturating_add(u64::try_from(c.len_utf16()).unwrap_or(2));
            }
            if passed == left { Ok(Some(to)) } else { Err(passed) }
        };
        let (mut left, mut at) = (units, 0usize);
        for &(start, end) in &self.stood {
            match walk(at, start, left) {
                Ok(found) => return found,
                // Past the plain text and the one character the stretch stands for.
                Err(passed) => left = left.saturating_sub(passed).saturating_sub(1),
            }
            at = end;
        }
        walk(at, self.own, left).ok().flatten()
    }

    /// The bytes of the text a row holds.
    fn bytes(&self, row: &Row) -> (usize, usize) {
        let clusters = &self.shaped.clusters;
        let start = clusters.get(row.line.start).map_or(self.text.len(), |cluster| cluster.start);
        let last = row.line.end.checked_sub(1).filter(|last| *last >= row.line.start);
        let end = last.and_then(|last| clusters.get(last)).map_or(start, |cluster| cluster.end);
        (start, end)
    }

    /// The row a caret at a byte offset stands on. Where one line ends and the next begins the side
    /// decides; a line with nothing on it holds the offset it stands at.
    pub fn row_of(&self, byte: usize, affinity: Affinity) -> Option<usize> {
        let holds = |row: &Row, side: Affinity| {
            let (start, end) = self.bytes(row);
            match side {
                _ if start == end => byte == start,
                Affinity::After => start <= byte && byte < end,
                Affinity::Before => start < byte && byte <= end,
            }
        };
        let other = if affinity == Affinity::After { Affinity::Before } else { Affinity::After };
        let empty = self.rows.iter().position(|row| row.line.start == row.line.end && holds(row, affinity));
        let exact = || self.rows.iter().position(|row| holds(row, affinity));
        empty.or_else(exact).or_else(|| self.rows.iter().position(|row| holds(row, other)))
    }

    /// Where a caret goes from a place in the text.
    pub fn step(&self, units: u64, affinity: Affinity, step: Step) -> Option<Stepped> {
        let byte = self.byte(units)?;
        let rtl = self.shaped.base_level % 2 == 1;
        // Among `stops`, the next one in the direction of the move; past the last, out of the node.
        // No caret stops inside what stands for one character.
        let along = |stops: &[usize], forward: bool| {
            let mut stops = stops.iter().copied().filter(|stop| *stop <= self.own && !self.inside(*stop));
            if forward {
                let next = stops.find(|stop| *stop > byte);
                next.map_or(Stepped::After, |stop| Stepped::At(self.units(stop), Affinity::Before))
            } else {
                let next = stops.rfind(|stop| *stop < byte);
                next.map_or(Stepped::Before, |stop| Stepped::At(self.units(stop), Affinity::After))
            }
        };
        let ends = |mut stops: Vec<usize>| {
            stops.insert(0, 0);
            stops.push(self.own);
            stops
        };
        Some(match step {
            // To the right is onwards in text that reads from the left, back in text that reads from the right.
            Step::Left | Step::Right => along(&self.shaped.graphemes, (step == Step::Right) != rtl),
            Step::WordLeft | Step::WordRight => {
                // What stands for one character starts a word, whatever its words are.
                let mut stops = ends(word_starts(&self.text));
                stops.extend(self.stood.iter().map(|(start, _)| *start));
                stops.sort_unstable();
                stops.dedup();
                along(&stops, (step == Step::WordRight) != rtl)
            }
            Step::LineStart => {
                let row = self.rows.get(self.row_of(byte, affinity)?)?;
                let (start, end) = self.bytes(row);
                match self.around(start) {
                    // The line starts inside what stands for one character: its first place is
                    // after that character, where the character ends on this line; on a line that
                    // is all inside it, the caret stays.
                    Some((_, after)) if after <= end && after <= byte => {
                        Stepped::At(self.units(after), Affinity::After)
                    }
                    Some(_) => Stepped::At(units, affinity),
                    None => Stepped::At(self.units(start), Affinity::After),
                }
            }
            Step::LineEnd => {
                let row = self.rows.get(self.row_of(byte, affinity)?)?;
                let (start, mut end) = self.bytes(row);
                // A line break at the end of the line is not passed: after it the caret is on the next line.
                let last = row.line.end.checked_sub(1).and_then(|last| self.shaped.clusters.get(last));
                if let Some(last) = last.filter(|last| {
                    last.start >= start
                        && self
                            .text
                            .get(last.start..last.end)
                            .and_then(|text| text.chars().next_back())
                            .is_some_and(ends_line)
                }) {
                    end = last.start;
                }
                match self.around(end) {
                    // The line ends inside what stands for one character: its last place is
                    // before that character, where the character starts on this line.
                    Some((before, _)) if before >= start && before >= byte => {
                        Stepped::At(self.units(before), Affinity::Before)
                    }
                    Some(_) => Stepped::At(units, affinity),
                    None => Stepped::At(
                        self.units(end),
                        if end == start { Affinity::After } else { Affinity::Before },
                    ),
                }
            }
        })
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
        // What is behind the block is drawn first; then the lines along its edges: the one above
        // it where the block starts, the one below it where it ends.
        if let Some(color) = self.fill {
            list.push(Item::Fill { rect: at, color });
        }
        if let Some((color, which)) = self.edges {
            use crate::style::{EDGE_BOTTOM, EDGE_END, EDGE_START, EDGE_TOP};
            let (left, right) = if self.rtl { (EDGE_END, EDGE_START) } else { (EDGE_START, EDGE_END) };
            let far = at.x.plus(at.width).minus(RULE);
            let low = at.y.plus(at.height).minus(RULE);
            let lines = [
                (EDGE_TOP, rows.start == 0, Rect { height: RULE, ..at }),
                (EDGE_BOTTOM, rows.end >= self.rows.len(), Rect { y: low, height: RULE, ..at }),
                (left, true, Rect { width: RULE, ..at }),
                (right, true, Rect { x: far, width: RULE, ..at }),
            ];
            for (edge, here, rect) in lines {
                if which & edge != 0 && here {
                    list.push(Item::Fill { rect, color });
                }
            }
        }
        if let (Some(color), Some(first)) = (self.ruled, self.rows.first().filter(|_| rows.start == 0)) {
            let rect = Rect {
                x: at.x,
                y: at.y.plus(Au(half(first.height.minus(RULE).0))),
                width: at.width,
                height: RULE,
            };
            list.push(Item::Fill { rect, color });
        }
        if let Some((color, far)) = self.barred {
            let x = if self.rtl { at.x.plus(at.width).minus(far).minus(BAR) } else { at.x.plus(far) };
            list.push(Item::Fill { rect: Rect { x, y: at.y, width: BAR, height: at.height }, color });
        }
        for row in self.rows.get(rows.clone()).unwrap_or(&[]) {
            let x = Au(at.x.0.saturating_add(row.x.0));
            let baseline = at.y.plus(row.top.minus(first_top)).plus(row.baseline);
            self.paint_row(row, x, baseline, list);
        }
    }

    /// Draw what floats from this block, if `rows` has the block's first line. `at` is the block's box.
    pub fn paint_over(&self, rows: &Range<usize>, at: Rect, list: &mut List) {
        if rows.start != 0 {
            return;
        }
        self.paint_floats(at, false, list);
    }

    /// Draw what floats from this block under the page's text, if `rows` has the block's first line.
    pub fn paint_under(&self, rows: &Range<usize>, at: Rect, list: &mut List) {
        if rows.start == 0 {
            self.paint_floats(at, true, list);
        }
    }

    fn paint_floats(&self, at: Rect, behind: bool, list: &mut List) {
        for drawn in self
            .paints
            .iter()
            .filter_map(|paint| paint.object.as_ref())
            .filter(|drawn| drawn.behind == behind)
        {
            if let Some((x, top)) = self.floats_at(drawn, at) {
                drawn.paint_box(x, top, list);
            }
        }
    }

    /// The corner of an object that floats from this block, whose box is `at`.
    fn floats_at(&self, drawn: &Drawn, at: Rect) -> Option<(Au, Au)> {
        let (across, down) = drawn.float?;
        if drawn.page_relative {
            if drawn.sheet_index.is_some() {
                return None;
            }
            return Some((across, down));
        }
        let from_start = Au(at.x.0.saturating_add(across.0));
        let from_end =
            Au(at.x.0.saturating_add(at.width.0).saturating_sub(across.0).saturating_sub(drawn.width.0));
        Some((if self.rtl { from_end } else { from_start }, Au(at.y.0.saturating_add(down.0))))
    }

    /// The box of every object in some of the rows, drawn into a box whose top is the top of the first
    /// of them, each with the offset of its character in UTF-16 units; and, with the block's first
    /// line, of every object that floats from the block.
    pub fn objects(&self, rows: &Range<usize>, at: Rect, found: &mut Vec<(u64, Rect)>) {
        let first_top = self.rows.get(rows.start).map_or(Au::ZERO, |row| row.top);
        let object =
            |byte: usize| self.paints.get(self.paint_at(byte)).and_then(|paint| paint.object.as_ref());
        for row in self.rows.get(rows.clone()).unwrap_or(&[]) {
            let baseline = at.y.plus(row.top.minus(first_top)).plus(row.baseline);
            for seen in &row.line.seen {
                let Some(cluster) = self.shaped.clusters.get(seen.cluster) else { continue };
                let Some(drawn) = object(cluster.start).filter(|drawn| drawn.float.is_none()) else {
                    continue;
                };
                let x = Au(at.x.0.saturating_add(row.x.0).saturating_add(seen.x.0));
                let rect = Rect { x, y: drawn.top(baseline), width: drawn.width, height: drawn.height };
                found.push((self.units(cluster.start), rect));
            }
            // An object whose words flow with the line: the room they take on this line, the line
            // they start on first.
            for &(start, end) in &self.stood {
                if let Some((from, to)) = self.reach(row, (start, end)) {
                    let x = Au(at.x.0.saturating_add(row.x.0).saturating_add(from.0));
                    let y = at.y.plus(row.top.minus(first_top));
                    found.push((self.units(start), Rect { x, y, width: to.minus(from), height: row.height }));
                }
            }
        }
        if rows.start != 0 {
            return;
        }
        for cluster in &self.shaped.clusters {
            let Some(drawn) = object(cluster.start) else { continue };
            if let Some((x, y)) = self.floats_at(drawn, at) {
                found.push((
                    self.units(cluster.start),
                    Rect { x, y, width: drawn.width, height: drawn.height },
                ));
            }
        }
    }

    /// Draw the first line with its left edge at `x` and its baseline at `baseline`.
    pub fn paint_first(&self, x: Au, baseline: Au, list: &mut List) {
        if let Some(row) = self.rows.first() {
            self.paint_row(row, x, baseline, list);
        }
    }

    /// Draw a label beside the first line of this text: on that line's baseline, ending a little before
    /// the edge the line's text starts from, whatever the line's alignment. `at` is the node's box.
    pub fn paint_label(&self, label: &Self, at: Rect, list: &mut List) {
        let (Some(first), Some(row)) = (self.rows.first(), label.rows.first()) else {
            return;
        };
        let x = if self.rtl {
            at.x.plus(at.width).minus(self.lead).plus(LABEL_GAP)
        } else {
            at.x.plus(self.lead).minus(LABEL_GAP).minus(row.line.width)
        };
        label.paint_row(row, x, at.y.plus(first.baseline), list);
    }

    fn paint_row(&self, row: &Row, x: Au, baseline: Au, list: &mut List) {
        // Stretches of one look, left to right: what is laid behind them and ruled under and through.
        let mut lines: Vec<(usize, Au, Au)> = Vec::new();
        for seen in &row.line.seen {
            let Some(cluster) = self.shaped.clusters.get(seen.cluster) else { continue };
            let paint = self.paint_at(cluster.start);
            match lines.last_mut() {
                Some((look, _, end)) if *look == paint => *end = seen.x.plus(seen.width),
                _ => lines.push((paint, seen.x, seen.x.plus(seen.width))),
            }
        }
        for (paint, from, to) in &lines {
            if let Some(color) = self.paints.get(*paint).and_then(|paint| paint.highlight) {
                let rect = Rect {
                    x: Au(x.0.saturating_add(from.0)),
                    y: baseline.minus(row.baseline),
                    width: to.minus(*from),
                    height: row.height,
                };
                list.push(Item::Fill { rect, color });
                if let Some(target) = self.paints.get(*paint).and_then(|paint| paint.target) {
                    list.targets.push((rect, target));
                }
            }
        }
        // Glyphs that follow one another in one font and one look make one item.
        let mut run: Option<Run> = None;
        for seen in &row.line.seen {
            let Some(cluster) = self.shaped.clusters.get(seen.cluster) else { continue };
            let paint = self.paint_at(cluster.start);
            // A tab, a line break and a mark that only steers the text show nothing, whatever glyph a
            // font has for them.
            let unseen = |text: &str| !text.is_empty() && text.chars().all(char::is_control);
            // Dots lead over a tab that says so, to the stop it goes to.
            if cluster.tab && row.line.dotted.contains(&seen.cluster) {
                let color = self.paints.get(paint).map_or(Color::BLACK, |paint| paint.color);
                let from = Au(x.0.saturating_add(seen.x.0));
                let mut at = Au(DOT_STEP.0.saturating_mul(from.0.div_euclid(DOT_STEP.0).saturating_add(1)));
                while at.plus(DOT) <= from.plus(seen.width) {
                    let rect = Rect { x: at, y: baseline.minus(DOT), width: DOT, height: DOT };
                    list.push(Item::Fill { rect, color });
                    at = at.plus(DOT_STEP);
                }
            }
            if cluster.tab || cluster.hidden || self.text.get(cluster.start..cluster.end).is_some_and(unseen)
            {
                continue;
            }
            if let Some(drawn) = self.paints.get(paint).and_then(|paint| paint.object.as_ref()) {
                // What floats is not in the line: it is drawn over the page.
                if drawn.float.is_none() {
                    drawn.paint(Au(x.0.saturating_add(seen.x.0)), baseline, list);
                }
                continue;
            }
            if run.as_ref().is_none_or(|run| (run.item, run.paint) != (cluster.item, paint)) {
                self.flush(run.take(), x, baseline, list);
                run = Some(Run { item: cluster.item, paint, glyphs: Vec::new(), ranges: Vec::new() });
            }
            let range = (
                u32::try_from(cluster.start).unwrap_or(u32::MAX),
                u32::try_from(cluster.end).unwrap_or(u32::MAX),
            );
            let glyphs =
                self.shaped.items.get(cluster.item).and_then(|item| item.glyphs.get(cluster.glyphs.clone()));
            let mut pen = seen.x;
            for glyph in glyphs.unwrap_or(&[]) {
                if let Some(run) = &mut run {
                    let at = Au(pen.0.saturating_add(glyph.dx.0));
                    let rise = self.paints.get(paint).map_or(Au::ZERO, |paint| paint.rise);
                    let y = Au(glyph.dy.0.saturating_neg().saturating_sub(rise.0));
                    run.glyphs.push(GlyphAt { id: glyph.id, x: at, y });
                    run.ranges.push(range);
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

    fn flush(&self, run: Option<Run>, x: Au, y: Au, list: &mut List) {
        let Some(run) = run.filter(|run| !run.glyphs.is_empty()) else {
            return;
        };
        let (Some(item), Some(paint)) = (self.shaped.items.get(run.item), self.paints.get(run.paint)) else {
            return;
        };
        if let Some(font) = &item.font {
            let whole = whole_words(
                &self.text,
                &run.ranges,
                &run.glyphs,
                |id| font.advance(id, item.size),
                item.size,
            );
            let glyphs = Item::Glyphs {
                font: font.digest(),
                size: item.size,
                color: paint.color,
                x,
                y,
                glyphs: run.glyphs,
            };
            list.push_run(glyphs, &self.text, run.ranges, whole);
        }
    }
}

/// Glyphs of words with a gap a reader of PDF would part them at (a twentieth of the size; kerning opens such gaps).
fn whole_words(
    text: &str,
    ranges: &[(u32, u32)],
    glyphs: &[GlyphAt],
    advance: impl Fn(u32) -> Au,
    size: Au,
) -> Vec<(u32, u32)> {
    let wide = Au(size.0.div_euclid(20));
    let index = |at: usize| u32::try_from(at).unwrap_or(u32::MAX);
    let parted = |a: (u32, u32), b: (u32, u32)| {
        let span = usize::try_from(a.0.min(b.0)).ok().zip(usize::try_from(a.1.max(b.1)).ok());
        let between = span.and_then(|(from, to)| text.get(from..to));
        let touching = a == b || a.0 == b.1 || a.1 == b.0;
        !touching || between.is_none_or(|said| said.chars().any(|c| c.is_whitespace() || c.is_control()))
    };
    let mut found = Vec::new();
    let (mut start, mut reach, mut gapped) = (0usize, Au::ZERO, false);
    for (at, glyph) in glyphs.iter().enumerate() {
        let pair = at.checked_sub(1).and_then(|last| ranges.get(last).zip(ranges.get(at)));
        if pair.is_none_or(|(a, b)| parted(*a, *b)) {
            if gapped {
                found.push((index(start), index(at)));
            }
            (start, reach, gapped) = (at, glyph.x, false);
        }
        let width = advance(glyph.id);
        gapped |= at > start && width > Au::ZERO && glyph.x.minus(reach) > wide;
        reach = reach.max(glyph.x.plus(width));
    }
    if gapped {
        found.push((index(start), index(glyphs.len())));
    }
    found
}

impl Drawn {
    /// Draw the object with its left edge at `x` on a line with this baseline. A picture stands on the
    /// baseline. A box reaches as far under the baseline as its text does, so that text in a box no
    /// taller than its line reads on the line.
    fn paint(&self, x: Au, baseline: Au, list: &mut List) {
        self.paint_box(x, self.top(baseline), list);
    }

    /// Where the object's top is on a line with this baseline.
    fn top(&self, baseline: Au) -> Au {
        if self.under > Au::ZERO {
            return baseline.plus(self.under).minus(self.height);
        }
        let under = match &self.what {
            // A picture and a box to tick stand on the line.
            What::Picture(_) | What::Tick(_) => Au::ZERO,
            What::Boxed { descent: Some(under), .. } => *under,
            What::Boxed { text, .. } => {
                text.rows.last().map_or(Au::ZERO, |row| row.height.minus(row.baseline))
            }
        };
        baseline.plus(under).minus(self.height)
    }

    /// Draw the object with its corner at `x` and `top`.
    fn paint_box(&self, x: Au, top: Au, list: &mut List) {
        let rect = Rect { x, y: top, width: self.width, height: self.height };
        match &self.what {
            What::Picture(src) => list.push(Item::Image { src: Arc::clone(src), rect }),
            What::Tick(ticked) => {
                // Four thin bars round the square; ticked, a smaller square inside them.
                let thin = Au(self.width.0.div_euclid(10).max(48));
                let far = (rect.x.plus(rect.width).minus(thin), rect.y.plus(rect.height).minus(thin));
                for bar in [
                    Rect { height: thin, ..rect },
                    Rect { y: far.1, height: thin, ..rect },
                    Rect { width: thin, ..rect },
                    Rect { x: far.0, width: thin, ..rect },
                ] {
                    list.push(Item::Fill { rect: bar, color: TICK });
                }
                if *ticked {
                    let inset = thin.times(2).plus(Au(thin.0.div_euclid(2)));
                    let inner = Rect {
                        x: rect.x.plus(inset),
                        y: rect.y.plus(inset),
                        width: rect.width.minus(inset.times(2)),
                        height: rect.height.minus(inset.times(2)),
                    };
                    list.push(Item::Fill { rect: inner, color: TICK });
                }
            }
            What::Boxed { text, fill, .. } => {
                // A box of no colour at all is its text alone.
                if fill.0 & 0xFF != 0 {
                    list.push(Item::Fill { rect, color: *fill });
                }
                // One line stands in the middle of its box; several stand in the middle together,
                // each at the side its text starts from.
                let all = text.rows.last().map_or(Au::ZERO, |row| row.top.plus(row.height));
                let down = Au(half(self.height.minus(all).0));
                let widest = text.rows.iter().map(|row| row.line.width).max().unwrap_or(Au::ZERO);
                let edge = text.rows.iter().map(|row| row.x.plus(row.line.width)).max().unwrap_or(Au::ZERO);
                for row in &text.rows {
                    let left = if text.rows.len() == 1 {
                        half(self.width.minus(row.line.width).0)
                    } else {
                        half(self.width.minus(widest).0).saturating_add(row.x.minus(edge.minus(widest)).0)
                    };
                    text.paint_row(
                        row,
                        Au(x.0.saturating_add(left)),
                        rect.y.plus(down).plus(row.top).plus(row.baseline),
                        list,
                    );
                }
            }
        }
    }
}

/// Glyphs that follow one another on a line in one font and one look.
struct Run {
    item: usize,
    paint: usize,
    glyphs: Vec<GlyphAt>,
    /// For each glyph, the bytes of the text its cluster stands for.
    ranges: Vec<(u32, u32)>,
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
    /// What the node is labelled with, set as one line, on the piece that has the node's first line.
    pub label: Option<Arc<Para>>,
}

impl Payload for Drawn {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn paint(&self, at: Rect, list: &mut List) {
        if !self.behind {
            self.paint_box(at.x, at.y, list);
        }
    }

    fn under(&self, at: Rect, list: &mut List) {
        if self.behind {
            self.paint_box(at.x, at.y, list);
        }
    }
}

impl Payload for TextPiece {
    fn sheet_objects(&self, node: ed_model::NodeId, found: &mut Vec<ed_layout::SheetObject>) {
        if self.rows.start != 0 {
            return;
        }
        let mut start = 0;
        for paint in &self.para.paints {
            let byte = start;
            start = paint.end;
            let Some(drawn) = paint.object.as_ref().filter(|d| d.page_relative) else { continue };
            let (Some(index), Some((x, y))) = (drawn.sheet_index, drawn.float) else { continue };
            found.push(ed_layout::SheetObject {
                index,
                node,
                offset: self.para.units(byte),
                rect: Rect { x, y, width: drawn.width, height: drawn.height },
                payload: Arc::new(drawn.clone()),
            });
        }
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn paint(&self, at: Rect, list: &mut List) {
        if let Some(label) = &self.label {
            self.para.paint_label(label, at, list);
        }
        self.para.paint(&self.rows, at, list);
    }

    fn keeps_out(&self) -> Vec<ed_layout::Kept> {
        // What floats is drawn with the block's first line, and from the block's corner.
        if self.rows.start != 0 {
            return Vec::new();
        }
        let at = Rect { x: Au::ZERO, y: Au::ZERO, width: self.para.inline, height: self.para.height };
        let wrapped =
            self.para.paints.iter().filter_map(|paint| paint.object.as_ref()).filter(|drawn| drawn.wrap);
        wrapped
            .filter_map(|drawn| {
                let (left, top) = self.para.floats_at(drawn, at)?;
                Some(ed_layout::Kept {
                    left,
                    right: left.plus(drawn.width),
                    top,
                    bottom: top.plus(drawn.height),
                    clear: drawn.clear,
                })
            })
            .collect()
    }

    fn over(&self, at: Rect, list: &mut List) {
        self.para.paint_over(&self.rows, at, list);
    }

    fn under(&self, at: Rect, list: &mut List) {
        self.para.paint_under(&self.rows, at, list);
    }

    fn hit(&self, at: Rect, x: Au, y: Au) -> Option<(u64, Affinity)> {
        let para = &self.para;
        let rows = para.rows.get(self.rows.clone())?;
        let down = y.minus(at.y).plus(rows.first()?.top);
        // The line at that height; the first or the last for a point above or below them all: `down` is
        // never above the first.
        let row = rows.iter().rfind(|row| row.top <= down)?;
        let along = Au(x.0.saturating_sub(at.x.0).saturating_sub(row.x.0));
        let (byte, affinity) = row.line.hit(&para.shaped, along);
        // A press inside what stands for one character goes to the side of it that is nearer on
        // the line: the side its line starts at is before it.
        if let Some(stood) = para.around(byte)
            && let Some((low, high)) = para.reach(row, stood)
        {
            let middle = Au(low.0.saturating_add(high.0).div_euclid(2));
            let before = if para.rtl { along > middle } else { along < middle };
            let units = para.units(stood.0);
            return Some(if before {
                (units, Affinity::After)
            } else {
                (units.saturating_add(1), Affinity::Before)
            });
        }
        Some((para.units(byte), affinity))
    }

    fn caret(&self, at: Rect, offset: u64, affinity: Affinity) -> Option<Rect> {
        let para = &self.para;
        let byte = para.byte(offset)?;
        let index = para.row_of(byte, affinity)?;
        let row = para.rows.get(index).filter(|_| self.rows.contains(&index))?;
        let first_top = para.rows.get(self.rows.start)?.top;
        // An empty line has its caret where its text would start.
        let along = para
            .beside_stood(row, byte, affinity)
            .or_else(|| row.line.caret(&para.shaped, byte, affinity))
            .unwrap_or(Au::ZERO);
        Some(Rect {
            x: Au(at.x.0.saturating_add(row.x.0).saturating_add(along.0)),
            y: at.y.plus(row.top.minus(first_top)),
            width: Au::ZERO,
            height: row.height,
        })
    }

    fn step(&self, offset: u64, affinity: Affinity, step: Step) -> Option<Stepped> {
        self.para.step(offset, affinity, step)
    }

    fn lines(&self, at: Rect, lines: &mut Vec<Rect>) {
        let first_top = self.para.rows.get(self.rows.start).map_or(Au::ZERO, |row| row.top);
        let rows = self.para.rows.get(self.rows.clone()).unwrap_or(&[]);
        for row in rows.iter().filter(|row| !self.para.set_after(row)) {
            let y = at.y.plus(row.top.minus(first_top));
            lines.push(Rect { x: at.x, y, width: at.width, height: row.height });
        }
    }

    fn objects(&self, at: Rect, found: &mut Vec<(u64, Rect)>) {
        self.para.objects(&self.rows, at, found);
    }

    fn cover(&self, at: Rect, from: u64, to: u64, boxes: &mut Vec<Rect>) {
        let para = &self.para;
        let (Some(from), Some(to)) = (para.byte(from), para.byte(to)) else {
            return;
        };
        let first_top = para.rows.get(self.rows.start).map_or(Au::ZERO, |row| row.top);
        for row in para.rows.get(self.rows.clone()).unwrap_or(&[]) {
            let y = at.y.plus(row.top.minus(first_top));
            let origin = at.x.0.saturating_add(row.x.0);
            let mut last: Option<Rect> = None;
            for seen in &row.line.seen {
                let Some(cluster) = para.shaped.clusters.get(seen.cluster) else { continue };
                let (low, high) = (cluster.start.max(from), cluster.end.min(to));
                if low >= high {
                    continue;
                }
                // The part of the cluster that is covered, between the carets at its two ends.
                let edge = |byte: usize, side: Affinity| row.line.caret(&para.shaped, byte, side);
                let (Some(a), Some(b)) = (edge(low, Affinity::After), edge(high, Affinity::Before)) else {
                    continue;
                };
                let (left, right) =
                    (Au(origin.saturating_add(a.min(b).0)), Au(origin.saturating_add(a.max(b).0)));
                match &mut last {
                    Some(grown) if grown.x.plus(grown.width) == left => grown.width = right.minus(grown.x),
                    _ => {
                        boxes.extend(last.take());
                        last = Some(Rect { x: left, y, width: right.minus(left), height: row.height });
                    }
                }
            }
            boxes.extend(last);
        }
    }
}
