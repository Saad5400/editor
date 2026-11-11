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

/// Everything drawn on one page, in the order it is drawn.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct List {
    pub items: Vec<Item>,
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
