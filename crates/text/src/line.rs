//! Lines cut from a shaped paragraph, put in the order they are seen, and asked where a caret stands.

use ed_base::{Affinity, Au};

use crate::shape::{Cluster, Glyph, Shaped};

/// Tab stops when none are set: one every 36 points from the start of the line.
const TAB: Au = Au::points(36);

/// Why a line ends where it does.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Break {
    /// At a place where a line may end.
    Soft,
    /// Where the text asks for a new line.
    Mandatory,
    /// In the middle of a word too long for a line.
    Emergency,
    /// The paragraph ends.
    End,
}

/// Where a line that starts at some cluster ends.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct LineEnd {
    /// The cluster the next line starts at.
    pub end: usize,
    /// The room the line takes, not counting white space at its end.
    pub width: Au,
    pub kind: Break,
}

/// What the text after a tab does at the tab's stop.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TabKind {
    /// It starts there.
    Start,
    /// It stands with its middle there.
    Center,
    /// It ends there.
    End,
}

/// A place a tab goes to: how far from the edge the block's lines start at, what the text after
/// the tab does there, and whether dots lead up to it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Stop {
    pub at: Au,
    pub kind: TabKind,
    pub dots: bool,
}

/// The stops a block of text says; no block says more than eight. Kept small: a block's style
/// is copied wherever the block is set.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Tabs {
    /// Each stop in one number: how far it is in its low bits, then its kind, its dots, and that
    /// it is there.
    packed: [u32; 8],
}

impl Tabs {
    /// How many stops a block may say, and the furthest one may be.
    pub const MOST: usize = 8;
    pub const FURTHEST: i32 = (1 << 24) - 1;

    /// These stops; nothing where there are more than a block may say or one is too far.
    pub fn new(stops: &[Stop]) -> Option<Self> {
        let mut packed = [0_u32; 8];
        if stops.len() > Self::MOST {
            return None;
        }
        for (slot, stop) in packed.iter_mut().zip(stops) {
            let at = u32::try_from(stop.at.0).ok().filter(|at| *at <= Self::FURTHEST.cast_unsigned())?;
            let kind = match stop.kind {
                TabKind::Start => 0,
                TabKind::Center => 1,
                TabKind::End => 2,
            };
            *slot = at | (kind << 28) | (u32::from(stop.dots) << 30) | (1 << 31);
        }
        Some(Self { packed })
    }

    /// The stops, in the order they were said.
    pub fn stops(&self) -> impl Iterator<Item = Stop> + '_ {
        self.packed.iter().filter(|packed| **packed >> 31 == 1).map(|packed| Stop {
            at: Au(i32::try_from(packed & Self::FURTHEST.cast_unsigned()).unwrap_or(0)),
            kind: match (packed >> 28) & 3 {
                1 => TabKind::Center,
                2 => TabKind::End,
                _ => TabKind::Start,
            },
            dots: (packed >> 30) & 1 == 1,
        })
    }

    /// The first stop further along than `at`.
    fn after(&self, at: Au) -> Option<Stop> {
        self.stops().filter(|stop| stop.at > at).min_by_key(|stop| stop.at)
    }
}

/// Where the pen is as a line is set: tabs go to their stops, and the text after a tab that ends
/// or is centred at its stop pulls the tab's room in as it grows.
struct Pen<'a> {
    tabs: &'a Tabs,
    /// How far the line's text starts from the edge the stops are counted from.
    lead: Au,
    /// Where the lines after the first start: a stop for a first line that starts before them.
    under: Au,
    /// The pen before the tab that is still open, or the pen itself where none is.
    base: Au,
    /// The open tab: its stop from the line's start, what the text does there, its cluster, dots.
    open: Option<(Au, TabKind, usize, bool)>,
    /// The room the text since the open tab takes.
    since: Au,
}

impl<'a> Pen<'a> {
    fn new(shaped: &'a Shaped, start: usize) -> Self {
        let lead = if start == 0 { shaped.leads.0 } else { shaped.leads.1 };
        Self { tabs: &shaped.tabs, lead, under: shaped.leads.1, base: Au::ZERO, open: None, since: Au::ZERO }
    }

