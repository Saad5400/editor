//! What layouts read besides the document, each thing found by its type.

use core::any::{Any, TypeId};
use core::fmt;
use std::collections::BTreeMap;
use std::sync::Arc;

/// Among the resources while the document is laid out to be read on a small screen, not as it is
/// printed: one column as wide as the screen. Layouts then set nothing apart from the text — what
/// would float stands in its line, where it belongs in the reading.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Reading;

/// Words one view shows in place of a stretch of a block's text — what a reviewer proposed, say —
/// and nothing of it in the document: from and to in UTF-16 units of the block's text (the same
/// for words put in where nothing is taken out), the words, their ink and the colour behind them,
/// and whether they are struck through.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct StandIn {
    pub from: u64,
    pub to: u64,
    pub words: Arc<str>,
    pub ink: Option<ed_display::Color>,
    pub behind: Option<ed_display::Color>,
    pub struck: bool,
    /// Disjoint, ordered spans in the replacement words, independent of document offsets.
    pub marks: Vec<StandInMark>,
}

/// One highlighted span within replacement text. Byte bounds are validated by the binding.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct StandInMark {
    pub from: usize,
    pub to: usize,
    pub color: ed_display::Color,
    pub target: u32,
}

/// Among the resources: the stand-ins of one view's blocks, each block's in the order of their
/// stretches, none over another.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct StandIns(pub BTreeMap<ed_model::NodeId, Vec<StandIn>>);

/// A set of shared things, at most one of each type. Cheap to copy.
#[derive(Clone, Default)]
pub struct Resources(BTreeMap<TypeId, Arc<dyn Any + Send + Sync>>);

impl fmt::Debug for Resources {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Resources({})", self.0.len())
    }
}

impl Resources {
    pub fn new() -> Self {
        Self::default()
    }

    /// The set with `value` added, in place of an earlier one of its type.
    #[must_use]
    pub fn with<T: Any + Send + Sync>(mut self, value: Arc<T>) -> Self {
        self.0.insert(TypeId::of::<T>(), value);
        self
    }

    /// The set without anything of one type.
    #[must_use]
    pub fn without<T: Any + Send + Sync>(mut self) -> Self {
        self.0.remove(&TypeId::of::<T>());
        self
    }

    pub fn get<T: Any + Send + Sync>(&self) -> Option<&T> {
        self.0.get(&TypeId::of::<T>())?.downcast_ref()
    }
}
