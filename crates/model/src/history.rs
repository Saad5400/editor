//! What an operation did, by id, and the operations that take it back. Undo, redo and the rejection of a
//! suggestion are all built from these.

use ed_base::{ElemId, IdRange, IdRangeSet};

use crate::doc::{Document, Slot};
use crate::op::{Op, PropEdit};
use crate::types::{AttrKey, AttrValue, KindId, NodeId, NodePos, OpId, Outcome, PropChange, RangeId};

/// One thing an operation did.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Did {
    /// Property changes: each write is what was set and the runs it changed, with their properties before.
    Props {
        writes: Vec<(Vec<PropChange>, Vec<PropEdit>)>,
    },
    /// `elems` were created (`op` is `None`), or `op` was added to or removed from their deletion sets.
    Visibility {
        op: Option<OpId>,
        elems: IdRangeSet,
        deleted: bool,
    },
    /// `from` is the block the content was split out of.
    Split {
        new_id: NodeId,
        from: NodeId,
    },
    Merge {
        right: NodeId,
    },
    Move {
        node: NodeId,
        from: Slot,
        placed: Slot,
    },
    /// `op` wrote the attribute; before that it held `old`, written by `old_writer`.
    Attr {
        op: OpId,
        node: NodeId,
        key: AttrKey,
        old: Option<AttrValue>,
        old_writer: Option<OpId>,
    },
    RangeData {
        op: OpId,
        id: RangeId,
        old: Option<AttrValue>,
        old_writer: OpId,
    },
    /// `op` changed the node's kind from `old`, which `old_writer` had set.
    Kind {
        op: OpId,
        node: NodeId,
        old: KindId,
        old_writer: Option<OpId>,
    },
}

fn one(first: ElemId, len: u64) -> IdRangeSet {
    let mut elems = IdRangeSet::new();
    elems.insert(IdRange {
        actor: first.actor(),
        start: first.counter(),
        end: first.counter().saturating_add(len),
    });
    elems
}

fn one_range(range: IdRange) -> IdRangeSet {
    let mut elems = IdRangeSet::new();
    elems.insert(range);
    elems
}

impl Document {
    /// What `op` did, given that it took `self` to `next` and changed the properties in `edits`.
    /// `None` for an operation that leaves nothing to take back.
    pub fn did(&self, op: &Op, next: &Self, edits: Vec<PropEdit>) -> Option<Did> {
        match op {
            Op::InsertText { id0, text, .. } => {
                let len = u64::try_from(text.chars().count()).unwrap_or(u64::MAX);
                Some(Did::Visibility { op: None, elems: one(*id0, len), deleted: false })
            }
            Op::SetRangeData { op, id, .. } => self.range(*id).map(|range| Did::RangeData {
                op: *op,
                id: *id,
                old: range.data.clone(),
                old_writer: range.data_writer,
            }),
            Op::Materialise { .. }
            | Op::OpenSuggestion { .. }
            | Op::Resolve { .. }
            | Op::Reopen { .. }
            | Op::Retract { .. } => None,
            Op::Suggest { id, op } => {
                let found = self.suggestion(*id)?;
                match &**op {
                    Op::Suggest { .. } => None,
                    // Only what the suggestion itself created is really deleted or rejoined.
                    Op::Delete { op, elems } => {
                        let (own, _) = found.own_and_other(elems);
                        let done = Did::Visibility { op: Some(*op), elems: own.clone(), deleted: true };
                        (!own.is_empty()).then_some(done)
                    }
                    Op::Merge { right, .. } => {
                        found.split_off(*right).then_some(Did::Merge { right: *right })
                    }
                    inner => self.did(inner, next, edits),
                }
            }
            Op::InsertNode { id, .. }
            | Op::PutRange { id, .. }
            | Op::InsertLine { id, .. }
            | Op::SetRegion { id, .. } => {
                Some(Did::Visibility { op: None, elems: one(*id, 1), deleted: false })
            }
            Op::Delete { op, elems } => {
                Some(Did::Visibility { op: Some(*op), elems: elems.clone(), deleted: true })
            }
            Op::Restore { op, elems } => {
                Some(Did::Visibility { op: Some(*op), elems: elems.clone(), deleted: false })
            }
            Op::Split { at, new_id } => {
                self.anchor_container(at).map(|from| Did::Split { new_id: *new_id, from })
            }
            Op::Merge { right, .. } => Some(Did::Merge { right: *right }),
            Op::SetProps { changes, .. } | Op::SetPropsOn { changes, .. } => {
                (!edits.is_empty()).then(|| Did::Props { writes: vec![(changes.clone(), edits)] })
            }
            Op::Move { node, .. } => match (self.slot_of(*node), next.slot_of(*node)) {
                (Some(from), Some(placed)) => Some(Did::Move { node: *node, from, placed }),
                _ => None,
            },
            Op::SetKind { op, node, .. } => self.node(*node).map(|before| Did::Kind {
                op: *op,
                node: *node,
                old: before.kind(),
                old_writer: before.kind_writer(),
            }),
            Op::SetAttr { op, node, key, .. } => {
                let before = self.node(*node);
                let old = before.as_ref().and_then(|found| found.attr(*key).cloned());
                let old_writer = before.and_then(|found| found.attr_writer(*key));
                Some(Did::Attr { op: *op, node: *node, key: *key, old, old_writer })
            }
        }
    }

