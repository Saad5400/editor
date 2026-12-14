//! An editing session: a replica plus id allocation, suggestion mode and id-based undo.

use ed_base::ElemId;
use ed_model::{
    AttrValue, Did, Document, Fail, Node, Op, Outcome, Proposed, Status, SuggestionId, Txn, invert,
};

use crate::replica::Replica;

/// One thing a transaction did. Undo and redo are built from these against the current view.
#[derive(Clone, Debug)]
enum Entry {
    /// Something the model records, and the suggestion it was done under.
    Did { did: Did, under: Option<SuggestionId> },
    /// A deletion or a join was proposed under a suggestion.
    Proposed { suggestion: SuggestionId, what: Proposed },
    /// A proposal was withdrawn.
    Retracted { suggestion: SuggestionId, what: Proposed },
    /// A suggestion was accepted or rejected.
    Closed { suggestion: SuggestionId, accept: bool },
    /// A suggestion that had been closed with `accept` was opened again.
    Reopened { suggestion: SuggestionId, accept: bool },
}

/// What one operation did beyond what the model records for it.
fn beyond(state: &Document, op: &Op) -> Option<Entry> {
    match op {
        Op::Suggest { id, op } => {
            let found = state.suggestion(*id)?;
            match &**op {
                Op::Delete { elems, .. } => {
                    let (_, others) = found.own_and_other(elems);
                    let empty = others.is_empty();
                    let proposed = Entry::Proposed { suggestion: *id, what: Proposed::Delete(others) };
                    (!empty).then_some(proposed)
                }
                Op::Merge { right, .. } if !found.split_off(*right) => {
                    Some(Entry::Proposed { suggestion: *id, what: Proposed::Join(*right) })
                }
                _ => None,
            }
        }
        Op::Retract { id, what } => Some(Entry::Retracted { suggestion: *id, what: what.clone() }),
        Op::Resolve { id, accept, .. } => Some(Entry::Closed { suggestion: *id, accept: *accept }),
        Op::Reopen { id, .. } => match state.suggestion(*id).map(|found| found.status) {
            Some(Status::Accepted { .. }) => Some(Entry::Reopened { suggestion: *id, accept: true }),
            Some(Status::Rejected { .. }) => Some(Entry::Reopened { suggestion: *id, accept: false }),
            _ => None,
        },
        _ => None,
    }
}

/// What `ops` do to `view`, one record per operation that had an effect.
fn record(view: &Document, ops: &[Op]) -> Result<Vec<Entry>, (Fail, usize)> {
    let mut entries = Vec::new();
    let mut state = view.clone();
    for (index, op) in ops.iter().enumerate() {
        let (next, outcome, did) = state.apply_noting(op).map_err(|fail| (fail, index))?;
        if outcome == Outcome::Applied {
            let under = match op {
                Op::Suggest { id, .. } => Some(*id),
                _ => None,
            };
            entries.extend(did.map(|did| Entry::Did { did, under }));
            entries.extend(beyond(&state, op));
        }
        state = next;
    }
    Ok(entries)
}

/// The user may not do this now.
struct Refused;

#[derive(Debug)]
pub struct Session {
    replica: Replica,
    counter: u64,
    undo: Vec<Vec<Entry>>,
    redo: Vec<Vec<Entry>>,
}

/// Ids of an actor from a counter on, `n` at a time, the counter kept past them.
fn ids_from(actor: ed_base::ActorId, counter: &mut u64) -> impl FnMut(u64) -> Option<ElemId> + '_ {
    move |n: u64| {
        let first = ElemId::new(actor, *counter).ok()?;
        first.offset(n.checked_sub(1)?).ok()?;
        *counter = counter.checked_add(n)?;
        Some(first)
    }
}

