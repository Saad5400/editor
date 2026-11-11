//! The list as bytes for the shell: 32-bit little-endian words throughout, so it can be read in place.
//!
//! `magic, version, fonts, images, items`, then 4 words per font (its digest, low word first), then per
//! image where it is fetched from (its length in bytes, the bytes, zeros up to a whole word), then the
//! items.
//! Glyphs: `1, font index, size, colour, x, y, count`, then `id, x, y` per glyph.
//! Fill: `2, x, y, width, height, colour`.
//! Image: `3, image index, x, y, width, height`.

use std::sync::Arc;

use ed_base::Au;

use crate::{Color, GlyphAt, Item, List, Rect};

const MAGIC: u32 = 0x4C44_4445;
pub const VERSION: u32 = 2;
const GLYPHS: u32 = 1;
const FILL: u32 = 2;
const IMAGE: u32 = 3;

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
    let mut images: Vec<&Arc<str>> = Vec::new();
    for item in &list.items {
        if let Item::Image { src, .. } = item
            && !images.contains(&src)
        {
            images.push(src);
        }
    }
    let mut out = Out(Vec::new());
    out.word(MAGIC);
    out.word(VERSION);
    out.count(fonts.len());
    out.count(images.len());
    out.count(list.items.len());
    for font in &fonts {
        out.0.extend_from_slice(&font.to_le_bytes());
    }
    for src in &images {
        out.count(src.len());
        out.0.extend_from_slice(src.as_bytes());
        while !out.0.len().is_multiple_of(4) {
            out.0.push(0);
        }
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
            Item::Image { src, rect } => {
                out.word(IMAGE);
                out.count(images.iter().position(|found| *found == src).unwrap_or(0));
                out.au(rect.x);
                out.au(rect.y);
                out.au(rect.width);
                out.au(rect.height);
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

    /// A string: its length in bytes, the bytes, and zeros up to a whole word, which must be zeros.
    fn text(&mut self) -> Option<Arc<str>> {
        let len = usize::try_from(self.word()?).ok()?;
        let padded = len.div_ceil(4).checked_mul(4)?;
        let (data, rest) = self.0.split_at_checked(padded)?;
        self.0 = rest;
        let (text, padding) = data.split_at_checked(len)?;
        padding.iter().all(|byte| *byte == 0).then_some(())?;
        core::str::from_utf8(text).ok().map(Arc::from)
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
    let images = usize::try_from(input.word()?).ok()?;
    let items = input.count(4)?;
    if fonts.checked_mul(16)? > input.0.len() {
        return None;
    }
    let fonts = (0..fonts).map(|_| input.wide()).collect::<Option<Vec<_>>>()?;
    if images.checked_mul(4)? > input.0.len() {
        return None;
    }
    let images = (0..images).map(|_| input.text()).collect::<Option<Vec<Arc<str>>>>()?;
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
            IMAGE => {
                let src = Arc::clone(images.get(usize::try_from(input.word()?).ok()?)?);
                let rect = Rect { x: input.au()?, y: input.au()?, width: input.au()?, height: input.au()? };
                Item::Image { src, rect }
            }
            _ => return None,
        };
        list.push(item);
    }
    input.0.is_empty().then_some(list)
}