    /// Where the pen is now.
    fn at(&self) -> Au {
        match self.open {
            None => self.base,
            Some((stop, TabKind::End, ..)) => stop.max(self.base.plus(self.since)),
            Some((stop, TabKind::Center, ..)) => {
                stop.plus(Au(self.since.0.div_euclid(2))).max(self.base.plus(self.since))
            }
            Some((stop, TabKind::Start, ..)) => stop.plus(self.since),
        }
    }

    /// The open tab is closed: its cluster, how wide it came out, and whether dots lead over it.
    fn close(&mut self) -> Option<(usize, Au, bool)> {
        let at = self.at();
        let (_, _, cluster, dots) = self.open.take()?;
        let wide = at.minus(self.base).minus(self.since);
        self.base = at;
        self.since = Au::ZERO;
        Some((cluster, wide, dots))
    }

    /// Take a cluster; a tab that was open before it is closed and told.
    fn take(&mut self, index: usize, cluster: &Cluster) -> Option<(usize, Au, bool)> {
        if !cluster.tab {
            if self.open.is_some() {
                self.since = self.since.plus(cluster.advance);
            } else {
                self.base = self.base.plus(cluster.advance);
            }
            return None;
        }
        let closed = self.close();
        let from = self.lead.plus(self.base);
        // Past the stops said, or where none is: one every 36 points.
        let usual = || {
            let stops = from.0.checked_div(TAB.0).unwrap_or(0).saturating_add(1);
            (Au(stops.saturating_mul(TAB.0)).minus(self.lead), TabKind::Start, false)
        };
        // Where the lines after the first start is a stop for the first: a number, a tab, and
        // the text stands with the lines under it.
        let hung = Some(self.under).filter(|under| *under > from);
        let said = match (self.tabs.after(from), hung) {
            (Some(stop), Some(under)) if under < stop.at => Some((under, TabKind::Start, false)),
            (Some(stop), _) => Some((stop.at, stop.kind, stop.dots)),
            (None, Some(under)) => Some((under, TabKind::Start, false)),
            (None, None) => None,
        };
        let said = said.map(|(at, kind, dots)| (at.minus(self.lead), kind, dots));
        let (stop, kind, dots) = said.unwrap_or_else(usual);
        self.open = Some((stop, kind, index, dots));
        closed
    }
}

/// How wide each of the clusters `[start, end)` is on one line, and which of them are tabs dots
/// lead over.
fn widths(shaped: &Shaped, start: usize, end: usize) -> (Vec<Au>, Vec<usize>) {
    let clusters = shaped.clusters.get(start..end).unwrap_or(&[]);
    let mut widths: Vec<Au> = clusters.iter().map(|cluster| cluster.advance).collect();
    let mut dotted = Vec::new();
    let mut pen = Pen::new(shaped, start);
    let mut tell = |closed: Option<(usize, Au, bool)>, widths: &mut Vec<Au>| {
        if let Some((index, wide, dots)) = closed {
            if let Some(width) = widths.get_mut(index) {
                *width = wide;
            }
            if dots {
                dotted.push(start.saturating_add(index));
            }
        }
    };
    for (index, cluster) in clusters.iter().enumerate() {
        let closed = pen.take(index, cluster);
        tell(closed, &mut widths);
    }
    let closed = pen.close();
    tell(closed, &mut widths);
    (widths, dotted)
}

/// The room clusters `[start, end)` take on one line, white space at the end not counted.
pub fn solid(shaped: &Shaped, start: usize, end: usize) -> Au {
    let (mut pen, mut solid) = (Pen::new(shaped, start), Au::ZERO);
    for (index, cluster) in shaped.clusters.get(start..end).unwrap_or(&[]).iter().enumerate() {
        pen.take(index, cluster);
        if !cluster.space && !cluster.tab && !cluster.hidden {
            solid = pen.at();
        }
    }
    solid
}

