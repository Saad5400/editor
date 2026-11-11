use core::fmt;
use core::str::FromStr;

/// Largest counter an [`ElemId`] can hold (48 bits).
pub const MAX_COUNTER: u64 = (1 << 48) - 1;

const VERSION: u128 = 0x8 << 76;
const VERSION_MASK: u128 = 0xF << 76;
const VARIANT: u128 = 0b10 << 62;
const VARIANT_MASK: u128 = 0b11 << 62;
const PADDING_MASK: u128 = 0x3FF << 52;

/// One editing session, issued by the sequencer.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct ActorId(u64);

impl ActorId {
    pub const fn new(raw: u64) -> Self {
        Self(raw)
    }

    pub const fn get(self) -> u64 {
        self.0
    }

    /// True for ids computed from other ids rather than issued to a session.
    pub const fn is_derived(self) -> bool {
        self.0 & DERIVED != 0
    }
}

const DERIVED: u64 = 1 << 63;

const fn mix(mut x: u64) -> u64 {
    x ^= x >> 30;
    x = x.wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x ^= x >> 27;
    x = x.wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

/// Identity of one element: a character, node, line, range or operation.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct ElemId {
    actor: ActorId,
    counter: u64,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum IdError {
    CounterTooLarge,
    NotAnElemId,
    Malformed,
}

impl fmt::Display for IdError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::CounterTooLarge => "counter does not fit in 48 bits",
            Self::NotAnElemId => "UUID is not an encoded element id",
            Self::Malformed => "malformed UUID string",
        })
    }
}

impl core::error::Error for IdError {}

impl ElemId {
    pub const fn new(actor: ActorId, counter: u64) -> Result<Self, IdError> {
        if counter > MAX_COUNTER {
            return Err(IdError::CounterTooLarge);
        }
        Ok(Self { actor, counter })
    }

    pub const fn actor(self) -> ActorId {
        self.actor
    }

    pub const fn counter(self) -> u64 {
        self.counter
    }

    /// The id `n` counters after this one, as used by a run of characters.
    pub const fn offset(self, n: u64) -> Result<Self, IdError> {
        match self.counter.checked_add(n) {
            Some(counter) => Self::new(self.actor, counter),
            None => Err(IdError::CounterTooLarge),
        }
    }

    /// An id that is the same wherever it is computed from the same `parts` and `salt`.
    pub fn derived(parts: &[Self], salt: u64) -> Self {
        let mut a = 0x243f_6a88_85a3_08d3 ^ salt;
        let mut b = 0x1319_8a2e_0370_7344u64;
        for part in parts {
            for word in [part.actor.0, part.counter] {
                a = mix(a ^ word);
                b = mix(b.wrapping_add(a) ^ word.rotate_left(32));
            }
        }
        Self { actor: ActorId(a | DERIVED), counter: b & MAX_COUNTER }
    }

    /// Bijective `UUIDv8` form of the 112 bits.
    pub fn to_uuid(self) -> u128 {
        let actor = u128::from(self.actor.0);
        let high = (actor >> 16) << 80;
        let mid = ((actor >> 4) & 0xFFF) << 64;
        let low = ((actor & 0xF) << 48) | u128::from(self.counter);
        high | VERSION | mid | VARIANT | low
    }

    pub fn from_uuid(uuid: u128) -> Result<Self, IdError> {
        if uuid & VERSION_MASK != VERSION || uuid & VARIANT_MASK != VARIANT || uuid & PADDING_MASK != 0 {
            return Err(IdError::NotAnElemId);
        }
        let actor = ((uuid >> 80) << 16) | (((uuid >> 64) & 0xFFF) << 4) | ((uuid >> 48) & 0xF);
        let counter = uuid & u128::from(MAX_COUNTER);
        let actor = u64::try_from(actor).map_err(|_| IdError::NotAnElemId)?;
        let counter = u64::try_from(counter).map_err(|_| IdError::NotAnElemId)?;
        Self::new(ActorId(actor), counter)
    }
}

