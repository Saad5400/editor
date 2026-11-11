use std::collections::BTreeMap;
use std::sync::Arc;

use ed_base::{ActorId, ElemId, OrderKey};

use crate::seq::{Dimension, Item, Summary};
use crate::types::{OpId, PropChange, Props};

/// Longest run that typing extends in place, in characters.
pub const RUN_CAP: u64 = 256;

/// The stamp of a deletion that is not in the log yet.
pub const UNSEQUENCED: u64 = u64::MAX;

/// The operations that deleted an element, each with the commit number it was applied at. Empty means live.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct DelSet(Option<Arc<BTreeMap<OpId, u64>>>);

impl DelSet {
    pub fn is_empty(&self) -> bool {
        self.0.is_none()
    }

    pub fn iter(&self) -> impl Iterator<Item = OpId> + '_ {
        self.0.iter().flat_map(|set| set.keys().copied())
    }

    /// Each deleting operation with its commit number.
    pub fn stamps(&self) -> impl Iterator<Item = (OpId, u64)> + '_ {
        self.0.iter().flat_map(|set| set.iter().map(|(op, seq)| (*op, *seq)))
    }

    pub(crate) fn with(&self, op: OpId, seq: u64) -> Self {
        let mut set = self.0.as_deref().cloned().unwrap_or_default();
        set.insert(op, seq);
        Self(Some(Arc::new(set)))
    }

    pub(crate) fn without(&self, op: OpId) -> Self {
        let Some(current) = &self.0 else {
            return Self(None);
        };
        let mut set = (**current).clone();
        set.remove(&op);
        if set.is_empty() { Self(None) } else { Self(Some(Arc::new(set))) }
    }
}

/// Characters with consecutive ids from one actor and one deletion state.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct TextRun {
    pub(crate) key: OrderKey,
    pub(crate) actor: ActorId,
    pub(crate) start: u64,
    pub(crate) text: Arc<str>,
    pub(crate) del: DelSet,
    pub(crate) props: Props,
    chars: u64,
    utf16: u64,
}

fn count(n: usize) -> u64 {
    u64::try_from(n).unwrap_or(u64::MAX)
}

impl TextRun {
    pub(crate) fn new(
        key: OrderKey,
        actor: ActorId,
        start: u64,
        text: Arc<str>,
        del: DelSet,
        props: Props,
    ) -> Self {
        let chars = count(text.chars().count());
        let utf16 = count(text.encode_utf16().count());
        Self { key, actor, start, text, del, props, chars, utf16 }
    }

    /// Number of characters, which is also the number of ids.
    pub fn len(&self) -> u64 {
        self.chars
    }

    pub fn is_empty(&self) -> bool {
        self.chars == 0
    }

    pub fn actor(&self) -> ActorId {
        self.actor
    }

    /// Counter of the first character.
    pub fn start(&self) -> u64 {
        self.start
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn deleted_by(&self) -> &DelSet {
        &self.del
    }

    pub fn is_live(&self) -> bool {
        self.del.is_empty()
    }

    pub fn props(&self) -> &Props {
        &self.props
    }

    pub(crate) fn with_props(&self, changes: &[PropChange]) -> Self {
        Self { props: self.props.with(changes), ..self.clone() }
    }

    pub(crate) fn id_at(&self, offset: u64) -> Option<ElemId> {
        ElemId::new(self.actor, self.start.checked_add(offset)?).ok()
    }

    /// UTF-16 length of the first `chars` characters.
    pub(crate) fn utf16_before(&self, chars: u64) -> u64 {
        let take = usize::try_from(chars).unwrap_or(usize::MAX);
        count(self.text.chars().take(take).map(char::len_utf16).sum())
    }

    /// The character that starts at UTF-16 offset `units`, if one starts exactly there.
    pub(crate) fn char_at_utf16(&self, units: u64) -> Option<u64> {
        let mut seen = 0u64;
        for (index, c) in self.text.chars().enumerate() {
            if seen == units {
                return Some(count(index));
            }
            seen = seen.saturating_add(count(c.len_utf16()));
        }
        None
    }

    pub(crate) fn utf16_len(&self) -> u64 {
        self.utf16
    }

    pub(crate) fn last_id(&self) -> Option<ElemId> {
        self.id_at(self.chars.checked_sub(1)?)
    }

    /// The first `offset` characters keep the key; the rest take `right_key`.
    pub(crate) fn split(&self, offset: u64, right_key: OrderKey) -> Option<(Self, Self)> {
        if offset == 0 || offset >= self.chars {
            return None;
        }
        let (byte, _) = self.text.char_indices().nth(usize::try_from(offset).ok()?)?;
        let (left, right) = self.text.split_at_checked(byte)?;
        let right_start = self.start.checked_add(offset)?;
        Some((
            Self::new(
                self.key.clone(),
                self.actor,
                self.start,
                Arc::from(left),
                self.del.clone(),
                self.props.clone(),
            ),
            Self::new(
                right_key,
                self.actor,
                right_start,
                Arc::from(right),
                self.del.clone(),
                self.props.clone(),
            ),
        ))
    }

    pub(crate) fn extended(&self, more: &str) -> Self {
        let mut text = String::with_capacity(self.text.len().saturating_add(more.len()));
        text.push_str(&self.text);
        text.push_str(more);
        Self::new(
            self.key.clone(),
            self.actor,
            self.start,
            Arc::from(text),
            self.del.clone(),
            self.props.clone(),
        )
    }

    pub(crate) fn with_del(&self, del: DelSet) -> Self {
        Self { del, ..self.clone() }
    }

    pub(crate) fn with_key(&self, key: OrderKey) -> Self {
        Self { key, ..self.clone() }
    }
}

/// What a sequence of runs adds up to. `visible_*` skip deleted runs.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct RunSummary {
    pub(crate) max_key: Option<OrderKey>,
    pub visible_chars: u64,
    pub visible_utf16: u64,
    pub total_chars: u64,
}

impl Summary for RunSummary {
    fn add(&mut self, other: &Self) {
        if other.max_key.is_some() {
            self.max_key.clone_from(&other.max_key);
        }
        self.visible_chars = self.visible_chars.saturating_add(other.visible_chars);
        self.visible_utf16 = self.visible_utf16.saturating_add(other.visible_utf16);
        self.total_chars = self.total_chars.saturating_add(other.total_chars);
    }
}

impl Item for TextRun {
    type Summary = RunSummary;

    fn summary(&self) -> RunSummary {
        let live = self.del.is_empty();
        RunSummary {
            max_key: Some(self.key.clone()),
            visible_chars: if live { self.chars } else { 0 },
            visible_utf16: if live { self.utf16 } else { 0 },
            total_chars: self.chars,
        }
    }
}

/// Seek dimension: UTF-16 units of visible text.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default)]
pub(crate) struct VisibleUtf16(pub(crate) u64);

impl Dimension<RunSummary> for VisibleUtf16 {
    fn of(summary: &RunSummary) -> Self {
        Self(summary.visible_utf16)
    }

    fn plus(self, other: Self) -> Self {
        Self(self.0.saturating_add(other.0))
    }
}

/// Seek dimension: the order key of the last item seen.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug, Default)]
pub(crate) struct ByKey(pub(crate) Option<OrderKey>);

impl ByKey {
    pub(crate) fn plus_key(self, other: Self) -> Self {
        if other.0.is_some() { other } else { self }
    }
}

impl Dimension<RunSummary> for ByKey {
    fn of(summary: &RunSummary) -> Self {
        Self(summary.max_key.clone())
    }

    fn plus(self, other: Self) -> Self {
        self.plus_key(other)
    }
}
