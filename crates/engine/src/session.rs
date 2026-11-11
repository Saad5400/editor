//! An editing session: a replica plus id allocation and id-based undo.

use ed_base::ElemId;
use ed_model::{Did, Document, Fail, Op, Txn, invert};

use crate::replica::Replica;

/// What `ops` do to `view`, one record per operation that had an effect.
fn record(view: &Document, ops: &[Op]) -> Result<Vec<Did>, (Fail, usize)> {
    let mut dids = Vec::new();
    let mut state = view.clone();
    for (index, op) in ops.iter().enumerate() {
        let (next, _, did) = state.apply_noting(op).map_err(|fail| (fail, index))?;
        dids.extend(did);
        state = next;
    }
    Ok(dids)
}

#[derive(Debug)]
pub struct Session {
    replica: Replica,
    counter: u64,
    undo: Vec<Vec<Did>>,
    redo: Vec<Vec<Did>>,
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
            let mut fresh = || self.fresh(1);
            if let Some((taken, next, undone)) = invert(did, &state, &mut fresh) {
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
}