impl fmt::Display for ElemId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let u = self.to_uuid();
        write!(
            f,
            "{:08x}-{:04x}-{:04x}-{:04x}-{:012x}",
            u >> 96,
            (u >> 80) & 0xFFFF,
            (u >> 64) & 0xFFFF,
            (u >> 48) & 0xFFFF,
            u & 0xFFFF_FFFF_FFFF
        )
    }
}

impl FromStr for ElemId {
    type Err = IdError;

    fn from_str(s: &str) -> Result<Self, IdError> {
        if s.len() != 36 {
            return Err(IdError::Malformed);
        }
        let mut value: u128 = 0;
        for (i, byte) in s.bytes().enumerate() {
            if matches!(i, 8 | 13 | 18 | 23) {
                if byte != b'-' {
                    return Err(IdError::Malformed);
                }
                continue;
            }
            let digit = char::from(byte).to_digit(16).ok_or(IdError::Malformed)?;
            value = (value << 4) | u128::from(digit);
        }
        Self::from_uuid(value)
    }
}

#[cfg(test)]
#[allow(clippy::arithmetic_side_effects, reason = "tests add small known values")]
mod tests {
    use super::*;
    use proptest::prelude::*;

    proptest! {
        #[test]
        fn uuid_round_trip(actor in any::<u64>(), counter in 0..=MAX_COUNTER) {
            let id = ElemId::new(ActorId::new(actor), counter).unwrap();
            prop_assert_eq!(ElemId::from_uuid(id.to_uuid()).unwrap(), id);
            let text = id.to_string();
            prop_assert_eq!(text.len(), 36);
            prop_assert_eq!(text.parse::<ElemId>().unwrap(), id);
        }

        #[test]
        fn uuid_is_injective(a in any::<u64>(), b in any::<u64>(), c in 0..=MAX_COUNTER, d in 0..=MAX_COUNTER) {
            let x = ElemId::new(ActorId::new(a), c).unwrap();
            let y = ElemId::new(ActorId::new(b), d).unwrap();
            prop_assert_eq!(x == y, x.to_uuid() == y.to_uuid());
        }

        #[test]
        fn arbitrary_uuid_never_panics(raw in any::<u128>()) {
            if let Ok(id) = ElemId::from_uuid(raw) {
                prop_assert_eq!(id.to_uuid(), raw);
            }
        }
    }

    #[test]
    fn derived_ids_are_stable_and_distinct() {
        let part = |a, c| ElemId::new(ActorId::new(a), c).unwrap();
        let grid = part(3, 9);
        let mut seen = std::collections::BTreeSet::new();
        for row in 0..60 {
            for col in 0..60 {
                for salt in 0..2 {
                    let id = ElemId::derived(&[grid, part(1, row), part(2, col)], salt);
                    assert!(id.actor().is_derived());
                    assert_eq!(id, ElemId::derived(&[grid, part(1, row), part(2, col)], salt));
                    assert!(seen.insert(id), "collision at {row},{col},{salt}");
                }
            }
        }
        assert_ne!(
            ElemId::derived(&[part(1, 2), part(3, 4)], 0),
            ElemId::derived(&[part(3, 4), part(1, 2)], 0)
        );
        assert!(!ActorId::new(7).is_derived());
    }

    #[test]
    fn has_version_8_and_rfc_variant() {
        let id = ElemId::new(ActorId::new(u64::MAX), MAX_COUNTER).unwrap();
        let text = id.to_string();
        assert_eq!(&text[14..15], "8");
        assert!(matches!(&text[19..20], "8" | "9" | "a" | "b"));
    }

    #[test]
    fn rejects_bad_input() {
        assert_eq!(ElemId::new(ActorId::new(1), MAX_COUNTER + 1), Err(IdError::CounterTooLarge));
        assert_eq!("not-a-uuid".parse::<ElemId>(), Err(IdError::Malformed));
        assert_eq!("00000000-0000-4000-8000-000000000000".parse::<ElemId>(), Err(IdError::NotAnElemId));
        assert_eq!("00000000+0000-8000-8000-000000000000".parse::<ElemId>(), Err(IdError::Malformed));
    }
}
