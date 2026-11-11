//! Wire names and the handles derived from them.

use core::fmt;
use std::sync::Arc;

use ed_base::Digest;
use ed_model::{AttrKey, KindId, PropKey, RangeKind};

/// A name as it is written to disk and sent between replicas. Stable forever once shipped.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Name(Arc<str>);

impl Name {
    pub fn new(text: &str) -> Self {
        Self(Arc::from(text))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Name {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl From<&str> for Name {
    fn from(text: &str) -> Self {
        Self::new(text)
    }
}

/// A handle is a hash of the name, so it is the same in every build and needs no table in the document.
fn handle(domain: u8, name: &Name) -> u32 {
    let hash = Digest::new(domain).bytes(name.as_str().as_bytes()).finish();
    u32::try_from(hash & u128::from(u32::MAX)).unwrap_or(u32::MAX)
}

pub fn kind_id(name: &Name) -> KindId {
    KindId(handle(0x20, name))
}

pub fn attr_key(name: &Name) -> AttrKey {
    AttrKey(handle(0x21, name))
}

/// `inherits` is part of the handle: text typed next to a character takes its inheriting properties.
pub fn prop_key(name: &Name, inherits: bool) -> PropKey {
    PropKey::new(handle(0x22, name), inherits)
}

pub fn range_kind(name: &Name) -> RangeKind {
    RangeKind(handle(0x23, name))
}
