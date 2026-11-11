//! One font file, known by the digest of its bytes.

use core::fmt;
use std::sync::Arc;

use ed_base::Digest;
use ed_layout::Au;

/// A font, read once. Two fonts with the same bytes have the same digest on every machine.
pub struct Font {
    pub(crate) inner: harfrust::Font,
    digest: u128,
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
        let digest = Digest::new(0x40).bytes(&bytes).finish();
        let inner = harfrust::Font::new(bytes, 0)?;
        let metrics = inner.metrics();
        // The font says which of its two sets of line measures to use; fall back to the one it has.
        let (typo, hhea) = (metrics.typo_line, metrics.hhea_line);
        let line = if metrics.use_typo_metrics { typo.or(hhea) } else { hhea.or(typo) }?;
        Some(Arc::new(Self {
            digest,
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
}
