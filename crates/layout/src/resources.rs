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
