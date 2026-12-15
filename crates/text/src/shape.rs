//! A paragraph of text turned into glyphs once, in a form lines can be cut from without shaping again.

use core::ops::Range;
use std::sync::Arc;

use ed_base::Au;
use ed_base::Digest;
use harfrust::{
    Buffer, BufferFlags, ClusterLevel, Direction, Feature, Script, ShapeOptions, ShaperFont, Tag,
};
use icu_segmenter::options::{LineBreakOptions, WordBreakInvariantOptions};
use icu_segmenter::{GraphemeClusterSegmenter, LineSegmenter, WordSegmenter};
use unicode_bidi::{Level, ParagraphBidiInfo};

use crate::font::Font;

/// How a stretch of text is set: the fonts to try in order, and the size.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Style {
    /// The first font that has the characters is used; the very first one if none has.
    pub fonts: Vec<Arc<Font>>,
    pub size: Au,
    /// Each character of the stretch is an object of this width and height standing on the baseline: a
    /// picture in a line. It is not shaped and has no glyphs.
    pub object: Option<(Au, Au)>,
    /// How far such an object reaches below the baseline, of its height: nothing for one that stands on
    /// it, half less a little for one centred on the line.
    pub under: Au,
    /// The font's pairs of letters are set closer or further apart as it says (its `kern` feature).
    pub kern: bool,
}

/// A style and the byte offset where it stops applying. Spans follow one another; the last reaches the end
/// of the text whatever its `end` says.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Span {
    pub end: usize,
    pub style: Arc<Style>,
}

/// The direction a paragraph starts from.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Base {
    Ltr,
    Rtl,
    /// From the first character that has a direction.
    Auto,
}

/// One glyph. In font terms the pen moves by `advance` after it; `dx` and `dy` shift only this glyph.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Glyph {
    pub id: u32,
    pub advance: Au,
    pub dx: Au,
    pub dy: Au,
}

/// A stretch shaped in one go: one font, one size, one direction, one script.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Item {
    pub font: Option<Arc<Font>>,
    pub size: Au,
    /// Odd for right-to-left.
    pub level: u8,
    /// In the order they are drawn, left to right.
    pub glyphs: Vec<Glyph>,
    /// The height of the objects this stretch is made of, if it is made of objects.
    pub object: Option<Au>,
    /// How far below the baseline they reach, of that height.
    pub under: Au,
}

/// The smallest piece a line can be cut at and a caret can stand beside: one or more whole characters
/// whose glyphs cannot be told apart.
#[derive(Clone, PartialEq, Eq, Debug)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "seven separate facts about a cluster, each read on its own"
)]
pub struct Cluster {
    /// Byte offsets into the paragraph's text.
    pub start: usize,
    pub end: usize,
    pub advance: Au,
    pub item: usize,
    /// Its glyphs within the item.
    pub glyphs: Range<usize>,
    pub level: u8,
    /// A line may end before this cluster.
    pub break_before: bool,
    /// A line must end before this cluster.
    pub mandatory: bool,
    /// White space, a forced line end included: takes no room at the end of a line.
    pub space: bool,
    pub tab: bool,
    /// Only characters that show nothing and take no room, such as a joiner.
    pub hidden: bool,
    /// Cutting the text before this cluster would change the glyphs on either side.
    pub unsafe_to_break: bool,
    /// The join before this cluster may be stretched.
    pub tatweel_safe: bool,
}

/// A shaped paragraph. Clusters are in the order of the text.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Shaped {
    pub clusters: Vec<Cluster>,
    pub items: Vec<Item>,
    /// The paragraph's own direction: odd for right-to-left.
    pub base_level: u8,
    /// Every byte offset a caret may stand at, first and last included.
    pub graphemes: Vec<usize>,
    pub text_len: usize,
    /// The height above and depth below the baseline of an empty line in the first style.
    pub strut: (Au, Au),
    /// The size of text in the first style: what an empty line is as large as.
    pub strut_size: Au,
    /// The stops tabs go to, counted from the edge the block's lines start at; whoever sets the
    /// lines says them, and how far from that edge the first line's text starts and the others'.
    pub tabs: crate::line::Tabs,
    pub leads: (Au, Au),
}

struct Char {
    at: usize,
    c: char,
    level: u8,
    script: Script,
    span: usize,
    font: usize,
    /// The font, size and kerning the character is set in: what decides whether two characters shape together.
    face: (u128, Au, bool),
}

fn ignorable(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{200B}'..='\u{200F}' | '\u{2028}'..='\u{202E}' | '\u{2060}'..='\u{206F}' | '\u{FE00}'..='\u{FE0F}')
}

/// Every byte offset of a text where a caret may stand, the two ends included.
pub fn graphemes(text: &str) -> Vec<usize> {
    GraphemeClusterSegmenter::new().segment_str(text).collect()
}

