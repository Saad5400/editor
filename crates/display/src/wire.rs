//! The list as bytes for the shell: 32-bit little-endian words throughout, so it can be read in place.
//!
//! `magic, version, fonts, items`, then 4 words per font (its digest, low word first), then the items.
//! Glyphs: `1, font index, size, colour, x, y, count`, then `id, x, y` per glyph.
//! Fill: `2, x, y, width, height, colour`.

use ed_base::Au;

use crate::{Color, GlyphAt, Item, List, Rect};

const MAGIC: u32 = 0x4C44_4445;
pub const VERSION: u32 = 1;
const GLYPHS: u32 = 1;
const FILL: u32 = 2;

struct Out(Vec<u8>);

impl Out {
    fn word(&mut self, value: u32) {
        self.0.extend_from_slice(&value.to_le_bytes());
    }

    fn count(&mut self, value: usize) {
        self.word(u32::try_from(value).unwrap_or(u32::MAX));
    }

    fn au(&mut self, value: Au) {
        self.0.extend_from_slice(&value.0.to_le_bytes());
    }
}

pub fn encode(list: &List) -> Vec<u8> {
    let mut fonts: Vec<u128> = Vec::new();
    for item in &list.items {
        if let Item::Glyphs { font, .. } = item
            && !fonts.contains(font)
        {
            fonts.push(*font);
        }
    }
    let mut out = Out(Vec::new());
    out.word(MAGIC);
    out.word(VERSION);
    out.count(fonts.len());
    out.count(list.items.len());
    for font in &fonts {
        out.0.extend_from_slice(&font.to_le_bytes());
    }
    for item in &list.items {
        match item {
            Item::Glyphs { font, size, color, x, y, glyphs } => {
                out.word(GLYPHS);
                out.count(fonts.iter().position(|found| found == font).unwrap_or(0));
                out.au(*size);
                out.word(color.0);
                out.au(*x);
                out.au(*y);
                out.count(glyphs.len());
                for glyph in glyphs {
                    out.word(glyph.id);
                    out.au(glyph.x);
                    out.au(glyph.y);
                }
            }
            Item::Fill { rect, color } => {
                out.word(FILL);
                out.au(rect.x);
                out.au(rect.y);
                out.au(rect.width);
                out.au(rect.height);
                out.word(color.0);
            }
        }
    }
    out.0
}

struct In<'a>(&'a [u8]);

impl In<'_> {
    fn word(&mut self) -> Option<u32> {
        let (head, rest) = self.0.split_first_chunk::<4>()?;
        self.0 = rest;
        Some(u32::from_le_bytes(*head))
    }

    fn au(&mut self) -> Option<Au> {
        let (head, rest) = self.0.split_first_chunk::<4>()?;
        self.0 = rest;
        Some(Au(i32::from_le_bytes(*head)))
    }

    fn wide(&mut self) -> Option<u128> {
        let (head, rest) = self.0.split_first_chunk::<16>()?;
        self.0 = rest;
        Some(u128::from_le_bytes(*head))
    }

    /// A count that the bytes left could hold, each thing counted taking at least `each` bytes.
    fn count(&mut self, each: usize) -> Option<usize> {
        let count = usize::try_from(self.word()?).ok()?;
        (count.checked_mul(each)? <= self.0.len()).then_some(count)
    }
}

/// `None` unless the bytes are exactly one list of this version.
pub fn decode(bytes: &[u8]) -> Option<List> {
    let mut input = In(bytes);
    if input.word()? != MAGIC || input.word()? != VERSION {
        return None;
    }
    let fonts = usize::try_from(input.word()?).ok()?;
    let items = input.count(4)?;
    if fonts.checked_mul(16)? > input.0.len() {
        return None;
    }
    let fonts = (0..fonts).map(|_| input.wide()).collect::<Option<Vec<_>>>()?;
    let mut list = List::new();
    for _ in 0..items {
        let item = match input.word()? {
            GLYPHS => {
                let font = *fonts.get(usize::try_from(input.word()?).ok()?)?;
                let (size, color) = (input.au()?, Color(input.word()?));
                let (x, y) = (input.au()?, input.au()?);
                let count = input.count(12)?;
                let glyph =
                    |input: &mut In<'_>| Some(GlyphAt { id: input.word()?, x: input.au()?, y: input.au()? });
                let glyphs = (0..count).map(|_| glyph(&mut input)).collect::<Option<Vec<_>>>()?;
                Item::Glyphs { font, size, color, x, y, glyphs }
            }
            FILL => {
                let rect = Rect { x: input.au()?, y: input.au()?, width: input.au()?, height: input.au()? };
                Item::Fill { rect, color: Color(input.word()?) }
            }
            _ => return None,
        };
        list.push(item);
    }
    input.0.is_empty().then_some(list)
}
