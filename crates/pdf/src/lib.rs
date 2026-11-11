//! Pages as a PDF file: what each page's display list draws, drawn again on paper. The same glyphs at
//! the same places as on screen, with the text they stand for, so that it can be copied and searched.

use std::collections::BTreeMap;

use ed_base::Au;
use ed_display::{Color, GlyphAt, Item, List};
use krilla::Document;
use krilla::color::rgb;
use krilla::geom::{PathBuilder, Point, Rect, Size, Transform};
use krilla::image::Image;
use krilla::num::NormalizedF32;
use krilla::page::PageSettings;
use krilla::paint::Fill;
use krilla::surface::{Location, Surface};
use krilla::text::{Font, Glyph, GlyphId};

/// Where the bytes of fonts and pictures come from: the exporter fetches nothing itself.
pub struct Sources<'a> {
    /// A font file by its digest.
    pub font: &'a dyn Fn(u128) -> Option<Vec<u8>>,
    /// A picture's file by the address the document names it with: PNG, JPEG, GIF or WebP.
    pub image: &'a dyn Fn(&str) -> Option<Vec<u8>>,
}

impl core::fmt::Debug for Sources<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("Sources")
    }
}

/// Why no file was made.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum ExportError {
    /// A sheet of no size.
    Sheet,
    /// A font a page draws with is not at hand, or is not a font.
    Font(u128),
    /// The file could not be put together.
    Write(String),
}

/// A length in points.
#[allow(clippy::cast_possible_truncation, reason = "a page is far smaller than an f32 can hold exactly")]
fn pt(length: Au) -> f32 {
    (f64::from(length.0) / 64.0) as f32
}

fn fill(color: Color) -> Fill {
    let [red, green, blue, alpha] = color.0.to_be_bytes();
    let opacity = NormalizedF32::new(f32::from(alpha) / 255.0).unwrap_or(NormalizedF32::ONE);
    Fill { paint: rgb::Color::new(red, green, blue).into(), opacity, ..Fill::default() }
}

/// One glyph of a run as the PDF library wants it: where the pen goes after it, and the text it is.
/// Lengths are in parts of the text size: the library asks for them at a size of its choosing.
struct Placed {
    id: u32,
    advance: f32,
    /// Upwards from the baseline.
    rise: f32,
    range: core::ops::Range<usize>,
}

impl Glyph for Placed {
    fn glyph_id(&self) -> GlyphId {
        GlyphId::new(self.id)
    }

    fn text_range(&self) -> core::ops::Range<usize> {
        self.range.clone()
    }

    fn x_advance(&self, size: f32) -> f32 {
        self.advance * size
    }

    fn x_offset(&self, _: f32) -> f32 {
        0.0
    }

    fn y_offset(&self, size: f32) -> f32 {
        self.rise * size
    }

    fn y_advance(&self, _: f32) -> f32 {
        0.0
    }

    fn location(&self) -> Option<Location> {
        None
    }
}

/// The glyphs of a run, each with the way to the next one. `ranges` is the text of each, if known.
fn placed(glyphs: &[GlyphAt], size: Au, ranges: Option<&[(u32, u32)]>) -> Vec<Placed> {
    let em = pt(size).max(0.001);
    let mut out = Vec::new();
    for (index, glyph) in glyphs.iter().enumerate() {
        let next = glyphs.get(index.saturating_add(1)).map_or(glyph.x, |next| next.x);
        // The way to the next glyph may lead backwards: lengths as such do not go below nothing.
        let advance = pt(Au(next.0.saturating_sub(glyph.x.0))) / em;
        let range = ranges.and_then(|ranges| ranges.get(index)).map_or(0..0, |(from, to)| {
            usize::try_from(*from).unwrap_or(0)..usize::try_from(*to).unwrap_or(0)
        });
        out.push(Placed { id: glyph.id, advance, rise: -pt(glyph.y) / em, range });
    }
    out
}