/// Every byte offset of a text where a word starts: what follows is not white space and a word boundary
/// stands before it. For scripts written with spaces between words.
pub fn word_starts(text: &str) -> Vec<usize> {
    let bounds = WordSegmenter::new_for_non_complex_scripts(WordBreakInvariantOptions::default());
    let starts =
        |at: &usize| text.get(*at..).and_then(|rest| rest.chars().next()).is_some_and(|c| !c.is_whitespace());
    bounds.segment_str(text).filter(starts).collect()
}

/// The character asks for a new line after it.
pub fn ends_line(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\u{0B}' | '\u{0C}' | '\u{85}' | '\u{2028}' | '\u{2029}')
}

/// Characters that belong to no script take the script of what comes before them, or after at the start.
fn scripts(text: &str) -> Vec<Script> {
    let own = |script: Script| script != Script::COMMON && script != Script::INHERITED;
    let raw: Vec<Script> = text.chars().map(|c| harfrust::unicode::script(u32::from(c))).collect();
    let first = raw.iter().copied().find(|script| own(*script)).unwrap_or(Script::COMMON);
    let mut last = first;
    raw.into_iter()
        .map(|script| {
            if own(script) {
                last = script;
            }
            last
        })
        .collect()
}

fn span_at(spans: &[Span], at: usize) -> usize {
    let found = spans.partition_point(|span| span.end <= at);
    found.min(spans.len().saturating_sub(1))
}

fn chars(text: &str, spans: &[Span], levels: &[Level], graphemes: &[usize]) -> Vec<Char> {
    let scripts = scripts(text);
    let mut out: Vec<Char> = Vec::new();
    let mut each = text.char_indices().zip(scripts);
    for bounds in graphemes.windows(2) {
        let (Some(from), Some(to)) = (bounds.first().copied(), bounds.get(1).copied()) else {
            continue;
        };
        let span = span_at(spans, from);
        let inside = text.get(from..to).unwrap_or("");
        let fonts = spans.get(span).map_or(&[][..], |span| span.style.fonts.as_slice());
        let covers = |font: &Arc<Font>| inside.chars().all(|c| ignorable(c) || font.has(c));
        // Characters of no script of their own (spaces, digits, marks) stay with the font in use, so that
        // they do not split a run; letters always take the first font that has them.
        let neutral = inside.chars().all(|c| {
            let script = harfrust::unicode::script(u32::from(c));
            script == Script::COMMON || script == Script::INHERITED
        });
        let kept = out.last().filter(|last| neutral && last.span == span).map(|last| last.font);
        let kept = kept.filter(|index| fonts.get(*index).is_some_and(covers));
        let font = kept.or_else(|| fonts.iter().position(covers)).unwrap_or(0);
        let size = spans.get(span).map_or(Au::ZERO, |span| span.style.size);
        // Objects are a stretch of their own, apart from the text of any font on either side.
        let object = spans.get(span).is_some_and(|span| span.style.object.is_some());
        let kern = spans.get(span).is_none_or(|span| span.style.kern);
        let face = if object {
            (u128::MAX.saturating_sub(u128::try_from(span).unwrap_or(0)), size, kern)
        } else {
            (fonts.get(font).map_or(0, |font| font.digest()), size, kern)
        };
        for ((at, c), script) in each.by_ref() {
            let level = levels.get(at).map_or(0, Level::number);
            out.push(Char { at, c, level, script, span, font, face });
            if at.saturating_add(c.len_utf8()) >= to {
                break;
            }
        }
    }
    out
}

struct Maker<'a> {
    text: &'a str,
    spans: &'a [Span],
    graphemes: &'a [usize],
    buffer: Buffer,
    clusters: Vec<Cluster>,
    items: Vec<Item>,
}

fn shaped_font_units(value: i32) -> i64 {
    i64::from(value)
}