impl Session {
    /// `first_counter` is the first id counter this actor has not used.
    pub fn new(replica: Replica, first_counter: u64) -> Self {
        Self { replica, counter: first_counter, undo: Vec::new(), redo: Vec::new() }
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

    /// The first id counter this actor has not used.
    pub fn counter(&self) -> u64 {
        self.counter
    }

    /// Record that ids below `counter` were handed out elsewhere, by a transaction built outside.
    pub fn advance_to(&mut self, counter: u64) {
        self.counter = self.counter.max(counter);
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// How many steps there are to take back: a mark to make one step of what is done after it.
    pub fn steps(&self) -> usize {
        self.undo.len()
    }

    /// Make one step of the steps done since a mark (`steps`): what an application does in several
    /// commands — put a thing in, then move it where it belongs — is taken back together. Nothing
    /// where no more than one was done since, or a step before the mark was taken back meanwhile.
    pub fn join_since(&mut self, mark: usize) {
        if self.undo.len() > mark.saturating_add(1) {
            let together: Vec<Entry> = self.undo.drain(mark..).flatten().collect();
            self.undo.push(together);
        }
    }

    /// Apply a user edit: one undo step. Clears the redo history.
    pub fn edit(&mut self, ops: Vec<Op>) -> Result<Txn, (Fail, usize)> {
        let entries = record(self.replica.view(), &ops)?;
        let txn = self.replica.local(ops)?;
        if !entries.is_empty() {
            self.undo.push(entries);
        }
        self.redo.clear();
        Ok(txn)
    }

    /// Apply a user edit as more of the undo step before it, or as a step of its own if there is none.
    pub fn edit_on(&mut self, ops: Vec<Op>) -> Result<Txn, (Fail, usize)> {
        let entries = record(self.replica.view(), &ops)?;
        let txn = self.replica.local(ops)?;
        match self.undo.last_mut() {
            Some(step) => step.extend(entries),
            None if entries.is_empty() => {}
            None => self.undo.push(entries),
        }
        self.redo.clear();
        Ok(txn)
    }

    /// Start a suggestion. It is not an undo step. `data` says who and why; the model does not read it.
    pub fn open_suggestion(&mut self, data: Option<AttrValue>) -> Option<(SuggestionId, Txn)> {
        let id = self.fresh(1)?;
        let txn = self.replica.local(vec![Op::OpenSuggestion { id, data }]).ok()?;
        Some((id, txn))
    }

    /// Apply a user edit as part of suggestion `id`: one undo step, itself undone through the suggestion.
    /// Annotations and new cells are not suggestions and go through as they are.
    pub fn suggest(&mut self, id: SuggestionId, ops: Vec<Op>) -> Result<Txn, (Fail, usize)> {
        let wrap = |op| match op {
            plain @ (Op::Materialise { .. }
            | Op::PutRange { .. }
            | Op::SetRangeData { .. }
            | Op::OpenSuggestion { .. }
            | Op::Suggest { .. }
            | Op::Resolve { .. }
            | Op::Reopen { .. }
            | Op::Retract { .. }) => plain,
            other => Op::Suggest { id, op: Box::new(other) },
        };
        self.edit(ops.into_iter().map(wrap).collect())
    }

    /// Accept or reject a suggestion: one undo step, undone by reopening it. `None` if it is not open.
    pub fn resolve(&mut self, id: SuggestionId, accept: bool) -> Option<Txn> {
        if self.replica.view().suggestion(id)?.status != Status::Open {
            return None;
        }
        let op = self.fresh(1)?;
        self.edit(vec![Op::Resolve { op, id, accept }]).ok()
    }

    /// Go back to an earlier version of this document, as one undo step: everything is put back to read as
    /// `old` did. `None` when it already does; why not, when it is no version of this document or the
    /// edit is not allowed.
    /// With `within`, only the document's own blocks it picks go back, as `Document::restore_ops_within`.
    pub fn restore(
        &mut self,
        old: &Document,
        within: Option<&dyn Fn(&Node) -> bool>,
    ) -> Result<Option<Txn>, String> {
        let mut counter = self.counter;
        let ops = {
            let (now, mut fresh) = (self.replica.view(), ids_from(self.replica.actor(), &mut counter));
            match within {
                Some(within) => now.restore_ops_within(old, within, &mut fresh).map(|(ops, _)| ops),
                None => now.restore_ops(old, &mut fresh),
            }
        };
        let ops = ops.ok_or("no version of this document")?;
        if ops.is_empty() {
            return Ok(None);
        }
        let txn = self.edit(ops).map_err(|(fail, _)| format!("{fail:?}"))?;
        self.counter = self.counter.max(counter);
        Ok(Some(txn))
    }

    /// What the document would read as after `restore(old, Some(within))`, with nothing done.
    pub fn restored(&self, old: &Document, within: &dyn Fn(&Node) -> bool) -> Option<Document> {
        let mut counter = self.counter;
        let mut fresh = ids_from(self.replica.actor(), &mut counter);
        self.replica.view().restore_ops_within(old, within, &mut fresh).map(|(_, doc)| doc)
    }

    /// Undo the latest step that still applies. A step that no longer applies is dropped and the
    /// one before it tried. A step that is refused — the page is shown to be read only, the text it
    /// changed is not the user's to change now — stays, and so does every step before it: a step
    /// is taken back in the state the steps after it left, and one taken back from under a step
    /// that still stands may read as one that no longer applies and be lost. `None` when nothing
    /// was undone.
    pub fn undo(&mut self) -> Option<Txn> {
        let (found, inverse) = self.take_back(true)?;
        self.redo.push(inverse);
        Some(found)
    }

    pub fn redo(&mut self) -> Option<Txn> {
        let (found, inverse) = self.take_back(false)?;
        self.undo.push(inverse);
        Some(found)
    }

    /// Take back the latest step of the undo steps, or of the redo steps, that still applies.
    fn take_back(&mut self, undo: bool) -> Option<(Txn, Vec<Entry>)> {
        while let Some(entry) = if undo { self.undo.pop() } else { self.redo.pop() } {
            match self.revert(&entry) {
                Ok(Some(taken)) => return Some(taken),
                // Nothing of it applies any more: it is no step to take back.
                Ok(None) => {}
                // It waits where it was, and so do the steps under it.
                Err(Refused) => {
                    if undo { &mut self.undo } else { &mut self.redo }.push(entry);
                    return None;
                }
            }
        }
        None
    }

    /// Build and apply the operations that take back `entry`; returns the entry that takes *those* back,
    /// `None` when nothing of it applies any more, and `Refused` when the user may not do it now.
    fn revert(&mut self, entry: &[Entry]) -> Result<Option<(Txn, Vec<Entry>)>, Refused> {
        let mut state = self.replica.view().clone();
        let mut ops = Vec::new();
        let mut inverse = Vec::new();
        for part in entry.iter().rev() {
            if let Some((taken, next, undone)) = self.invert(part, &state) {
                state = next;
                ops.extend(taken);
                inverse.push(undone);
            }
        }
        if ops.is_empty() {
            return Ok(None);
        }
        let txn = self.replica.local(ops).map_err(|_| Refused)?;
        Ok(Some((txn, inverse)))
    }

    /// The operations that take `entry` back in `state`, the state after them, and the record of what they
    /// did. `None` when `entry` no longer applies.
    fn invert(&mut self, entry: &Entry, state: &Document) -> Option<(Vec<Op>, Document, Entry)> {
        let applied = |op: Op, undone: Entry| match state.apply(&op) {
            Ok((next, Outcome::Applied)) => Some((vec![op], next, undone)),
            _ => None,
        };
        match entry {
            Entry::Did { did, under } => {
                let mut fresh = || self.fresh(1);
                let (ops, next, undone) = invert(did, state, &mut fresh)?;
                let undone = Entry::Did { did: undone, under: *under };
                // What was done under a suggestion that is still open is taken back under it too, so the
                // suggestion's record stays complete.
                let open = |id: &SuggestionId| {
                    state.suggestion(*id).is_some_and(|found| found.status == Status::Open)
                };
                if let Some(id) = under.filter(open) {
                    let wrapped: Vec<Op> =
                        ops.iter().map(|op| Op::Suggest { id, op: Box::new(op.clone()) }).collect();
                    if let Ok(next) = state.apply_all(&wrapped) {
                        return Some((wrapped, next, undone));
                    }
                }
                Some((ops, next, undone))
            }
            Entry::Proposed { suggestion, what } => applied(
                Op::Retract { id: *suggestion, what: what.clone() },
                Entry::Retracted { suggestion: *suggestion, what: what.clone() },
            ),
            Entry::Retracted { suggestion, what } => {
                let op = self.fresh(1)?;
                let inner = match what {
                    Proposed::Delete(elems) => Op::Delete { op, elems: elems.clone() },
                    Proposed::Join(right) => Op::Merge { op, right: *right },
                };
                applied(
                    Op::Suggest { id: *suggestion, op: Box::new(inner) },
                    Entry::Proposed { suggestion: *suggestion, what: what.clone() },
                )
            }
            Entry::Closed { suggestion, accept } => {
                let op = self.fresh(1)?;
                applied(
                    Op::Reopen { op, id: *suggestion },
                    Entry::Reopened { suggestion: *suggestion, accept: *accept },
                )
            }
            Entry::Reopened { suggestion, accept } => {
                let op = self.fresh(1)?;
                applied(
                    Op::Resolve { op, id: *suggestion, accept: *accept },
                    Entry::Closed { suggestion: *suggestion, accept: *accept },
                )
            }
        }
    }
}
