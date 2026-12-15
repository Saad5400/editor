//! One font file, known by the digest of its bytes.

use core::fmt;
use std::sync::Arc;

use ed_base::Au;
use ed_base::Digest;

/// A font, read once. Two fonts with the same bytes — and, of a file of many weights, at the same
/// weight — have the same digest on every machine.
pub struct Font {
    pub(crate) inner: harfrust::Font,
    digest: u128,
    /// The weight a file of many weights is read at, where one was asked for.
    weight: Option<u16>,
    /// The font this one is drawn from, heavier or slanted, where it is not a file's own.
    styled: Option<Styled>,
    units_per_em: i64,
    ascent: i64,
    descent: i64,
    gap: i64,
}

impl fmt::Debug for Font {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Font({:032x})", self.digest)
    }
}

/// A font drawn other than its file says: the font it is, and what whoever draws it adds. Its
/// glyphs, their widths and its line measures are that font's, so no line breaks elsewhere.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Styled {
    /// The digest of the font whose glyphs are drawn.
    pub of: u128,
    /// Drawn thicker: the bold of a family that has no bold file.
    pub heavy: bool,
    /// Drawn leaning: the italic of a family that has no italic file.
    pub slanted: bool,
}

impl PartialEq for Font {
    fn eq(&self, other: &Self) -> bool {
        self.digest == other.digest
    }
}

impl Eq for Font {}

/// Whole font units from a 48.16 fixed-point number.
fn units(bits: i64) -> i64 {
    bits >> 16
}

impl Font {
    /// `None` if the bytes are not a font this engine reads.
    pub fn new(bytes: Vec<u8>) -> Option<Arc<Self>> {
        Self::at_weight(bytes, None)
    }

    /// The weights a font file holds, where it holds many in one: the lightest, the one it starts
    /// from and the heaviest (400 is regular, 700 bold). `None` for a file of one weight, or what
    /// is no font.
    pub fn weights(bytes: &[u8]) -> Option<(u16, u16, u16)> {
        let font = harfrust::Font::new(bytes.to_vec(), 0)?;
        let axis = font.axes().get_by_tag(harfrust::Tag::new(b"wght"))?;
        let whole = |value: f32| {
            #[allow(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "a weight between 1 and 1000"
            )]
            let weight = value.clamp(1.0, 1000.0).round() as u16;
            weight
        };
        // A file may say its heaviest before its lightest: the two are read in their order.
        let (one, other) = (whole(axis.min_value()), whole(axis.max_value()));
        Some((one.min(other), whole(axis.default_value()), one.max(other)))
    }

    /// As [`Font::new`], a file of many weights read at `weight` — held to what the file has — and
    /// not at the one it starts from. A file of one weight is itself, whatever is asked.
    pub fn at_weight(bytes: Vec<u8>, weight: Option<u16>) -> Option<Arc<Self>> {
        let weight = weight.and_then(|asked| {
            let (lightest, usual, heaviest) = Self::weights(&bytes)?;
            let held = asked.clamp(lightest, heaviest);
            (held != usual).then_some(held)
        });
        let mut digest = Digest::new(0x40);
        digest.bytes(&bytes);
        if let Some(weight) = weight {
            digest.u64(u64::from(weight));
        }
        let digest = digest.finish();
        let inner = harfrust::Font::new(bytes, 0)?;
        let inner = match weight {
            Some(weight) => inner.instance_builder().variations([("wght", f32::from(weight))]).build(),
            None => inner,
        };
        let metrics = inner.metrics();
        // The font says which of its two sets of line measures to use; fall back to the one it has.
        let (typo, hhea) = (metrics.typo_line, metrics.hhea_line);
        let line = if metrics.use_typo_metrics { typo.or(hhea) } else { hhea.or(typo) }?;
        Some(Arc::new(Self {
            digest,
            weight,
            styled: None,
            units_per_em: i64::from(metrics.units_per_em),
            ascent: units(line.ascender.to_bits()),
            descent: units(line.descender.to_bits()).saturating_neg(),
            gap: units(line.line_gap.to_bits()),
            inner,
        }))
    }

    pub fn digest(&self) -> u128 {
        self.digest
    }

    /// The weight this font's file is read at, where it holds many and another than the one it
    /// starts from was asked for: what whoever writes the font into a file must ask for too.
    pub fn weight(&self) -> Option<u16> {
        self.weight
    }

    /// This font drawn heavier, slanted or both: a font of its own digest with the same glyphs
    /// and measures, for a family that has no bold or italic file. Itself where neither is asked.
    pub fn styled(self: &Arc<Self>, heavy: bool, slanted: bool) -> Arc<Self> {
        if !heavy && !slanted {
            return Arc::clone(self);
        }
        let of = self.styled.map_or(self.digest, |styled| styled.of);
        let heavy = heavy || self.styled.is_some_and(|styled| styled.heavy);
        let slanted = slanted || self.styled.is_some_and(|styled| styled.slanted);
        let mut digest = Digest::new(0x41);
        digest.u128(of);
        digest.u64(u64::from(heavy) | u64::from(slanted) << 1);
        Arc::new(Self {
            inner: self.inner.clone(),
            digest: digest.finish(),
            weight: self.weight,
            styled: Some(Styled { of, heavy, slanted }),
            units_per_em: self.units_per_em,
            ascent: self.ascent,
            descent: self.descent,
            gap: self.gap,
        })
    }

    /// What whoever draws this font adds to its glyphs, where it is one made by [`Font::styled`].
    pub fn look(&self) -> Option<Styled> {
        self.styled
    }

    /// Whether the font has a glyph for the character.
    pub fn has(&self, c: char) -> bool {
        self.inner.charmap().map_unicode(c).is_some()
    }

    /// A length in font units at a font size, rounded to the nearest whole unit, halves upwards. The one
    /// rounding rule of the text engine.
    pub fn scale(&self, font_units: i64, size: Au) -> Au {
        let per_em = self.units_per_em.max(1);
        let twice = font_units.saturating_mul(i64::from(size.0)).saturating_mul(2);
        let rounded = twice.saturating_add(per_em).div_euclid(per_em.saturating_mul(2));
        Au(i32::try_from(rounded).unwrap_or(if rounded < 0 { i32::MIN } else { i32::MAX }))
    }

    /// Height above the baseline at a font size.
    pub fn ascent(&self, size: Au) -> Au {
        self.scale(self.ascent, size)
    }

    /// Depth below the baseline at a font size, as a positive length.
    pub fn descent(&self, size: Au) -> Au {
        self.scale(self.descent, size)
    }

    /// Extra room the font asks for between lines.
    pub fn line_gap(&self, size: Au) -> Au {
        self.scale(self.gap, size)
    }

    /// How far the pen moves after a glyph as its font says, before shaping: its width to a reader of a PDF.
    pub fn advance(&self, glyph: u32, size: Au) -> Au {
        let advance = self.inner.glyph_metrics().h_advance_exact(harfrust::GlyphId::new(glyph));
        self.scale(units(advance.to_bits()), size)
    }
}