    /// The block that holds what `node` held: `node` itself, or the block it was merged into, followed
    /// through any further merges.
    pub fn absorbed_by(&self, node: NodeId) -> NodeId {
        let mut current = node;
        for _ in 0..=self.node_count() {
            match self.node(current).and_then(|found| found.merged().map(|merge| merge.into)) {
                Some(into) => current = into,
                None => break,
            }
        }
        current
    }

    /// Apply `op` and say what it did. No record for an operation that changed nothing.
    pub fn apply_noting(&self, op: &Op) -> Result<(Self, Outcome, Option<Did>), crate::types::Fail> {
        let (next, outcome, edits) = self.apply_recording(op)?;
        let did = if outcome == Outcome::Applied { self.did(op, &next, edits) } else { None };
        Ok((next, outcome, did))
    }
}

/// The writes that put back what `writes` changed, wherever the text still carries what they set.
fn invert_props(
    writes: &[(Vec<PropChange>, Vec<PropEdit>)],
    state: &Document,
) -> Option<(Vec<Op>, Document, Did)> {
    let mut buckets: Vec<(PropChange, IdRangeSet)> = Vec::new();
    for (changes, edits) in writes.iter().rev() {
        for (key, written) in changes {
            for edit in edits {
                let old = edit.old.get(*key).cloned();
                if old == *written {
                    continue;
                }
                let back = (*key, old);
                let still_ours = state
                    .char_props(edit.range)
                    .into_iter()
                    .filter(|(_, props)| props.get(*key) == written.as_ref());
                for (piece, _) in still_ours {
                    if let Some((_, elems)) = buckets.iter_mut().find(|(change, _)| *change == back) {
                        elems.insert(piece);
                    } else {
                        buckets.push((back.clone(), one_range(piece)));
                    }
                }
            }
        }
    }
    let mut next = state.clone();
    let mut ops = Vec::new();
    let mut undone = Vec::new();
    for (change, elems) in buckets {
        let op = Op::SetPropsOn { elems, changes: vec![change.clone()] };
        if let Ok((after, Outcome::Applied, edits)) = next.apply_recording(&op) {
            next = after;
            ops.push(op);
            undone.push((vec![change], edits));
        }
    }
    (!ops.is_empty()).then_some((ops, next, Did::Props { writes: undone }))
}

/// For a suggestion that is rejected: take back a split whose first half is gone. What was split off
/// goes too, as it would have gone with that block had it never been split off. (An undo leaves it:
/// it does not take away what somebody else's change left standing.)
pub(crate) fn drop_split_off(
    state: &Document,
    new_id: NodeId,
    from: NodeId,
    op: OpId,
) -> Option<(Document, Did)> {
    let left = state.absorbed_by(from);
    let gone = state.node(left).is_none_or(|left| !left.is_live());
    if !gone || !state.node(new_id)?.is_live() {
        return None;
    }
    let mut elems = IdRangeSet::new();
    elems.insert_id(new_id);
    match state.apply_recording(&Op::Delete { op, elems: elems.clone() }) {
        Ok((next, Outcome::Applied, _)) => {
            Some((next, Did::Visibility { op: Some(op), elems, deleted: true }))
        }
        _ => None,
    }
}

