//! The server side: one sequencer per document orders transactions into a log.

use std::collections::BTreeMap;
use std::sync::Arc;

use ed_base::ActorId;
use ed_model::{Commit, CommitBody, Document, Policy, Txn};

/// Single writer for one document. It never transforms: operations are applied as submitted, in arrival order.
#[derive(Debug)]
pub struct Sequencer {
    state: Document,
    log: Vec<Commit>,
    by_txn: BTreeMap<(ActorId, u64), usize>,
    policy: Arc<dyn Policy>,
}

impl Sequencer {
    pub fn new(state: Document, policy: Arc<dyn Policy>) -> Self {
        Self { state, log: Vec::new(), by_txn: BTreeMap::new(), policy }
    }

    /// The state after every commit so far.
    pub fn state(&self) -> &Document {
        &self.state
    }

    /// Sequence number of the last commit; 0 before the first.
    pub fn seq(&self) -> u64 {
        u64::try_from(self.log.len()).unwrap_or(u64::MAX)
    }

    /// Commits after `seq`, in order.
    pub fn log_since(&self, seq: u64) -> &[Commit] {
        let from = usize::try_from(seq).unwrap_or(usize::MAX);
        self.log.get(from..).unwrap_or(&[])
    }

    /// Commit a transaction whole, or record its refusal. Resubmitting returns the original commit.
    pub fn submit(&mut self, txn: &Txn) -> Commit {
        if let Some(commit) = self.by_txn.get(&(txn.actor, txn.id)).and_then(|index| self.log.get(*index)) {
            return commit.clone();
        }
        let body = match self.state.apply_txn(txn.actor, &txn.ops, &*self.policy) {
            Ok(next) => {
                self.state = next;
                CommitBody::Ops(Arc::clone(&txn.ops))
            }
            Err((reason, op_index)) => CommitBody::Refused { reason, op_index },
        };
        let commit = Commit { seq: self.seq().saturating_add(1), actor: txn.actor, txn: txn.id, body };
        self.by_txn.insert((txn.actor, txn.id), self.log.len());
        self.log.push(commit.clone());
        commit
    }
}
