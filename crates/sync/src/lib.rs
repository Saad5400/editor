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
    hash_every: u64,
}

impl Sequencer {
    pub fn new(state: Document, policy: Arc<dyn Policy>) -> Self {
        Self { state, log: Vec::new(), by_txn: BTreeMap::new(), policy, hash_every: 64 }
    }

    /// Attach the state hash to every `n`th commit so replicas can check theirs; 0 turns it off.
    #[must_use]
    pub fn with_hash_every(mut self, n: u64) -> Self {
        self.hash_every = n;
        self
    }

    fn sealed(&self, seq: u64, actor: ActorId, txn: u64, body: CommitBody) -> Commit {
        let due = self.hash_every.checked_rem(seq).is_some() && seq.checked_rem(self.hash_every) == Some(0);
        Commit { seq, actor, txn, body, state_hash: due.then(|| self.state.state_hash()) }
    }

    /// The state after every commit so far.
    pub fn state(&self) -> &Document {
        &self.state
    }

    /// Sequence number of the last commit; 0 before the first.
    pub fn seq(&self) -> u64 {
        u64::try_from(self.log.len()).unwrap_or(u64::MAX)
    }

    /// The last transaction of `actor` in the log, or 0. A client that starts again from a snapshot drops
    /// what it had queued up to here.
    pub fn acked(&self, actor: ActorId) -> u64 {
        self.by_txn.range((actor, 0)..=(actor, u64::MAX)).next_back().map_or(0, |((_, txn), _)| *txn)
    }

    /// Commits after `seq`, in order.
    pub fn log_since(&self, seq: u64) -> &[Commit] {
        let from = usize::try_from(seq).unwrap_or(usize::MAX);
        self.log.get(from..).unwrap_or(&[])
    }

    /// Drop deleted content whose deletions were all committed before `horizon`, as a log entry every
    /// replica applies. `None` if the state could not be purged, which leaves it untouched.
    pub fn purge(&mut self, horizon: u64) -> Option<Commit> {
        let purged = self.state.purge_before(horizon).ok()?;
        self.state = purged;
        let seq = self.seq().saturating_add(1);
        let commit = self.sealed(seq, ActorId::new(0), 0, CommitBody::Purge { horizon });
        self.log.push(commit.clone());
        Some(commit)
    }

    /// Commit a transaction whole, or record its refusal. Resubmitting returns the original commit.
    pub fn submit(&mut self, txn: &Txn) -> Commit {
        if let Some(commit) = self.by_txn.get(&(txn.actor, txn.id)).and_then(|index| self.log.get(*index)) {
            return commit.clone();
        }
        let seq = self.seq().saturating_add(1);
        let body = match self.state.apply_txn(txn.actor, &txn.ops, &*self.policy, seq) {
            Ok(next) => {
                self.state = next;
                CommitBody::Ops(Arc::clone(&txn.ops))
            }
            Err((reason, op_index)) => CommitBody::Refused { reason, op_index },
        };
        let commit = self.sealed(seq, txn.actor, txn.id, body);
        self.by_txn.insert((txn.actor, txn.id), self.log.len());
        self.log.push(commit.clone());
        commit
    }
}