/// The operations that take `did` back in `state`, the state after them, and the record of what they did,
/// which `invert` in turn takes back. `None` when `did` no longer applies. `fresh` supplies operation ids.
///
/// A register (attribute, range data) is put back together with the id of the write that had set the old
/// value, so "is my write still the current one" stays answerable after any number of undos and redos.
pub fn invert(
    did: &Did,
    state: &Document,
    fresh: &mut dyn FnMut() -> Option<OpId>,
) -> Option<(Vec<Op>, Document, Did)> {
    let applied = |state: &Document, op: &Op| match state.apply_recording(op) {
        Ok((next, Outcome::Applied, _)) => Some(next),
        _ => None,
    };
    match did {
        Did::Props { writes } => invert_props(writes, state),
        Did::Visibility { op, elems, deleted } => {
            let (op, restore) = match (op, deleted) {
                (None, false) => (fresh()?, false),
                (Some(op), deleted) => (*op, *deleted),
                (None, true) => return None,
            };
            let elems = elems.clone();
            let undone = Did::Visibility { op: Some(op), elems: elems.clone(), deleted: !restore };
            let op = if restore { Op::Restore { op, elems } } else { Op::Delete { op, elems } };
            let next = applied(state, &op)?;
            Some((vec![op], next, undone))
        }
        Did::Split { new_id, from } => {
            // The block it was split from, or the block that has since absorbed that one, must still be
            // right before it; otherwise the merge would land in an unrelated block.
            if state.slot_of(*new_id)?.prev_live != Some(state.absorbed_by(*from)) {
                return None;
            }
            let op = Op::Merge { op: fresh()?, right: *new_id };
            let next = applied(state, &op)?;
            Some((vec![op], next, Did::Merge { right: *new_id }))
        }
        Did::Merge { right } => {
            let boundary = state.node(*right)?.merged()?.boundary;
            let from = state.anchor_container(&boundary)?;
            let op = Op::Split { at: boundary, new_id: *right };
            let next = applied(state, &op)?;
            Some((vec![op], next, Did::Split { new_id: *right, from }))
        }
        Did::Move { node, from, placed } => {
            // Still where it was put: after the same sibling, or after the same live sibling. The first
            // survives that sibling being deleted, the second survives deleted blocks appearing between.
            let now = state.slot_of(*node)?;
            let same_place = now.prev == placed.prev || now.prev_live == placed.prev_live;
            if now.parent != placed.parent || !same_place {
                return None;
            }
            let op = Op::Move {
                node: *node,
                pos: from.prev.map_or(NodePos::FirstIn(from.parent), NodePos::After),
            };
            let next = applied(state, &op)?;
            let placed = next.slot_of(*node)?;
            Some((vec![op], next, Did::Move { node: *node, from: now, placed }))
        }
        Did::Attr { op, node, key, old, old_writer } => {
            let found = state.node(*node)?;
            if found.attr_writer(*key)? != *op {
                return None;
            }
            let new = found.attr(*key).cloned();
            let writer = match old_writer {
                Some(writer) => *writer,
                None => fresh()?,
            };
            let write = Op::SetAttr { op: writer, node: *node, key: *key, value: old.clone() };
            let next = applied(state, &write)?;
            let undone = Did::Attr { op: writer, node: *node, key: *key, old: new, old_writer: Some(*op) };
            Some((vec![write], next, undone))
        }
        Did::Kind { op, node, old, old_writer } => {
            let found = state.node(*node)?;
            if found.kind_writer() != Some(*op) {
                return None;
            }
            let writer = match old_writer {
                Some(writer) => *writer,
                None => fresh()?,
            };
            let write = Op::SetKind { op: writer, node: *node, kind: *old };
            let next = applied(state, &write)?;
            let undone = Did::Kind { op: writer, node: *node, old: found.kind(), old_writer: Some(*op) };
            Some((vec![write], next, undone))
        }
        Did::RangeData { op, id, old, old_writer } => {
            let range = state.range(*id)?;
            if range.data_writer != *op {
                return None;
            }
            let new = range.data.clone();
            let write = Op::SetRangeData { op: *old_writer, id: *id, data: old.clone() };
            let next = applied(state, &write)?;
            Some((vec![write], next, Did::RangeData { op: *old_writer, id: *id, old: new, old_writer: *op }))
        }
    }
}
