//! Pages as a PDF file: what each page's display list draws, drawn again on paper. The same glyphs at
//! the same places as on screen, with the text they stand for, so that it can be copied and searched.

mod ink;

use core::ops::Range;
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

use ed_base::Au;
use ed_display::{Color, GlyphAt, Item, List};
use krilla::Document;
use krilla::action::{Action, LinkAction};
use krilla::annotation::{Annotation, LinkAnnotation, Target};
use krilla::color::rgb;
use krilla::destination::XyzDestination;
use krilla::geom::{PathBuilder, Point, Rect, Size, Transform};
use krilla::image::Image;
use krilla::num::NormalizedF32;
use krilla::outline::{Outline, OutlineNode};
use krilla::page::PageSettings;
use krilla::paint::{Fill, LineJoin, Stroke};
use krilla::surface::{Location, Surface};
use krilla::text::{Font, Glyph, GlyphId};

/// Where the bytes of fonts and pictures come from: the exporter fetches nothing itself.
pub struct Sources<'a> {
    /// A font file by its digest.
    pub font: &'a dyn Fn(u128) -> Option<Vec<u8>>,
    /// The weight that font's file is read at, where it holds many weights and another than the
    /// one it starts from is meant (`ed_text::Font::weight`).
    pub weight: &'a dyn Fn(u128) -> Option<u16>,
    /// For a font that is another one drawn heavier or slanted — a family with no bold or italic
    /// file (`ed_text::Font::look`) — that font's digest, whether heavier, whether slanted.
    /// `font` and `weight` are asked for that font, never for this one.
    pub styled: &'a dyn Fn(u128) -> Option<(u128, bool, bool)>,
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

/// How much thicker a font drawn heavier is, as a part of its size: a line of this width around
/// each glyph, as browsers thicken a font that has no bold.
const HEAVIER: f32 = 1.0 / 28.0;

/// How far a slanted font leans to the right for each unit it rises.
const SLANT: f32 = 0.2;

/// The line drawn around the glyphs of a font drawn heavier, in the colour they are filled with.
fn thickening(color: Color, size: f32) -> Stroke {
    let Fill { paint, opacity, .. } = fill(color);
    Stroke { paint, opacity, width: size * HEAVIER, line_join: LineJoin::Round, ..Stroke::default() }
}

struct Writer<'a> {
    sources: &'a Sources<'a>,
    fonts: BTreeMap<u128, Font>,
    images: BTreeMap<String, Option<Image>>,
    /// Glyphs the file already says the text of: only such a glyph may lead a word told whole.
    seen: BTreeSet<(u128, u32)>,
}

