//! Whole-number lengths. Every layout decision compares these, never fractions.

/// A length in 1/64 of a point. Sums stop at the largest value instead of wrapping.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Default)]
pub struct Au(pub i32);

impl Au {
    pub const ZERO: Self = Self(0);
    pub const MAX: Self = Self(i32::MAX);

    pub const fn points(points: i32) -> Self {
        Self(points.saturating_mul(64))
    }

    pub const fn plus(self, other: Self) -> Self {
        Self(self.0.saturating_add(other.0))
    }

    /// Never below zero.
    pub const fn minus(self, other: Self) -> Self {
        let left = self.0.saturating_sub(other.0);
        Self(if left < 0 { 0 } else { left })
    }

    pub const fn times(self, count: u32) -> Self {
        let count = if count > i32::MAX.cast_unsigned() { i32::MAX } else { count.cast_signed() };
        Self(self.0.saturating_mul(count))
    }
}

/// `inline` runs along the line of text, `block` down the page.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct Size {
    pub inline: Au,
    pub block: Au,
}

/// Which of the two characters at an offset a caret belongs to. It matters where a line ends and where
/// the direction of the text turns: there one offset has two places.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Affinity {
    /// With the character before the offset.
    Before,
    /// With the character after the offset.
    After,
}
