//! One fixed content hash, the same on every platform.

use crate::id::ElemId;

/// Feeds values to BLAKE3 with unambiguous framing and yields 128 bits.
#[derive(Clone, Debug)]
pub struct Digest(blake3::Hasher);

impl Digest {
    /// `domain` separates hashes of different kinds of thing.
    pub fn new(domain: u8) -> Self {
        let mut hasher = blake3::Hasher::new();
        hasher.update(&[domain]);
        Self(hasher)
    }

    pub fn u64(&mut self, value: u64) -> &mut Self {
        self.0.update(&value.to_le_bytes());
        self
    }

    pub fn u128(&mut self, value: u128) -> &mut Self {
        self.0.update(&value.to_le_bytes());
        self
    }

    pub fn count(&mut self, value: usize) -> &mut Self {
        self.u64(u64::try_from(value).unwrap_or(u64::MAX))
    }

    /// Length-prefixed, so two byte strings in a row cannot be confused with one.
    pub fn bytes(&mut self, value: &[u8]) -> &mut Self {
        self.count(value.len());
        self.0.update(value);
        self
    }

    pub fn id(&mut self, id: ElemId) -> &mut Self {
        self.u64(id.actor().get()).u64(id.counter())
    }

    pub fn finish(&self) -> u128 {
        let mut out = [0u8; 16];
        self.0.finalize_xof().fill(&mut out);
        u128::from_le_bytes(out)
    }
}
