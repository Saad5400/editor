//! An editing session: a replica plus id allocation and id-based undo.

use std::collections::BTreeMap;

use ed_base::{ElemId, IdRange, IdRangeSet};
use ed_model::{
    AttrKey, AttrValue, Document, Fail, NodeId, NodePos, Op, OpId, Outcome, PropChange, PropEdit, RangeId,
    Slot, Txn,
};

use crate::replica::Replica;

/// One thing a transaction did, by id. Undo and redo are built from these against the current view.
#[derive(Clone, Debug)]
enum Did {
    /// Property changes: each write is what was set and the runs it changed, with their properties before.
    Props {
        writes: Vec<(Vec<PropChange>, Vec<PropEdit>)>,
    },
    /// `elems` were inserted (`op` is `None`), or `op` was added to or removed from their deletion sets.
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
    Attr {
        op: OpId,
        node: NodeId,
        key: AttrKey,
        old: Option<AttrValue>,
        /// Who had written the attribute before `op`.
        old_writer: Option<OpId>,
    },
    RangeData {
        op: OpId,
        id: RangeId,
        old: Option<AttrValue>,
        old_writer: OpId,
    },
}

fn range_set(range: IdRange) -> IdRangeSet {
    let mut elems = IdRangeSet::new();
    elems.insert(range);
    elems
}

fn range_of(first: ElemId, len: u64) -> IdRangeSet {
    let mut elems = IdRangeSet::new();
    elems.insert(IdRange {
        actor: first.actor(),
        start: first.counter(),
        end: first.counter().saturating_add(len),
    });
    elems
}