impl Maker<'_> {
    /// The cluster boundaries inside `[from, to)`: where the shaper says, kept only where a caret may stand.
    fn bounds(&self, from: usize, to: usize, starts: &mut Vec<usize>) {
        starts.push(from);
        starts.sort_unstable();
        starts.dedup();
        starts
            .retain(|at| *at == from || (*at > from && *at < to && self.graphemes.binary_search(at).is_ok()));
    }

    fn item(&mut self, run: &[Char]) {
        let (Some(first), Some(last)) = (run.first(), run.last()) else {
            return;
        };
        let (from, to) = (first.at, last.at.saturating_add(last.c.len_utf8()));
        let style = self.spans.get(first.span).map(|span| &span.style);
        let object = style.and_then(|style| style.object);
        let font = style.and_then(|style| style.fonts.get(first.font)).filter(|_| object.is_none());
        let font = font.map(Arc::clone);
        let size = style.map_or(Au::ZERO, |style| style.size);
        let rtl = first.level % 2 == 1;
        let mut glyphs: Vec<Glyph> = Vec::new();
        // For each glyph: the byte offset of its cluster, and the shaper's flags for that cluster.
        let mut marks: Vec<(usize, bool, bool)> = Vec::new();
        if let Some(font) = &font {
            let buffer = &mut self.buffer;
            buffer.reset();
            for c in run {
                buffer.push(u32::from(c.c), u32::try_from(c.at).unwrap_or(u32::MAX));
            }
            buffer.set_direction(if rtl { Direction::RightToLeft } else { Direction::LeftToRight });
            buffer.set_script(Some(first.script));
            buffer.set_cluster_level(ClusterLevel::MonotoneCharacters);
            let mut flags =
                BufferFlags::PRODUCE_UNSAFE_TO_CONCAT | BufferFlags::PRODUCE_SAFE_TO_INSERT_TATWEEL;
            if from == 0 {
                flags |= BufferFlags::BEGINNING_OF_TEXT;
            }
            if to >= self.text.len() {
                flags |= BufferFlags::END_OF_TEXT;
            }
            buffer.set_flags(flags);
            // What stands on either side decides how the letters at the edges join.
            buffer.set_pre_context(self.text.get(..from).unwrap_or(""));
            buffer.set_post_context(self.text.get(to..).unwrap_or(""));
            let shaper = ShaperFont::new(&font.inner);
            let unkerned = [Feature::new(Tag::new(b"kern"), 0, ..)];
            let kern = style.is_none_or(|style| style.kern);
            let options = ShapeOptions::new().features(if kern { &[] } else { &unkerned });
            if harfrust::shape(&shaper, buffer, options).is_ok() {
                for (info, place) in buffer.glyph_infos().iter().zip(buffer.glyph_positions()) {
                    glyphs.push(Glyph {
                        id: info.glyph_id,
                        advance: font.scale(shaped_font_units(place.x_advance), size),
                        dx: font.scale(shaped_font_units(place.x_offset), size),
                        dy: font.scale(shaped_font_units(place.y_offset), size),
                    });
                    let at = usize::try_from(info.cluster).unwrap_or(from);
                    marks.push((at, info.unsafe_to_break(), info.safe_to_insert_tatweel()));
                }
            }
        }
        let mut starts: Vec<usize> = marks.iter().map(|(at, ..)| *at).collect();
        if marks.is_empty() {
            // Nothing could be shaped: every place a caret may stand is its own empty cluster.
            starts.extend(run.iter().map(|c| c.at));
        }
        self.bounds(from, to, &mut starts);
        let base = self.clusters.len();
        for (index, start) in starts.iter().enumerate() {
            let end = starts.get(index.saturating_add(1)).copied().unwrap_or(to);
            let inside = self.text.get(*start..end).unwrap_or("");
            self.clusters.push(Cluster {
                start: *start,
                end,
                advance: object.map_or(Au::ZERO, |(width, _)| width),
                item: self.items.len(),
                glyphs: 0..0,
                level: first.level,
                break_before: false,
                mandatory: false,
                space: !inside.is_empty()
                    && !inside.starts_with('\t')
                    && inside.chars().all(|c| c.is_whitespace() || ignorable(c)),
                tab: inside.starts_with('\t'),
                hidden: !inside.is_empty() && inside.chars().all(|c| ignorable(c) && !c.is_whitespace()),
                unsafe_to_break: false,
                tatweel_safe: false,
            });
        }
        for (index, (at, unsafe_to_break, tatweel_safe)) in marks.iter().enumerate() {
            let within = starts.partition_point(|start| start <= at).saturating_sub(1);
            let (Some(cluster), Some(glyph)) =
                (self.clusters.get_mut(base.saturating_add(within)), glyphs.get(index))
            else {
                continue;
            };
            let known = !cluster.glyphs.is_empty();
            let low = if known { cluster.glyphs.start.min(index) } else { index };
            let high =
                if known { cluster.glyphs.end.max(index.saturating_add(1)) } else { index.saturating_add(1) };
            cluster.glyphs = low..high;
            cluster.advance = cluster.advance.plus(glyph.advance);
            cluster.unsafe_to_break |= *unsafe_to_break;
            cluster.tatweel_safe |= *tatweel_safe;
        }
        let object = object.map(|(_, height)| height);
        let under = style.map_or(Au::ZERO, |style| style.under);
        self.items.push(Item { font, size, level: first.level, glyphs, object, under });
    }
}

