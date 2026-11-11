//! Reading a document by what a user sees: visible text, offsets, the ids under a stretch of text.

use ed_base::{IdRange, IdRangeSet};

use crate::doc::Document;
use crate::node::Body;
use crate::seq::Bias;
use crate::text::VisibleUtf16;
use crate::types::{NodeId, Props};

impl Document {
    /// UTF-16 length of a text container's visible text.
    pub fn text_len(&self, container: NodeId) -> Option<u64> {
        match &self.fetch(container).ok()?.body {
            Body::Inline(runs) => Some(runs.summary().visible_utf16),
            _ => None,
        }
    }

    /// A text container's visible text.
    pub fn text(&self, container: NodeId) -> Option<String> {
        let node = self.fetch(container).ok()?;
        let Body::Inline(runs) = &node.body else {
            return None;
        };
        Some(runs.iter().filter(|run| run.is_live()).map(crate::text::TextRun::text).collect())
    }

    /// The properties text typed at a UTF-16 offset of a text container takes from its neighbour: the
    /// visible character before the offset, or the first one after when there is none before.
    pub fn inherited_at(&self, container: NodeId, offset: u64) -> Option<Props> {
        let node = self.fetch(container).ok()?;
        let Body::Inline(runs) = &node.body else {
            return None;
        };
        let mut end = 0_u64;
        for run in runs.iter().filter(|run| run.is_live()) {
            end = end.saturating_add(run.utf16_len());
            if offset <= end {
                return Some(run.props().inherited());
            }
        }
        (offset <= end).then(Props::default)
    }

    /// The ids of the visible characters between two UTF-16 offsets of a text container. `None` if the
    /// offsets are out of order, past the end or inside a surrogate pair.
    pub fn ids_between(&self, container: NodeId, from: u64, to: u64) -> Option<IdRangeSet> {
        let node = self.fetch(container).ok()?;
        let Body::Inline(runs) = &node.body else {
            return None;
        };
        if from > to || to > runs.summary().visible_utf16 {
            return None;
        }
        let found = runs.seek(&VisibleUtf16(from), Bias::Right);
        let mut at = found.start.0;
        let mut ids = IdRangeSet::new();
        for run in runs.iter_from(found.index) {
            if at >= to {
                break;
            }
            if !run.is_live() {
                continue;
            }
            let len = run.utf16_len();
            let low = from.saturating_sub(at);
            let high = to.min(at.saturating_add(len)).saturating_sub(at);
            let first = if low == 0 { 0 } else { run.char_at_utf16(low)? };
            let last = if high == len { run.len() } else { run.char_at_utf16(high)? };
            if last > first {
                ids.insert(IdRange {
                    actor: run.actor(),
                    start: run.start().saturating_add(first),
                    end: run.start().saturating_add(last),
                });
            }
            at = at.saturating_add(len);
        }
        Some(ids)
    }
}