struct Writer<'a> {
    sources: &'a Sources<'a>,
    fonts: BTreeMap<u128, Font>,
    images: BTreeMap<String, Option<Image>>,
}

impl Writer<'_> {
    fn font(&mut self, digest: u128) -> Result<Font, ExportError> {
        if let Some(font) = self.fonts.get(&digest) {
            return Ok(font.clone());
        }
        let bytes = (self.sources.font)(digest).ok_or(ExportError::Font(digest))?;
        let font = Font::new(bytes.into(), 0).ok_or(ExportError::Font(digest))?;
        self.fonts.insert(digest, font.clone());
        Ok(font)
    }

    /// A picture by its address; `None` if its file is not at hand or is no picture.
    fn image(&mut self, src: &str) -> Option<Image> {
        if let Some(image) = self.images.get(src) {
            return image.clone();
        }
        let image = (self.sources.image)(src).and_then(|bytes| {
            let read: fn(krilla::Data, bool) -> Result<Image, String> = match bytes.get(..4) {
                Some([0x89, b'P', b'N', b'G']) => Image::from_png,
                Some([0xFF, 0xD8, ..]) => Image::from_jpeg,
                Some([b'G', b'I', b'F', _]) => Image::from_gif,
                Some([b'R', b'I', b'F', b'F']) => Image::from_webp,
                _ => return None,
            };
            read(bytes.into(), true).ok()
        });
        self.images.insert(src.to_owned(), image.clone());
        image
    }

    fn page(&mut self, list: &List, surface: &mut Surface<'_>) -> Result<(), ExportError> {
        for (index, item) in list.items.iter().enumerate() {
            match item {
                Item::Fill { rect, color } => {
                    let (width, height) = (pt(rect.width), pt(rect.height));
                    let shape = Rect::from_xywh(pt(rect.x), pt(rect.y), width, height);
                    let mut path = PathBuilder::new();
                    if let Some(shape) = shape.filter(|_| width > 0.0 && height > 0.0) {
                        path.push_rect(shape);
                    }
                    if let Some(path) = path.finish() {
                        surface.set_fill(Some(fill(*color)));
                        surface.draw_path(&path);
                    }
                }
                Item::Glyphs { font, size, color, x, y, glyphs } => {
                    let font = self.font(*font)?;
                    let known = list.text_of(index);
                    let run = placed(glyphs, *size, known.map(|known| known.ranges.as_slice()));
                    let first = glyphs.first().map_or(Au::ZERO, |glyph| glyph.x);
                    let start = Point::from_xy(pt(*x) + pt(first), pt(*y));
                    surface.set_fill(Some(fill(*color)));
                    surface.draw_glyphs(
                        start,
                        &run,
                        font,
                        known.map_or("", |known| &known.text),
                        pt(*size),
                        false,
                    );
                }
                Item::Image { src, rect } => {
                    let size = Size::from_wh(pt(rect.width), pt(rect.height));
                    if let (Some(image), Some(size)) = (self.image(src), size) {
                        surface.push_transform(&Transform::from_translate(pt(rect.x), pt(rect.y)));
                        surface.draw_image(image, size);
                        surface.pop();
                    }
                }
            }
        }
        Ok(())
    }
}

/// The pages as one PDF file, each on a sheet of `width` by `height`. A picture whose file is not at
/// hand is left out; a font that is not at hand is an error.
pub fn export(pages: &[List], width: Au, height: Au, sources: &Sources<'_>) -> Result<Vec<u8>, ExportError> {
    let settings = PageSettings::from_wh(pt(width), pt(height)).ok_or(ExportError::Sheet)?;
    let mut writer = Writer { sources, fonts: BTreeMap::new(), images: BTreeMap::new() };
    let mut document = Document::new();
    for list in pages {
        let mut page = document.start_page_with(settings.clone());
        let mut surface = page.surface();
        writer.page(list, &mut surface)?;
        surface.finish();
        page.finish();
    }
    document.finish().map_err(|error| ExportError::Write(format!("{error:?}")))
}