/// The line that starts at cluster `start` in a room of `width`: as much as fits, ending at the last place
/// a line may end. A line always takes at least one cluster. The answer depends on `start` and `width`
/// only, so lines after an edit can be taken up again from any earlier line start.
pub fn next_line(shaped: &Shaped, start: usize, width: Au) -> LineEnd {
    let (mut pen, mut taken) = (Pen::new(shaped, start), Au::ZERO);
    let mut soft: Option<(usize, Au)> = None;
    for (index, cluster) in shaped.clusters.iter().enumerate().skip(start) {
        if index > start && cluster.mandatory {
            return LineEnd { end: index, width: taken, kind: Break::Mandatory };
        }
        if index > start && cluster.break_before {
            soft = Some((index, taken));
        }
        pen.take(index.saturating_sub(start), cluster);
        let after = pen.at();
        let hangs = cluster.space || cluster.tab || cluster.hidden;
        if !hangs && after > width && index > start {
            if let Some((end, width)) = soft {
                return LineEnd { end, width, kind: Break::Soft };
            }
            // No place to end the line: cut the word, where cutting changes no glyph if there is such a
            // place on the line.
            let safe = |at: &usize| shaped.clusters.get(*at).is_some_and(|c| !c.unsafe_to_break);
            let range = start.saturating_add(1)..=index;
            let end = range.rev().find(safe).unwrap_or(index);
            return LineEnd { end, width: solid(shaped, start, end), kind: Break::Emergency };
        }
        if !hangs {
            taken = after;
        }
    }
    LineEnd { end: shaped.clusters.len(), width: taken, kind: Break::End }
}

/// A cluster as it is seen on a line.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Seen {
    pub cluster: usize,
    /// Its left edge, from the left edge of the line's text.
    pub x: Au,
    pub width: Au,
    /// Reads right to left.
    pub rtl: bool,
}

/// One line: clusters `[start, end)` in the order they are seen, left to right.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Line {
    pub start: usize,
    pub end: usize,
    pub seen: Vec<Seen>,
    /// The room everything on the line takes, white space at the end included.
    pub width: Au,
    pub ascent: Au,
    pub descent: Au,
    /// The size of the largest text on the line; of the first style where the line has no text.
    pub size: Au,
    /// The height of the tallest object on the line, if it has one.
    pub tall: Au,
    /// The tabs of the line that dots lead over, by their clusters.
    pub dotted: Vec<usize>,
}

/// The order clusters with these levels are seen in: the rule of the bidirectional algorithm.
fn seen_order(levels: &[u8]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..levels.len()).collect();
    let highest = levels.iter().copied().max().unwrap_or(0);
    let lowest_odd = levels.iter().copied().filter(|level| level % 2 == 1).min().unwrap_or(u8::MAX);
    let level_at = |order: &[usize], at: usize| order.get(at).and_then(|index| levels.get(*index)).copied();
    for level in (lowest_odd..=highest).rev() {
        let mut at = 0usize;
        while at < order.len() {
            if level_at(&order, at).is_none_or(|found| found < level) {
                at = at.saturating_add(1);
                continue;
            }
            let mut end = at;
            while level_at(&order, end).is_some_and(|found| found >= level) {
                end = end.saturating_add(1);
            }
            if let Some(run) = order.get_mut(at..end) {
                run.reverse();
            }
            at = end;
        }
    }
    order
}

