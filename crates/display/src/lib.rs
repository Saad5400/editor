//! What to draw on one page, as plain data. Names no node type and reads no font: a glyph is a number in
//! a font known by the digest of its file.

mod wire;

use std::sync::Arc;

use ed_base::{Au, Digest};

pub use wire::{VERSION, decode, encode};

/// Red, green, blue and opacity, one byte each, in that order from the highest byte down.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Color(pub u32);

impl Color {
    pub const BLACK: Self = Self(0x0000_00FF);
}

/// A box on the page: `x` from the left edge of the sheet, `y` down from its top.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Rect {
    pub x: Au,
    pub y: Au,
    pub width: Au,
    pub height: Au,
}

/// One glyph and where its origin sits, measured from the origin of the run it belongs to: `x` to the
/// right, `y` downwards.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct GlyphAt {
    pub id: u32,
    pub x: Au,
    pub y: Au,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Item {
    /// Glyphs of one font at one size and colour. The run's origin lies on the baseline.
    Glyphs { font: u128, size: Au, color: Color, x: Au, y: Au, glyphs: Vec<GlyphAt> },
    /// A filled box.
    Fill { rect: Rect, color: Color },
    /// A picture, known by where it is fetched from, stretched over a box. The engine never sees its
    /// bytes.
    Image { src: Arc<str>, rect: Rect },
}

/// The text a run of glyphs stands for: what a reader of the page can copy and search. Not needed to
/// draw the page, not part of its bytes for the shell and not part of its digest.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct RunText {
    /// Which item of the list, a run of glyphs, this is the text of.
    pub item: usize,
    /// The whole text the run was shaped from.
    pub text: Arc<str>,
    /// For each glyph of the run, in the run's order, the bytes of `text` it stands for.
    pub ranges: Vec<(u32, u32)>,
    /// Glyphs of the run, from and to, of words a gap inside would part for a reader of the page.
    pub whole: Vec<(u32, u32)>,
}

/// Everything drawn on one page, in the order it is drawn.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct List {
    pub items: Vec<Item>,
    /// The text of the runs of glyphs that have one, in the order of the items.
    pub texts: Vec<RunText>,
    /// Click targets in view-only text. They stay in the viewer, outside page bytes and digests.
    pub targets: Vec<(Rect, u32)>,
}

fn signed(value: Au) -> u64 {
    u64::from_le_bytes(i64::from(value.0).to_le_bytes())
}

impl List {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push(&mut self, item: Item) {
        self.items.push(item);
    }

    /// Add a run of glyphs with the text it stands for, and the words of it to keep whole.
    pub fn push_run(&mut self, item: Item, text: &Arc<str>, ranges: Vec<(u32, u32)>, whole: Vec<(u32, u32)>) {
        self.texts.push(RunText { item: self.items.len(), text: Arc::clone(text), ranges, whole });
        self.items.push(item);
    }

    /// The text of an item, if it is a run of glyphs that has one.
    pub fn text_of(&self, item: usize) -> Option<&RunText> {
        let at = self.texts.binary_search_by_key(&item, |text| text.item).ok()?;
        self.texts.get(at)
    }

    /// A digest of everything drawn: the same on every machine for the same page.
    pub fn digest(&self) -> u128 {
        let mut digest = Digest::new(0x50);
        digest.count(self.items.len());
        for item in &self.items {
            match item {
                Item::Glyphs { font, size, color, x, y, glyphs } => {
                    digest.u64(1).u128(*font).u64(signed(*size)).u64(u64::from(color.0));
                    digest.u64(signed(*x)).u64(signed(*y)).count(glyphs.len());
                    for glyph in glyphs {
                        digest.u64(u64::from(glyph.id)).u64(signed(glyph.x)).u64(signed(glyph.y));
                    }
                }
                Item::Fill { rect, color } => {
                    digest.u64(2).u64(signed(rect.x)).u64(signed(rect.y));
                    digest.u64(signed(rect.width)).u64(signed(rect.height)).u64(u64::from(color.0));
                }
                Item::Image { src, rect } => {
                    digest.u64(3).count(src.len()).bytes(src.as_bytes());
                    digest.u64(signed(rect.x)).u64(signed(rect.y));
                    digest.u64(signed(rect.width)).u64(signed(rect.height));
                }
            }
        }
        digest.finish()
    }
}
