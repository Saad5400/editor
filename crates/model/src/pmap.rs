//! Persistent ordered map, stored as a sorted [`Seq`] searched by its largest key.

use core::fmt;

use crate::seq::{Bias, Dimension, Item, Seq, Summary};

#[derive(Clone)]
struct Entry<K, V> {
    key: K,
    value: V,
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
struct MaxKey<K>(Option<K>);

impl<K> Default for MaxKey<K> {
    fn default() -> Self {
        Self(None)
    }
}

impl<K: Clone> Summary for MaxKey<K> {
    fn add(&mut self, other: &Self) {
        if other.0.is_some() {
            self.0.clone_from(&other.0);
        }
    }
}

impl<K: Clone + Ord, V: Clone> Item for Entry<K, V> {
    type Summary = MaxKey<K>;

    fn summary(&self) -> MaxKey<K> {
        MaxKey(Some(self.key.clone()))
    }
}

impl<K: Clone + Ord> Dimension<MaxKey<K>> for MaxKey<K> {
    fn of(summary: &Self) -> Self {
        summary.clone()
    }

    fn plus(self, other: Self) -> Self {
        if other.0.is_some() { other } else { self }
    }
}

pub struct PMap<K: Clone + Ord, V: Clone> {
    entries: Seq<Entry<K, V>>,
}

impl<K: Clone + Ord, V: Clone> Clone for PMap<K, V> {
    fn clone(&self) -> Self {
        Self { entries: self.entries.clone() }
    }
}

impl<K: Clone + Ord, V: Clone> Default for PMap<K, V> {
    fn default() -> Self {
        Self::new()
    }
}

impl<K: Clone + Ord, V: Clone> fmt::Debug for PMap<K, V> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PMap").field("len", &self.len()).finish()
    }
}

impl<K: Clone + Ord, V: Clone> PMap<K, V> {
    pub const fn new() -> Self {
        Self { entries: Seq::new() }
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Index of the first entry whose key is at or past `key`.
    fn lower_bound(&self, key: &K) -> usize {
        self.entries.seek(&MaxKey(Some(key.clone())), Bias::Left).index
    }

    pub fn get(&self, key: &K) -> Option<&V> {
        let entry = self.entries.get(self.lower_bound(key))?;
        (entry.key == *key).then_some(&entry.value)
    }

    pub fn contains_key(&self, key: &K) -> bool {
        self.get(key).is_some()
    }

    #[must_use]
    pub fn insert(&self, key: K, value: V) -> Self {
        let index = self.lower_bound(&key);
        let exists = self.entries.get(index).is_some_and(|entry| entry.key == key);
        let entry = Entry { key, value };
        let entries =
            if exists { self.entries.update(index, |_| entry) } else { self.entries.insert(index, entry) };
        Self { entries: entries.unwrap_or_else(|_| self.entries.clone()) }
    }

    #[must_use]
    pub fn remove(&self, key: &K) -> Self {
        let index = self.lower_bound(key);
        if self.entries.get(index).is_some_and(|entry| entry.key == *key) {
            Self { entries: self.entries.remove(index).unwrap_or_else(|_| self.entries.clone()) }
        } else {
            self.clone()
        }
    }

    /// The entry with the greatest key at or before `key`.
    pub fn floor(&self, key: &K) -> Option<(&K, &V)> {
        let index = self.lower_bound(key);
        let entry = match self.entries.get(index) {
            Some(entry) if entry.key == *key => entry,
            _ => self.entries.get(index.checked_sub(1)?)?,
        };
        Some((&entry.key, &entry.value))
    }

    /// Entries with keys at or past `key`, ascending.
    pub fn iter_from<'a>(&'a self, key: &K) -> impl Iterator<Item = (&'a K, &'a V)> + use<'a, K, V> {
        self.entries.iter_from(self.lower_bound(key)).map(|entry| (&entry.key, &entry.value))
    }

    pub fn iter(&self) -> impl Iterator<Item = (&K, &V)> {
        self.entries.iter().map(|entry| (&entry.key, &entry.value))
    }

    pub fn ptr_eq(&self, other: &Self) -> bool {
        self.entries.ptr_eq(&other.entries)
    }
}

#[cfg(test)]
#[allow(clippy::arithmetic_side_effects, reason = "tests add small known values")]
mod tests {
    use super::*;
    use proptest::prelude::*;
    use std::collections::BTreeMap;

    proptest! {
        #[test]
        fn behaves_like_a_btreemap(ops in prop::collection::vec((any::<bool>(), 0..60u32, any::<u16>()), 0..200)) {
            let mut map: PMap<u32, u16> = PMap::new();
            let mut plain: BTreeMap<u32, u16> = BTreeMap::new();
            for (insert, key, value) in ops {
                let before = map.clone();
                if insert {
                    map = map.insert(key, value);
                    plain.insert(key, value);
                } else {
                    map = map.remove(&key);
                    plain.remove(&key);
                }
                prop_assert_eq!(map.len(), plain.len());
                prop_assert_eq!(before.ptr_eq(&map), before.iter().eq(map.iter()) && before.len() == map.len() && !insert);
            }
            let listed: Vec<(u32, u16)> = map.iter().map(|(k, v)| (*k, *v)).collect();
            let expected: Vec<(u32, u16)> = plain.iter().map(|(k, v)| (*k, *v)).collect();
            prop_assert_eq!(listed, expected);
            for key in 0..62 {
                prop_assert_eq!(map.get(&key), plain.get(&key));
                prop_assert_eq!(map.floor(&key), plain.range(..=key).next_back());
                let from: Vec<u32> = map.iter_from(&key).map(|(k, _)| *k).collect();
                let expected: Vec<u32> = plain.range(key..).map(|(k, _)| *k).collect();
                prop_assert_eq!(from, expected);
            }
        }
    }
}