impl Line {
    pub fn new(shaped: &Shaped, start: usize, end: usize) -> Self {
        let clusters = shaped.clusters.get(start..end).unwrap_or(&[]);
        let (widths, dotted) = widths(shaped, start, end);
        let pen = widths.iter().fold(Au::ZERO, |pen, width| pen.plus(*width));
        // White space at the end of the line, and a tab with the spaces before it, take the paragraph's
        // direction whatever stands around them.
        let mut levels: Vec<u8> = clusters.iter().map(|cluster| cluster.level).collect();
        // A character that shows nothing goes with what stands before it on the line.
        let mut before = shaped.base_level;
        for (cluster, level) in clusters.iter().zip(levels.iter_mut()) {
            if cluster.tab {
                *level = shaped.base_level;
            } else if cluster.hidden {
                *level = before;
            }
            before = *level;
        }
        let mut reset = true;
        for (cluster, level) in clusters.iter().zip(levels.iter_mut()).rev() {
            reset = cluster.tab || (reset && (cluster.space || cluster.hidden));
            if reset {
                *level = shaped.base_level;
            }
        }
        let mut seen = Vec::new();
        let mut x = Au::ZERO;
        for index in seen_order(&levels) {
            let (Some(width), Some(level)) = (widths.get(index).copied(), levels.get(index)) else {
                continue;
            };
            seen.push(Seen { cluster: start.saturating_add(index), x, width, rtl: level % 2 == 1 });
            x = x.plus(width);
        }
        let (mut ascent, mut descent) = if clusters.is_empty() { shaped.strut } else { (Au::ZERO, Au::ZERO) };
        let (mut size, mut tall) = (Au::ZERO, Au::ZERO);
        let mut last = None;
        for cluster in clusters {
            if last == Some(cluster.item) {
                continue;
            }
            last = Some(cluster.item);
            let Some(item) = shaped.items.get(cluster.item) else {
                continue;
            };
            // An object stands on the baseline, or reaches below it by what it says: the line is as tall
            // above and below it as the object is.
            if let Some(height) = item.object {
                let under = item.under.min(height).max(Au::ZERO);
                ascent = ascent.max(height.minus(under));
                descent = descent.max(under);
                tall = tall.max(height);
            } else {
                size = size.max(item.size);
            }
            if let Some(font) = &item.font {
                ascent = ascent.max(font.ascent(item.size));
                descent = descent.max(font.descent(item.size));
            }
        }
        // A line without text of its own is as large as the first style's, and as tall where nothing in it stands.
        if size == Au::ZERO {
            size = shaped.strut_size;
            if tall == Au::ZERO {
                ascent = ascent.max(shaped.strut.0);
                descent = descent.max(shaped.strut.1);
            }
        }
        Self { start, end, seen, width: pen, ascent, descent, size, tall, dotted }
    }

    /// Widen the spaces between the words so that the line's text fills `room`, white space at the end
    /// of the line not counted and not widened. A line that already fills the room, or has no space to
    /// widen, is left as it is. A tab and what stands before it stay where they are.
    pub fn justify(&mut self, shaped: &Shaped, room: Au) {
        let clusters = shaped.clusters.get(self.start..self.end).unwrap_or(&[]);
        let extra = room.minus(solid(shaped, self.start, self.end));
        let last_solid =
            clusters.iter().rposition(|cluster| !cluster.space && !cluster.tab && !cluster.hidden);
        let first = clusters.iter().rposition(|cluster| cluster.tab).map_or(0, |tab| tab.saturating_add(1));
        let wide = |index: usize| {
            let inside = last_solid.is_some_and(|last| index >= first && index < last);
            inside && clusters.get(index).is_some_and(|cluster| cluster.space)
        };
        let count = (0..clusters.len()).filter(|index| wide(*index)).count();
        let Ok(spaces) = i32::try_from(count) else {
            return;
        };
        // Room for less than the text is room for nothing more: lengths do not go below nothing.
        if spaces == 0 {
            return;
        }
        // Whole units only: the first spaces of the text take the units that are left over.
        let (each, over) = (extra.0.div_euclid(spaces), extra.0.rem_euclid(spaces));
        let mut ordinal = 0_i32;
        let mut shares = vec![0_i32; clusters.len()];
        for (index, share) in shares.iter_mut().enumerate() {
            if wide(index) {
                *share = each.saturating_add(i32::from(ordinal < over));
                ordinal = ordinal.saturating_add(1);
            }
        }
        let mut x = Au::ZERO;
        for seen in &mut self.seen {
            let share = seen.cluster.checked_sub(self.start).and_then(|index| shares.get(index));
            seen.x = x;
            seen.width = Au(seen.width.0.saturating_add(share.copied().unwrap_or(0)));
            x = x.plus(seen.width);
        }
        self.width = self.width.plus(extra);
    }