impl Writer<'_> {
    fn font(&mut self, digest: u128) -> Result<Font, ExportError> {
        if let Some(font) = self.fonts.get(&digest) {
            return Ok(font.clone());
        }
        let bytes = (self.sources.font)(digest).ok_or(ExportError::Font(digest))?;
        let font = match (self.sources.weight)(digest) {
            Some(weight) => {
                let at = [(krilla::text::Tag::new(b"wght"), f32::from(weight))];
                Font::new_variable(bytes.into(), 0, &at)
            }
            None => Font::new(bytes.into(), 0),
        };
        let font = font.ok_or(ExportError::Font(digest))?;
        self.fonts.insert(digest, font.clone());
        Ok(font)
    }

    /// The text of each glyph, a word with a gap inside told as one (`ActualText`) once its glyphs were told before.
    fn kept_whole<'k>(
        &mut self,
        font: u128,
        glyphs: &[GlyphAt],
        known: &'k ed_display::RunText,
    ) -> (Vec<(u32, u32)>, Cow<'k, str>) {
        let (mut ranges, mut text) = (known.ranges.clone(), Cow::Borrowed(&*known.text));
        let mut told = 0;
        for (from, to) in &known.whole {
            let (from, to) = (usize::try_from(*from).unwrap_or(0), usize::try_from(*to).unwrap_or(0));
            self.tell(font, glyphs, &ranges, told..from);
            told = told.max(to);
            let (Some(word), Some(texts)) = (glyphs.get(from..to), ranges.get_mut(from..to)) else {
                continue;
            };
            // Readers without `ActualText` read each glyph by the text the file told for it before.
            if !word.iter().all(|glyph| self.seen.contains(&(font, glyph.id))) {
                told = from;
                continue;
            }
            let start = texts.iter().map(|range| range.0).min().unwrap_or(0);
            let end = texts.iter().map(|range| range.1).max().unwrap_or(0);
            let backwards = texts.first().zip(texts.last()).is_some_and(|(first, last)| first.0 > last.0);
            let said = usize::try_from(start)
                .ok()
                .zip(usize::try_from(end).ok())
                .and_then(|(s, e)| known.text.get(s..e));
            match said.filter(|_| backwards) {
                // Readers lay a word's told letters out from the left, as right-to-left glyphs are drawn.
                Some(said) => {
                    let from = u32::try_from(text.len()).unwrap_or(u32::MAX);
                    text.to_mut().extend(backwards_by_letter(said));
                    texts.fill((from, u32::try_from(text.len()).unwrap_or(u32::MAX)));
                }
                None => texts.fill((start, end)),
            }
        }
        self.tell(font, glyphs, &ranges, told..glyphs.len());
        (ranges, text)
    }

    /// The glyphs whose text the file tells, being the first of theirs.
    fn tell(&mut self, font: u128, glyphs: &[GlyphAt], ranges: &[(u32, u32)], which: Range<usize>) {
        for at in which {
            let first = at == 0 || ranges.get(at) != ranges.get(at.saturating_sub(1));
            if let Some(glyph) = glyphs.get(at).filter(|_| first) {
                self.seen.insert((font, glyph.id));
            }
        }
    }

    /// A picture by its address; `None` if its file is not at hand or is no picture.
    fn image(&mut self, src: &str) -> Option<Image> {
        if let Some(image) = self.images.get(src) {
            return image.clone();
        }
        let image = (self.sources.image)(src).and_then(|bytes| {
            let read: fn(krilla::Data, bool) -> Result<Image, String> = match bytes.get(..4) {
                Some([0x89, b'P', b'N', b'G']) => {
                    let pixels = ink::extend(&bytes).unwrap_or(bytes);
                    return Image::from_png(pixels.into(), true).ok();
                }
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
                    let (of, heavy, slanted) = (self.sources.styled)(*font).unwrap_or((*font, false, false));
                    let font = self.font(of)?;
                    let known = list.text_of(index);
                    let (ranges, text) = match known {
                        Some(known) => {
                            let (ranges, text) = self.kept_whole(of, glyphs, known);
                            (Some(ranges), text)
                        }
                        None => (None, Cow::Borrowed("")),
                    };
                    let run = placed(glyphs, *size, ranges.as_deref());
                    let first = glyphs.first().map_or(Au::ZERO, |glyph| glyph.x);
                    let start = Point::from_xy(pt(*x) + pt(first), pt(*y));
                    surface.set_fill(Some(fill(*color)));
                    // Heavier is the same glyphs once, filled and drawn around; slanted is the
                    // run leaning about its baseline. The text is in the file once either way.
                    surface.set_stroke(heavy.then(|| thickening(*color, pt(*size))));
                    if slanted {
                        let lean = Transform::from_row(1.0, 0.0, -SLANT, 1.0, SLANT * pt(*y), 0.0);
                        surface.push_transform(&lean);
                    }
                    surface.draw_glyphs(start, &run, font, &text, pt(*size), false);
                    if slanted {
                        surface.pop();
                    }
                    surface.set_stroke(None);
                }
                Item::Image { src, rect } => {
                    if let Some(image) = self.image(src) {
                        // A picture keeps its own shape inside its box, in its middle: a signature drawn wider
                        // than its box is not stretched out of it.
                        let (wide, tall) = (pt(rect.width), pt(rect.height));
                        let side = |pixels: u32| f32::from(u16::try_from(pixels).unwrap_or(u16::MAX));
                        let (iw, ih) = image.size();
                        let (iw, ih) = (side(iw), side(ih));
                        let scale = if iw <= 0.0 || ih <= 0.0 { 1.0 } else { f32::min(wide / iw, tall / ih) };
                        let (w, h) =
                            if iw <= 0.0 || ih <= 0.0 { (wide, tall) } else { (iw * scale, ih * scale) };
                        if let Some(size) = Size::from_wh(w, h) {
                            let at = Transform::from_translate(
                                pt(rect.x) + (wide - w) / 2.0,
                                pt(rect.y) + (tall - h) / 2.0,
                            );
                            surface.push_transform(&at);
                            surface.draw_image(image, size);
                            surface.pop();
                        }
                    }
                }
            }
        }
        Ok(())
    }
}

/// What a file has besides what its pages draw: places that lead somewhere when clicked, and the
/// titles its reader lists beside the pages.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Marks {
    /// What the document is called, as its reader's window and a search of files show it.
    pub title: Option<String>,
    /// Who wrote it.
    pub author: Option<String>,
    pub links: Vec<Link>,
    /// In reading order.
    pub titles: Vec<Title>,
}

/// A box on a page that leads to an address.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Link {
    pub page: usize,
    pub rect: ed_display::Rect,
    pub address: String,
}

/// A title: its level counted from one, its words, and where on which page it stands.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Title {
    pub level: u8,
    pub text: String,
    pub page: usize,
    pub y: Au,
}