/// One step of a glyph's outline: the points it names, x then y, in font units with y upwards. A curve
/// names its control points before its end.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Seg {
    Move([f32; 2]),
    Line([f32; 2]),
    Quad([f32; 4]),
    Cubic([f32; 6]),
    Close,
}

impl Seg {
    pub fn numbers(&self) -> &[f32] {
        match self {
            Self::Move(at) | Self::Line(at) => at,
            Self::Quad(at) => at,
            Self::Cubic(at) => at,
            Self::Close => &[],
        }
    }
}

impl Font {
    pub fn units_per_em(&self) -> u32 {
        u32::try_from(self.units_per_em).unwrap_or(0)
    }

    /// The shape of a glyph, for whoever draws it. Empty for a glyph without ink or one the font does not
    /// have.
    pub fn outline(&self, glyph: u32) -> Vec<Seg> {
        use harfrust::font::glyph::outline::{DrawMemory, DrawOptions, PathElement};
        let mut path: Vec<PathElement> = Vec::new();
        let drawn = self
            .inner
            .outline_glyphs()
            .get(harfrust::GlyphId::new(glyph))
            .map(|found| found.draw(&DrawOptions::new(), DrawMemory::Scratch, &mut path));
        if !matches!(drawn, Some(Ok(_))) {
            return Vec::new();
        }
        let seg = |element: &PathElement| match *element {
            PathElement::MoveTo { x, y } => Seg::Move([x, y]),
            PathElement::LineTo { x, y } => Seg::Line([x, y]),
            PathElement::QuadTo { cx0, cy0, x, y } => Seg::Quad([cx0, cy0, x, y]),
            PathElement::CurveTo { cx0, cy0, cx1, cy1, x, y } => Seg::Cubic([cx0, cy0, cx1, cy1, x, y]),
            PathElement::Close => Seg::Close,
        };
        path.iter().map(seg).collect()
    }
}