/// Shape one paragraph. `text` holds no paragraph break of its own.
pub fn shape(text: &str, spans: &[Span], base: Base) -> Shaped {
    let level = match base {
        Base::Ltr => Some(Level::ltr()),
        Base::Rtl => Some(Level::rtl()),
        Base::Auto => None,
    };
    let bidi = ParagraphBidiInfo::new(text, level);
    let graphemes: Vec<usize> = GraphemeClusterSegmenter::new().segment_str(text).collect();
    let all = chars(text, spans, &bidi.levels, &graphemes);
    let mut maker = Maker {
        text,
        spans,
        graphemes: &graphemes,
        buffer: Buffer::new(),
        clusters: Vec::new(),
        items: Vec::new(),
    };
    let same = |a: &Char, b: &Char| a.level == b.level && a.script == b.script && a.face == b.face;
    // A tab or a forced line end stands alone: its width is decided when the line is made.
    let alone = |c: &Char| c.c == '\t' || ends_line(c.c);
    let mut from = 0usize;
    for at in 1..=all.len() {
        let (Some(before), after) = (all.get(at.saturating_sub(1)), all.get(at)) else {
            continue;
        };
        let cut = after.is_none_or(|after| !same(before, after) || alone(before) || alone(after));
        if cut {
            maker.item(all.get(from..at).unwrap_or(&[]));
            from = at;
        }
    }
    let (mut clusters, items) = (maker.clusters, maker.items);
    for at in LineSegmenter::new_for_non_complex_scripts(LineBreakOptions::default()).segment_str(text) {
        if at == 0 || at >= text.len() {
            continue;
        }
        let found = clusters.binary_search_by(|cluster| cluster.start.cmp(&at));
        if let Some(cluster) = found.ok().and_then(|index| clusters.get_mut(index)) {
            cluster.break_before = true;
            cluster.mandatory =
                text.get(..at).and_then(|before| before.chars().next_back()).is_some_and(ends_line);
        }
    }
    let first = spans.first().and_then(|span| Some((span.style.fonts.first()?, span.style.size)));
    let strut = first.map_or((Au::ZERO, Au::ZERO), |(font, size)| (font.ascent(size), font.descent(size)));
    let strut_size = spans.first().map_or(Au::ZERO, |span| span.style.size);
    Shaped {
        clusters,
        items,
        base_level: bidi.paragraph_level.number(),
        graphemes,
        text_len: text.len(),
        strut,
        strut_size,
        tabs: crate::line::Tabs::default(),
        leads: (Au::ZERO, Au::ZERO),
    }
}

fn signed(value: i32) -> u64 {
    u64::from_le_bytes(i64::from(value).to_le_bytes())
}

impl Shaped {
    /// The places a caret may stand inside one cluster, both ends included.
    pub fn stops(&self, cluster: &Cluster) -> &[usize] {
        let from = self.graphemes.partition_point(|at| *at < cluster.start);
        let to = self.graphemes.partition_point(|at| *at <= cluster.end);
        self.graphemes.get(from..to).unwrap_or(&[])
    }

    /// Clusters drawn with the font's "no such character" glyph: text no font in the style can show.
    pub fn missing(&self) -> impl Iterator<Item = &Cluster> {
        self.clusters.iter().filter(|cluster| {
            let glyphs =
                self.items.get(cluster.item).and_then(|item| item.glyphs.get(cluster.glyphs.clone()));
            !cluster.space
                && !cluster.tab
                && glyphs.is_some_and(|glyphs| glyphs.iter().any(|glyph| glyph.id == 0))
        })
    }

    /// A digest of everything shaping decided: the same on every machine for the same fonts and text.
    pub fn digest(&self) -> u128 {
        let mut digest = Digest::new(0x41);
        digest.u64(u64::from(self.base_level)).count(self.items.len());
        for item in &self.items {
            digest.u128(item.font.as_ref().map_or(0, |font| font.digest()));
            digest.u64(signed(item.size.0)).u64(u64::from(item.level)).count(item.glyphs.len());
            for glyph in &item.glyphs {
                digest.u64(u64::from(glyph.id)).u64(signed(glyph.advance.0));
                digest.u64(signed(glyph.dx.0)).u64(signed(glyph.dy.0));
            }
        }
        digest.count(self.clusters.len());
        for cluster in &self.clusters {
            digest.count(cluster.start).count(cluster.end).u64(signed(cluster.advance.0));
            digest.count(cluster.item).count(cluster.glyphs.start).count(cluster.glyphs.end);
            let flags = [
                cluster.break_before,
                cluster.mandatory,
                cluster.space,
                cluster.tab,
                cluster.hidden,
                cluster.unsafe_to_break,
                cluster.tatweel_safe,
            ];
            digest.u64(flags.iter().fold(0, |all, flag| (all << 1) | u64::from(*flag)));
        }
        digest.finish()
    }
}