    /// Every glyph on the line with the item it belongs to and where its origin sits: `x` from the left
    /// edge of the line's text, `y` upwards from the baseline.
    pub fn glyphs<'a>(&self, shaped: &'a Shaped) -> Vec<(usize, &'a Glyph, Au, Au)> {
        let mut placed = Vec::new();
        for seen in &self.seen {
            let Some(cluster) = shaped.clusters.get(seen.cluster) else {
                continue;
            };
            if cluster.tab {
                continue;
            }
            let glyphs =
                shaped.items.get(cluster.item).and_then(|item| item.glyphs.get(cluster.glyphs.clone()));
            let mut pen = seen.x;
            for glyph in glyphs.unwrap_or(&[]) {
                placed.push((cluster.item, glyph, Au(pen.0.saturating_add(glyph.dx.0)), glyph.dy));
                pen = pen.plus(glyph.advance);
            }
        }
        placed
    }

    /// Where on the line a caret at a byte offset stands. `None` if the offset is not on this line.
    pub fn caret(&self, shaped: &Shaped, offset: usize, affinity: Affinity) -> Option<Au> {
        let holds = |cluster: &Cluster, affinity: Affinity| match affinity {
            Affinity::After => cluster.start <= offset && offset < cluster.end,
            Affinity::Before => cluster.start < offset && offset <= cluster.end,
        };
        let other = if affinity == Affinity::After { Affinity::Before } else { Affinity::After };
        let find = |affinity: Affinity| {
            self.seen.iter().find_map(|seen| {
                let cluster = shaped.clusters.get(seen.cluster)?;
                holds(cluster, affinity).then_some((seen, cluster))
            })
        };
        let (seen, cluster) = find(affinity).or_else(|| find(other))?;
        let stops = shaped.stops(cluster);
        let cells = i64::try_from(stops.len().saturating_sub(1)).unwrap_or(1).max(1);
        let passed = i64::try_from(stops.iter().filter(|stop| **stop < offset).count()).unwrap_or(0);
        let along = i64::from(seen.width.0).saturating_mul(passed).checked_div(cells).unwrap_or(0);
        let along = Au(i32::try_from(along).unwrap_or(0));
        Some(if seen.rtl { seen.x.plus(seen.width).minus(along) } else { seen.x.plus(along) })
    }

    /// The caret place nearest to `x`. On an empty line, the line's own offset.
    pub fn hit(&self, shaped: &Shaped, x: Au) -> (usize, Affinity) {
        let wide = |seen: &&Seen| seen.width > Au::ZERO;
        let inside = self.seen.iter().filter(wide).rfind(|seen| seen.x <= x);
        let Some(seen) = inside.or_else(|| self.seen.iter().find(wide)).or(self.seen.first()) else {
            let at = shaped.clusters.get(self.start).map_or(shaped.text_len, |cluster| cluster.start);
            return (at, Affinity::After);
        };
        let Some(cluster) = shaped.clusters.get(seen.cluster) else {
            return (shaped.text_len, Affinity::Before);
        };
        let stops = shaped.stops(cluster);
        let cells = i64::try_from(stops.len().saturating_sub(1)).unwrap_or(1).max(1);
        let width = i64::from(seen.width.0).max(1);
        // The right edge itself belongs to the cluster: its last half cell.
        let into = i64::from(x.0.saturating_sub(seen.x.0)).clamp(0, width);
        // Twice the position in cells, so that the half of the cell is known without fractions.
        let halves = into.saturating_mul(cells).saturating_mul(2).checked_div(width).unwrap_or(0);
        let halves = halves.min(cells.saturating_mul(2).saturating_sub(1));
        let (cell, right) = (halves.checked_div(2).unwrap_or(0), halves % 2 == 1);
        let cell = usize::try_from(cell).unwrap_or(0);
        let last = stops.len().saturating_sub(1);
        // A cell's two edges in the order of the text.
        let cell = if seen.rtl {
            last.saturating_sub(1).saturating_sub(cell.min(last.saturating_sub(1)))
        } else {
            cell
        };
        let at = |index: usize| stops.get(index.min(last)).copied().unwrap_or(cluster.start);
        match (seen.rtl, right) {
            (false, false) | (true, true) => (at(cell), Affinity::After),
            (false, true) | (true, false) => (at(cell.saturating_add(1)), Affinity::Before),
        }
    }
}
