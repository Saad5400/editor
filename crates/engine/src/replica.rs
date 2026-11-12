use core::fmt;
use std::collections::VecDeque;
use std::sync::Arc;

use ed_base::ActorId;
use ed_model::{Commit, CommitBody, Document, Fail, Op, Policy, Txn, UNSEQUENCED};

#[derive(Clone, Debug)]
struct Pending {
    txn: Txn,
    /// Whether the last replay applied it.
    predicted: bool,
}

/// What a batch of commits did to the view.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Received {
    /// The view is the same object as before: nothing to lay out.
    Unchanged,
    Changed,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ReplicaError {
    /// A commit did not follow the last one seen; the replica needs a snapshot.
    Gap { expected: u64, got: u64 },
    /// A commit the server accepted does not apply here, or leaves a different state; the replica needs a
    /// snapshot.
    Diverged { seq: u64 },
}

impl fmt::Display for ReplicaError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Gap { expected, got } => write!(f, "expected commit {expected}, got {got}"),
            Self::Diverged { seq } => write!(f, "commit {seq} does not apply to the confirmed state"),
        }
    }
}

impl core::error::Error for ReplicaError {}

/// One client's copy. Invariant: `view == replay(confirmed, pending)`.
#[derive(Debug)]
pub struct Replica {
    actor: ActorId,
    policy: Arc<dyn Policy>,
    confirmed: Document,
    seq: u64,
    pending: VecDeque<Pending>,
    view: Document,
    next_txn: u64,
}

impl Replica {
    pub fn new(actor: ActorId, confirmed: Document, seq: u64, policy: Arc<dyn Policy>) -> Self {
        let view = confirmed.clone();
        Self { actor, policy, confirmed, seq, pending: VecDeque::new(), view, next_txn: 1 }
    }

    pub fn actor(&self) -> ActorId {
        self.actor
    }

    /// From now on the user may do what this allows: their seat was changed while they sat in it.
    /// What they did before and the server has not confirmed is the server's to judge.
    pub fn set_policy(&mut self, policy: Arc<dyn Policy>) {
        self.policy = policy;
    }

    /// What the user sees: confirmed state plus own unconfirmed work.
    pub fn view(&self) -> &Document {
        &self.view
    }

    pub fn confirmed(&self) -> &Document {
        &self.confirmed
    }

    pub fn seq(&self) -> u64 {
        self.seq
    }

    pub fn pending_len(&self) -> usize {
        self.pending.len()
    }

    /// Apply a local transaction to the view and queue it. The returned transaction is what to send.
    pub fn local(&mut self, ops: Vec<Op>) -> Result<Txn, (Fail, usize)> {
        let ops: Arc<[Op]> = ops.into();
        self.view = self.view.apply_txn(self.actor, &ops, &*self.policy, UNSEQUENCED)?;
        let txn = Txn { actor: self.actor, id: self.next_txn, base_seq: self.seq, ops };
        self.next_txn = self.next_txn.saturating_add(1);
        self.pending.push_back(Pending { txn: txn.clone(), predicted: true });
        Ok(txn)
    }

    /// Whether `local` would take these operations, without applying them.
    pub fn would_accept(&self, ops: &[Op]) -> Result<(), (Fail, usize)> {
        self.view.apply_txn(self.actor, ops, &*self.policy, UNSEQUENCED).map(|_| ())
    }

    /// Start again from a snapshot of the server's state at `seq`: after a gap, after a divergence, or when
    /// joining. `acked` is the last transaction of this actor the server had committed by then; later ones
    /// stay queued and are replayed. Returns the queued transactions that no longer apply, so the shell can
    /// offer their content back to the user; the server will refuse them when they arrive.
    pub fn reset(&mut self, confirmed: Document, seq: u64, acked: u64) -> Vec<Txn> {
        self.confirmed = confirmed;
        self.seq = seq;
        self.pending.retain(|pending| pending.txn.id > acked);
        // What is still queued is now made on the state handed over: sent again, the server does not
        // take it for the work of someone behind its last checkpoint.
        for pending in &mut self.pending {
            pending.txn.base_seq = seq;
        }
        self.replay();
        self.pending.iter().filter(|pending| !pending.predicted).map(|pending| pending.txn.clone()).collect()
    }

    /// Transactions not confirmed yet, oldest first: what to send again after a reconnect.
    pub fn unconfirmed(&self) -> impl Iterator<Item = &Txn> {
        self.pending.iter().map(|pending| &pending.txn)
    }

    /// Confirmed state with every pending transaction applied in order; those that fail are skipped.
    fn replay(&mut self) {
        let mut view = self.confirmed.clone();
        for pending in &mut self.pending {
            match view.apply_txn(self.actor, &pending.txn.ops, &*self.policy, UNSEQUENCED) {
                Ok(next) => {
                    view = next;
                    pending.predicted = true;
                }
                Err(_) => pending.predicted = false,
            }
        }
        self.view = view;
    }

    /// What the view must equal: a fresh replay, computed without touching the replica.
    #[doc(hidden)]
    pub fn replayed_view(&self) -> Document {
        let mut view = self.confirmed.clone();
        for pending in &self.pending {
            if let Ok(next) = view.apply_txn(self.actor, &pending.txn.ops, &*self.policy, UNSEQUENCED) {
                view = next;
            }
        }
        view
    }

    /// Take commits in log order. Own commits that match their prediction leave the view untouched.
    pub fn receive(&mut self, commits: &[Commit]) -> Result<Received, ReplicaError> {
        let mut stale = false;
        let result = self.absorb(commits, &mut stale);
        if stale {
            self.replay();
            return result.map(|()| Received::Changed);
        }
        result.map(|()| Received::Unchanged)
    }

    fn absorb(&mut self, commits: &[Commit], stale: &mut bool) -> Result<(), ReplicaError> {
        for commit in commits {
            let expected = self.seq.saturating_add(1);
            if commit.seq != expected {
                return Err(ReplicaError::Gap { expected, got: commit.seq });
            }
            let own = commit.actor == self.actor
                && self.pending.front().is_some_and(|pending| pending.txn.id == commit.txn);
            let accepted = match &commit.body {
                CommitBody::Ops(ops) => {
                    // The server added repairs to this replica's own transaction: the view lacks them.
                    let sent = self.pending.front().map_or(0, |pending| pending.txn.ops.len());
                    *stale |= own && ops.len() != sent;
                    self.confirmed = self
                        .confirmed
                        .apply_all_at(ops, commit.seq)
                        .map_err(|_| ReplicaError::Diverged { seq: commit.seq })?;
                    true
                }
                CommitBody::Refused { .. } => false,
                CommitBody::Purge { horizon } => {
                    self.confirmed = self
                        .confirmed
                        .purge_before(*horizon)
                        .map_err(|_| ReplicaError::Diverged { seq: commit.seq })?;
                    true
                }
            };
            self.seq = commit.seq;
            if commit.state_hash.is_some_and(|hash| hash != self.confirmed.state_hash()) {
                return Err(ReplicaError::Diverged { seq: commit.seq });
            }
            if own {
                let predicted = self.pending.pop_front().is_some_and(|pending| pending.predicted);
                *stale |= predicted != accepted;
            } else {
                *stale |= accepted;
            }
        }
        Ok(())
    }
}
