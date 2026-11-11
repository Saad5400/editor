use std::collections::BTreeMap;

use crate::id::{ActorId, ElemId};

/// Consecutive ids of one actor: `[start, end)`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct IdRange {
    pub actor: ActorId,
    pub start: u64,
    pub end: u64,
}

impl IdRange {
    pub const fn len(&self) -> u64 {
        self.end.saturating_sub(self.start)
    }

    pub const fn is_empty(&self) -> bool {
        self.end <= self.start
    }
}

/// A set of element ids stored as disjoint, non-adjacent ranges.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub struct IdRangeSet {
    ranges: BTreeMap<(ActorId, u64), u64>,
}

impl IdRangeSet {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_empty(&self) -> bool {
        self.ranges.is_empty()
    }

    /// Number of ids in the set.
    pub fn len(&self) -> u64 {
        self.iter().fold(0, |total, range| total.saturating_add(range.len()))
    }

    pub fn iter(&self) -> impl Iterator<Item = IdRange> + '_ {
        self.ranges.iter().map(|(&(actor, start), &end)| IdRange { actor, start, end })
    }

    pub fn contains(&self, id: ElemId) -> bool {
        self.ranges
            .range(..=(id.actor(), id.counter()))
            .next_back()
            .is_some_and(|(&(actor, _), &end)| actor == id.actor() && id.counter() < end)
    }

    pub fn insert(&mut self, range: IdRange) {
        if range.is_empty() {
            return;
        }
        let IdRange { actor, mut start, mut end } = range;
        if let Some((&(prev_actor, prev_start), &prev_end)) = self.ranges.range(..=(actor, start)).next_back()
            && prev_actor == actor
            && prev_end >= start
        {
            start = prev_start;
            end = end.max(prev_end);
        }
        let absorbed: Vec<((ActorId, u64), u64)> =
            self.ranges.range((actor, start)..=(actor, end)).map(|(key, value)| (*key, *value)).collect();
        for (key, absorbed_end) in absorbed {
            end = end.max(absorbed_end);
            self.ranges.remove(&key);
        }
        self.ranges.insert((actor, start), end);
    }

    pub fn remove(&mut self, range: IdRange) {
        if range.is_empty() {
            return;
        }
        let IdRange { actor, start, end } = range;
        let hit: Vec<(u64, u64)> = self
            .ranges
            .range((actor, 0)..(actor, end))
            .rev()
            .take_while(|&(_, &hit_end)| hit_end > start)
            .map(|(&(_, hit_start), &hit_end)| (hit_start, hit_end))
            .collect();
        for (hit_start, hit_end) in hit {
            self.ranges.remove(&(actor, hit_start));
            if hit_start < start {
                self.ranges.insert((actor, hit_start), start);
            }
            if hit_end > end {
                self.ranges.insert((actor, end), hit_end);
            }
        }
    }

    pub fn insert_id(&mut self, id: ElemId) {
        self.insert(IdRange { actor: id.actor(), start: id.counter(), end: id.counter().saturating_add(1) });
    }
}

#[cfg(test)]
#[allow(clippy::arithmetic_side_effects, reason = "tests add small known values")]
mod tests {
    use super::*;
    use proptest::prelude::*;
    use std::collections::BTreeSet;

    #[derive(Clone, Debug)]
    enum Op {
        Insert(u64, u64, u64),
        Remove(u64, u64, u64),
    }

    fn op() -> impl Strategy<Value = Op> {
        let parts = (0..3u64, 0..40u64, 0..12u64);
        prop_oneof![
            parts.clone().prop_map(|(a, s, l)| Op::Insert(a, s, l)),
            parts.prop_map(|(a, s, l)| Op::Remove(a, s, l)),
        ]
    }

    proptest! {
        #[test]
        fn matches_a_plain_set(ops in prop::collection::vec(op(), 0..60)) {
            let mut set = IdRangeSet::new();
            let mut plain: BTreeSet<(u64, u64)> = BTreeSet::new();
            for op in ops {
                match op {
                    Op::Insert(a, s, l) => {
                        set.insert(IdRange { actor: ActorId::new(a), start: s, end: s + l });
                        plain.extend((s..s + l).map(|c| (a, c)));
                    }
                    Op::Remove(a, s, l) => {
                        set.remove(IdRange { actor: ActorId::new(a), start: s, end: s + l });
                        for c in s..s + l {
                            plain.remove(&(a, c));
                        }
                    }
                }
                let expanded: BTreeSet<(u64, u64)> =
                    set.iter().flat_map(|r| (r.start..r.end).map(move |c| (r.actor.get(), c))).collect();
                prop_assert_eq!(&expanded, &plain);
                prop_assert_eq!(set.len(), plain.len() as u64);
                let ranges: Vec<IdRange> = set.iter().collect();
                for pair in ranges.windows(2) {
                    prop_assert!(!pair[0].is_empty());
                    prop_assert!(pair[0].actor != pair[1].actor || pair[0].end < pair[1].start);
                }
                for a in 0..3 {
                    for c in 0..55 {
                        let id = ElemId::new(ActorId::new(a), c).unwrap();
                        prop_assert_eq!(set.contains(id), plain.contains(&(a, c)));
                    }
                }
            }
        }
    }
}