/// The titles from one level down, as the outline's entries: each holds those under it.
fn outline(titles: &mut core::iter::Peekable<core::slice::Iter<'_, Title>>, level: u8) -> Vec<OutlineNode> {
    let mut found = Vec::new();
    while let Some(title) = titles.next_if(|title| title.level >= level) {
        let place = XyzDestination::new(title.page, Point::from_xy(0.0, pt(title.y)));
        let mut node = OutlineNode::new(title.text.clone(), place);
        for under in outline(titles, title.level.saturating_add(1)) {
            node.push_child(under);
        }
        found.push(node);
    }
    found
}

/// The pages as one PDF file, each on a sheet of `width` by `height`. A picture whose file is not at
/// hand is left out; a font that is not at hand is an error.
pub fn export(pages: &[List], width: Au, height: Au, sources: &Sources<'_>) -> Result<Vec<u8>, ExportError> {
    export_with(pages, width, height, sources, &Marks::default())
}

/// As [`export`], with the places that lead somewhere and the titles for the reader's outline.
pub fn export_with(
    pages: &[List],
    width: Au,
    height: Au,
    sources: &Sources<'_>,
    marks: &Marks,
) -> Result<Vec<u8>, ExportError> {
    export_sized(pages, &vec![(width, height); pages.len()], sources, marks)
}

/// A text's letters last to first, each with the marks set on it.
fn backwards_by_letter(text: &str) -> impl Iterator<Item = char> + '_ {
    let starts = text.char_indices().filter(|(_, c)| !marks(*c)).map(|(at, _)| at);
    let ends = starts.clone().skip(1).chain([text.len()]);
    let letters: Vec<&str> = starts.zip(ends).filter_map(|(from, to)| text.get(from..to)).collect();
    letters.into_iter().rev().flat_map(str::chars)
}

/// Whether a character is a mark set on the letter before it, as the scripts the editor sets have them.
fn marks(c: char) -> bool {
    matches!(c, '\u{300}'..='\u{36f}' | '\u{591}'..='\u{5c7}' | '\u{610}'..='\u{61a}' | '\u{64b}'..='\u{65f}' | '\u{670}' | '\u{6d6}'..='\u{6ed}' | '\u{8d3}'..='\u{8ff}' | '\u{200c}' | '\u{200d}' | '\u{fe00}'..='\u{fe0f}' | '\u{fe20}'..='\u{fe2f}')
}

/// As [`export_with`], each page as large as `sizes` says for it — its width and its height;
/// a page with no size said is as large as the first.
pub fn export_sized(
    pages: &[List],
    sizes: &[(Au, Au)],
    sources: &Sources<'_>,
    marks: &Marks,
) -> Result<Vec<u8>, ExportError> {
    let sheet = |number: usize| {
        let (width, height) =
            sizes.get(number).or_else(|| sizes.first()).copied().ok_or(ExportError::Sheet)?;
        PageSettings::from_wh(pt(width), pt(height)).ok_or(ExportError::Sheet)
    };
    let mut writer =
        Writer { sources, fonts: BTreeMap::new(), images: BTreeMap::new(), seen: BTreeSet::new() };
    let mut document = Document::new();
    for (number, list) in pages.iter().enumerate() {
        let mut page = document.start_page_with(sheet(number)?);
        let mut surface = page.surface();
        writer.page(list, &mut surface)?;
        surface.finish();
        for link in marks.links.iter().filter(|link| link.page == number) {
            let (at, size) = (link.rect, (pt(link.rect.width), pt(link.rect.height)));
            let Some(rect) = Rect::from_xywh(pt(at.x), pt(at.y), size.0, size.1) else { continue };
            let leads = Target::Action(Action::Link(LinkAction::new(link.address.clone())));
            page.add_annotation(Annotation::new_link(LinkAnnotation::new(rect, leads), None));
        }
        page.finish();
    }
    let said = |said: &Option<String>| said.clone().filter(|said| !said.trim().is_empty());
    let (title, author) = (said(&marks.title), said(&marks.author));
    if title.is_some() || author.is_some() {
        let mut about = krilla::metadata::Metadata::new();
        if let Some(title) = title {
            about = about.title(title);
        }
        if let Some(author) = author {
            about = about.authors(vec![author]);
        }
        document.set_metadata(about);
    }
    let shown: Vec<Title> = marks.titles.iter().filter(|title| title.page < pages.len()).cloned().collect();
    if !shown.is_empty() {
        let mut tree = Outline::new();
        for node in outline(&mut shown.iter().peekable(), 0) {
            tree.push_child(node);
        }
        document.set_outline(tree);
    }
    document.finish().map_err(|error| ExportError::Write(format!("{error:?}")))
}
