use std::sync::Arc;

const BASE: u64 = 1 << 32;
const STEP: u64 = 1 << 12;

/// Dense key ordering the elements of one sequence. Local index only: never sent, never compared across
/// replicas.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Default)]
pub struct OrderKey(Arc<[u32]>);

impl OrderKey {
    /// A key strictly between `low` and `high`; `None` means unbounded on that side.
    pub fn between(low: Option<&Self>, high: Option<&Self>) -> Self {
        let low_digits: &[u32] = low.map_or(&[], |key| &key.0);
        let mut high_digits: Option<&[u32]> = high.map(|key| &*key.0);
        let low_unbounded = low.is_none();
        let mut out = Vec::with_capacity(low_digits.len().saturating_add(1));
        let mut index = 0usize;
        loop {
            let a = low_digits.get(index).map_or(0, |d| u64::from(*d));
            let b = high_digits.and_then(|digits| digits.get(index)).map_or(BASE, |d| u64::from(*d));
            if b > a.saturating_add(1) {
                let gap = b.saturating_sub(a);
                let digit = if high_digits.is_none() && low_unbounded {
                    a.saturating_add(gap / 2)
                } else if high_digits.is_none() {
                    a.saturating_add((gap / 2).min(STEP))
                } else if low_unbounded {
                    b.saturating_sub((gap / 2).min(STEP))
                } else {
                    a.saturating_add(gap / 2)
                };
                out.push(u32::try_from(digit).unwrap_or(u32::MAX));
                return Self(out.into());
            }
            out.push(u32::try_from(a).unwrap_or(u32::MAX));
            if b != a {
                high_digits = None;
            }
            index = index.saturating_add(1);
        }
    }

    /// Number of 32-bit digits.
    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

#[cfg(test)]
#[allow(clippy::arithmetic_side_effects, reason = "tests add small known values")]
mod tests {
    use super::*;
    use proptest::prelude::*;

    proptest! {
        #[test]
        fn random_insertions_stay_ordered(positions in prop::collection::vec(any::<prop::sample::Index>(), 1..300)) {
            let mut keys: Vec<OrderKey> = Vec::new();
            for position in positions {
                let at = position.index(keys.len() + 1);
                let low = at.checked_sub(1).map(|i| &keys[i]);
                let high = keys.get(at);
                let key = OrderKey::between(low, high);
                if let Some(low) = low {
                    prop_assert!(low < &key);
                }
                if let Some(high) = high {
                    prop_assert!(&key < high);
                }
                prop_assert_ne!(key.0.last().copied(), Some(0));
                keys.insert(at, key);
            }
        }
    }

    #[test]
    fn appending_and_prepending_keep_keys_short() {
        let mut last = OrderKey::between(None, None);
        let mut first = last.clone();
        for _ in 0..100_000 {
            let next = OrderKey::between(Some(&last), None);
            assert!(last < next);
            last = next;
            let prev = OrderKey::between(None, Some(&first));
            assert!(prev < first);
            first = prev;
        }
        assert_eq!(last.len(), 1);
        assert_eq!(first.len(), 1);
    }

    #[test]
    fn repeated_insertion_at_one_gap_grows_slowly() {
        let low = OrderKey::between(None, None);
        let mut high = OrderKey::between(Some(&low), None);
        for _ in 0..1_000 {
            let key = OrderKey::between(Some(&low), Some(&high));
            assert!(low < key && key < high);
            high = key;
        }
        assert!(high.len() <= 1_000 / 10);
    }
}