/// What `ops` do to `view`, one record per operation that had an effect.
fn record(view: &Document, ops: &[Op]) -> Result<Vec<Did>, (Fail, usize)> {
    let mut dids = Vec::new();
    let mut state = view.clone();
    for (index, op) in ops.iter().enumerate() {
        let (next, outcome, edits) = state.apply_recording(op).map_err(|fail| (fail, index))?;
        if outcome == Outcome::Applied {
            dids.extend(match op {
                Op::InsertText { id0, text, .. } => {
                    let len = u64::try_from(text.chars().count()).unwrap_or(u64::MAX);
                    Some(Did::Visibility { op: None, elems: range_of(*id0, len), deleted: false })
                }
                Op::SetRangeData { op, id, .. } => state.range(*id).map(|range| Did::RangeData {
                    op: *op,
                    id: *id,
                    old: range.data.clone(),
                    old_writer: range.data_writer,
                }),
                Op::Materialise { .. } => None,
                Op::InsertNode { id, .. }
                | Op::PutRange { id, .. }
                | Op::InsertLine { id, .. }
                | Op::SetRegion { id, .. } => {
                    Some(Did::Visibility { op: None, elems: range_of(*id, 1), deleted: false })
                }
                Op::Delete { op, elems } => {
                    Some(Did::Visibility { op: Some(*op), elems: elems.clone(), deleted: true })
                }
                Op::Restore { op, elems } => {
                    Some(Did::Visibility { op: Some(*op), elems: elems.clone(), deleted: false })
                }
                Op::Split { at, new_id } => {
                    state.anchor_container(at).map(|from| Did::Split { new_id: *new_id, from })
                }
                Op::Merge { right, .. } => Some(Did::Merge { right: *right }),
                Op::SetProps { changes, .. } | Op::SetPropsOn { changes, .. } => {
                    (!edits.is_empty()).then(|| Did::Props { writes: vec![(changes.clone(), edits)] })
                }
                Op::Move { node, .. } => match (state.slot_of(*node), next.slot_of(*node)) {
                    (Some(from), Some(placed)) => Some(Did::Move { node: *node, from, placed }),
                    _ => None,
                },
                Op::SetAttr { op, node, key, .. } => {
                    let before = state.node(*node);
                    let old = before.as_ref().and_then(|found| found.attr(*key).cloned());
                    let old_writer = before.and_then(|found| found.attr_writer(*key));
                    Some(Did::Attr { op: *op, node: *node, key: *key, old, old_writer })
                }
            });
        }
        state = next;
    }
    Ok(dids)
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
                    match buckets.iter_mut().find(|(change, _)| *change == back) {
                        Some((_, elems)) => elems.insert(piece),
                        None => buckets.push((back.clone(), range_set(piece))),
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

#[derive(Debug)]
pub struct Session {
    replica: Replica,
    counter: u64,
    undo: Vec<Vec<Did>>,
    redo: Vec<Vec<Did>>,
    /// An attribute write made by undo or redo, and the earlier write whose state it brought back.
    restores: BTreeMap<OpId, OpId>,
}

impl Session {
    /// `first_counter` is the first id counter this actor has not used.
    pub fn new(replica: Replica, first_counter: u64) -> Self {
        Self {
            replica,
            counter: first_counter,
            undo: Vec::new(),
            redo: Vec::new(),
            restores: BTreeMap::new(),
        }
    }

    pub fn replica(&self) -> &Replica {
        &self.replica
    }

    /// For delivering commits. Remote commits never enter the undo history.
    pub fn replica_mut(&mut self) -> &mut Replica {
        &mut self.replica
    }

    /// `n` consecutive new ids; the first is returned.
    pub fn fresh(&mut self, n: u64) -> Option<ElemId> {
        let first = ElemId::new(self.replica.actor(), self.counter).ok()?;
        first.offset(n.checked_sub(1)?).ok()?;
        self.counter = self.counter.saturating_add(n);
        Some(first)
    }

    /// The write whose state `op` stands for: itself, or what it restored.
    fn original(&self, op: OpId) -> OpId {
        self.restores.get(&op).copied().unwrap_or(op)
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Apply a user edit: one undo step. Clears the redo history.
    pub fn edit(&mut self, ops: Vec<Op>) -> Result<Txn, (Fail, usize)> {
        let dids = record(self.replica.view(), &ops)?;
        let txn = self.replica.local(ops)?;
        if !dids.is_empty() {
            self.undo.push(dids);
        }
        self.redo.clear();
        Ok(txn)
    }

    /// Undo the latest step that still applies. `None` when there was nothing to send.
    pub fn undo(&mut self) -> Option<Txn> {
        let entry = self.undo.pop()?;
        let (txn, inverse) = self.revert(&entry)?;
        self.redo.push(inverse);
        Some(txn)
    }

    pub fn redo(&mut self) -> Option<Txn> {
        let entry = self.redo.pop()?;
        let (txn, inverse) = self.revert(&entry)?;
        self.undo.push(inverse);
        Some(txn)
    }

    /// Build and apply the operations that take back `entry`; returns the entry that takes *those* back.
    fn revert(&mut self, entry: &[Did]) -> Option<(Txn, Vec<Did>)> {
        let mut state = self.replica.view().clone();
        let mut ops = Vec::new();
        let mut inverse = Vec::new();
        for did in entry.iter().rev() {
            if let Some((taken, next, undone)) = self.invert(did, &state) {
                state = next;
                ops.extend(taken);
                inverse.push(undone);
            }
        }
        if ops.is_empty() {
            return None;
        }
        let txn = self.replica.local(ops).ok()?;
        Some((txn, inverse))
    }

    /// The operations that take `did` back in `state`, the state after them, and the record of what they
    /// did. `None` when `did` no longer applies.
    fn invert(&mut self, did: &Did, state: &Document) -> Option<(Vec<Op>, Document, Did)> {
        let applied = |state: &Document, op: &Op| match state.apply(op) {
            Ok((next, Outcome::Applied)) => Some(next),
            _ => None,
        };
        match did {
            Did::Props { writes } => invert_props(writes, state),
            Did::Visibility { op, elems, deleted } => {
                let (op, restore) = match (op, deleted) {
                    (None, false) => (self.fresh(1)?, false),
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
                if state.slot_of(*new_id)?.prev_live != Some(*from) {
                    return None;
                }
                let op = Op::Merge { op: self.fresh(1)?, right: *new_id };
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
                let now = state.slot_of(*node)?;
                if (now.parent, now.prev_live) != (placed.parent, placed.prev_live) {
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
                let current = found.attr_writer(*key)?;
                if self.original(current) != self.original(*op) {
                    return None;
                }
                let new = found.attr(*key).cloned();
                let writer = self.fresh(1)?;
                if let Some(previous) = old_writer {
                    let restored = self.original(*previous);
                    self.restores.insert(writer, restored);
                }
                let op = Op::SetAttr { op: writer, node: *node, key: *key, value: old.clone() };
                let next = applied(state, &op)?;
                let undone =
                    Did::Attr { op: writer, node: *node, key: *key, old: new, old_writer: Some(current) };
                Some((vec![op], next, undone))
            }
            Did::RangeData { op, id, old, old_writer } => {
                let range = state.range(*id)?;
                let current = range.data_writer;
                if self.original(current) != self.original(*op) {
                    return None;
                }
                let new = range.data.clone();
                let writer = self.fresh(1)?;
                let restored = self.original(*old_writer);
                self.restores.insert(writer, restored);
                let op = Op::SetRangeData { op: writer, id: *id, data: old.clone() };
                let next = applied(state, &op)?;
                Some((vec![op], next, Did::RangeData { op: writer, id: *id, old: new, old_writer: current }))
            }
        }
    }
}
