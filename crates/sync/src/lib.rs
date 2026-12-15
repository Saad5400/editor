//! The server side: one sequencer per document orders transactions into a log.

mod host;
mod store;
mod versions;

use core::fmt;
use std::collections::BTreeMap;
use std::sync::Arc;

use ed_base::ActorId;
use ed_model::{Commit, CommitBody, DecodeError, Document, Op, Policy, Repair, Txn};

pub use host::{Host, REPAIR_BIT, repair_actor};
pub use store::{FileStore, Loaded, MemoryStore, Store, StoreError, frame, unframe};
pub use versions::Version;

/// Why a transaction was not taken. Nothing changed.
#[derive(Debug)]
pub enum SubmitError {
    /// The log this client builds on, or the answer to this transaction, was dropped at a checkpoint. The
    /// client starts again from the current state (`Replica::reset`) and sends what is still queued.
    Stale,
    /// The commit could not be made durable.
    Store(StoreError),
}

impl fmt::Display for SubmitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Stale => f.write_str("the client is behind the last checkpoint"),
            Self::Store(error) => error.fmt(f),
        }
    }
}

impl core::error::Error for SubmitError {}

/// Why a stored document could not be opened.
#[derive(Debug)]
pub enum OpenError {
    Store(StoreError),
    Decode(DecodeError),
    /// A stored commit does not apply to the state before it, or a stored hash does not match.
    Inconsistent {
        seq: u64,
    },
}

impl fmt::Display for OpenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Store(error) => error.fmt(f),
            Self::Decode(error) => write!(f, "stored bytes cannot be read: {error:?}"),
            Self::Inconsistent { seq } => write!(f, "stored commit {seq} does not fit the state before it"),
        }
    }
}

impl core::error::Error for OpenError {}

/// Single writer for one document. It never transforms: operations are applied as submitted, in arrival order.
#[derive(Debug)]
pub struct Sequencer {
    state: Document,
    /// Sequence number of the last checkpoint: the commits up to it are not in `log`.
    base: u64,
    log: Vec<Commit>,
    by_txn: BTreeMap<(ActorId, u64), usize>,
    /// Per actor, the last transaction committed before the checkpoint.
    acked: BTreeMap<ActorId, u64>,
    store: Option<Box<dyn Store>>,
    /// Saved versions, oldest first.
    versions: Vec<Version>,
    /// The saved versions' bytes while there is no store to keep them in.
    unstored: BTreeMap<u64, Vec<u8>>,
    policy: Arc<dyn Policy>,
    hash_every: u64,
    /// Who repairs commits, under which actor, and the first id counter that actor has not used.
    repair: Option<(ActorId, Arc<dyn Repair>, u64)>,
}

impl Sequencer {
    pub fn new(state: Document, policy: Arc<dyn Policy>) -> Self {
        Self {
            state,
            base: 0,
            log: Vec::new(),
            by_txn: BTreeMap::new(),
            acked: BTreeMap::new(),
            store: None,
            versions: Vec::new(),
            unstored: BTreeMap::new(),
            policy,
            hash_every: 64,
            repair: None,
        }
    }

    /// Attach the state hash to every `n`th commit so replicas can check theirs; 0 turns it off.
    #[must_use]
    pub fn with_hash_every(mut self, n: u64) -> Self {
        self.hash_every = n;
        self
    }

    /// After each accepted transaction, let `repair` add operations to its commit. Their ids belong to
    /// `actor`, which no client may use; `first_counter` is the first id counter it has not used.
    #[must_use]
    pub fn with_repair(mut self, actor: ActorId, first_counter: u64, repair: Arc<dyn Repair>) -> Self {
        self.repair = Some((actor, repair, first_counter));
        self
    }

    /// Go on from a state another sequencer made: its commits up to `seq` are not in this log, and
    /// `acked` is, per actor, the last transaction it took.
    #[must_use]
    pub fn resumed(mut self, seq: u64, acked: BTreeMap<ActorId, u64>) -> Self {
        self.base = seq;
        self.acked = acked;
        self
    }

    /// Drop the commits up to `seq` from the log, as a checkpoint does with no store: a client behind
    /// them starts again from a snapshot, and one of their transactions sent again is stale.
    pub fn forget_through(&mut self, seq: u64) {
        let Some(gone) = seq.min(self.seq()).checked_sub(self.base).and_then(|n| usize::try_from(n).ok())
        else {
            return;
        };
        self.acked = self.all_acked();
        self.log.drain(..gone);
        self.base = self.base.saturating_add(u64::try_from(gone).unwrap_or(u64::MAX));
        self.by_txn = self
            .log
            .iter()
            .enumerate()
            .filter(|(_, commit)| commit.txn != 0)
            .map(|(index, commit)| ((commit.actor, commit.txn), index))
            .collect();
    }

    /// Per actor, the last transaction committed, before the checkpoint or since.
    pub fn all_acked(&self) -> BTreeMap<ActorId, u64> {
        let mut acked = self.acked.clone();
        for (actor, txn) in self.by_txn.keys() {
            let last = acked.entry(*actor).or_default();
            *last = (*last).max(*txn);
        }
        acked
    }

    /// The first id counter the repairing actor has not used; to be stored with the log.
    pub fn repair_counter(&self) -> Option<u64> {
        self.repair.as_ref().map(|(_, _, counter)| *counter)
    }

    /// The operations to add to a commit and the state after them. A repair that does not apply is dropped:
    /// it must never cost a user their transaction.
    fn repaired(&mut self, after: &Document, ops: &[Op], seq: u64) -> Option<(Vec<Op>, Document)> {
        let (actor, repair, counter) = self.repair.as_mut()?;
        let mut next = *counter;
        let extra = repair.repair(*actor, &self.state, after, ops, &mut next);
        if extra.is_empty() {
            return None;
        }
        let state = after.apply_all_at(&extra, seq).ok()?;
        *counter = next;
        Some((extra, state))
    }

    fn sealed(&self, state: &Document, seq: u64, actor: ActorId, txn: u64, body: CommitBody) -> Commit {
        let due = self.hash_every.checked_rem(seq).is_some() && seq.checked_rem(self.hash_every) == Some(0);
        Commit { seq, actor, txn, body, state_hash: due.then(|| state.state_hash()) }
    }

    /// The state after every commit so far.
    pub fn state(&self) -> &Document {
        &self.state
    }

    /// Sequence number of the last commit; 0 before the first.
    pub fn seq(&self) -> u64 {
        self.base.saturating_add(u64::try_from(self.log.len()).unwrap_or(u64::MAX))
    }

    /// Sequence number of the last checkpoint; commits up to it can no longer be sent.
    pub fn base(&self) -> u64 {
        self.base
    }

    /// The last transaction of `actor` that was committed, or 0. A client that starts again from a snapshot drops
    /// what it had queued up to here.
    pub fn acked(&self, actor: ActorId) -> u64 {
        let before = self.acked.get(&actor).copied().unwrap_or(0);
        self.by_txn.range((actor, 0)..=(actor, u64::MAX)).next_back().map_or(before, |((_, txn), _)| *txn)
    }

    /// Commits after `seq`, in order. `None` when some of them were dropped at a checkpoint: the client
    /// starts again from the current state.
    pub fn log_since(&self, seq: u64) -> Option<&[Commit]> {
        let from = usize::try_from(seq.checked_sub(self.base)?).ok()?;
        self.log.get(from..)
    }

    /// Record a commit durably, then make it the current state.
    fn install(&mut self, commit: &Commit, state: Document) -> Result<(), StoreError> {
        if let Some(store) = &mut self.store {
            store.append(&commit.encode())?;
        }
        self.state = state;
        if commit.txn != 0 {
            self.by_txn.insert((commit.actor, commit.txn), self.log.len());
        }
        self.log.push(commit.clone());
        Ok(())
    }

    /// Drop deleted content whose deletions were all committed before `horizon`, as a log entry every
    /// replica applies. `None` if the state could not be purged or stored, which leaves it untouched.
    pub fn purge(&mut self, horizon: u64) -> Option<Commit> {
        let purged = self.state.purge_before(horizon).ok()?;
        let seq = self.seq().saturating_add(1);
        let commit = self.sealed(&purged, seq, ActorId::new(0), 0, CommitBody::Purge { horizon });
        self.install(&commit, purged).ok()?;
        Some(commit)
    }

    /// Commit a transaction whole, or record its refusal. Resubmitting returns the original commit.
    pub fn submit(&mut self, txn: &Txn) -> Result<Commit, SubmitError> {
        if let Some(commit) = self.by_txn.get(&(txn.actor, txn.id)).and_then(|index| self.log.get(*index)) {
            return Ok(commit.clone());
        }
        let answered = self.acked.get(&txn.actor).is_some_and(|last| txn.id <= *last);
        if txn.base_seq < self.base || answered {
            return Err(SubmitError::Stale);
        }
        let seq = self.seq().saturating_add(1);
        let counter = self.repair_counter();
        let (state, body) = match self.state.apply_txn(txn.actor, &txn.ops, &*self.policy, seq) {
            Ok(next) => {
                if let Some((extra, state)) = self.repaired(&next, &txn.ops, seq) {
                    (state, CommitBody::Ops(txn.ops.iter().cloned().chain(extra).collect()))
                } else {
                    (next, CommitBody::Ops(Arc::clone(&txn.ops)))
                }
            }
            Err((reason, op_index)) => (self.state.clone(), CommitBody::Refused { reason, op_index }),
        };
        let commit = self.sealed(&state, seq, txn.actor, txn.id, body);
        if let Err(error) = self.install(&commit, state) {
            // Nothing was committed, so the ids a repair took are free again.
            if let (Some((_, _, used)), Some(counter)) = (&mut self.repair, counter) {
                *used = counter;
            }
            return Err(SubmitError::Store(error));
        }
        Ok(commit)
    }

    /// Store the current state as a checkpoint and drop the log before it. Clients that have not seen
    /// every commit up to here will be told to start again.
    pub fn checkpoint(&mut self) -> Result<(), StoreError> {
        let mut acked = self.acked.clone();
        for (actor, txn) in self.by_txn.keys() {
            let last = acked.entry(*actor).or_default();
            *last = (*last).max(*txn);
        }
        let seq = self.seq();
        if let Some(store) = &mut self.store {
            let mut bytes = vec![CHECKPOINT_VERSION];
            let mut put = |value: u64| bytes.extend_from_slice(&value.to_le_bytes());
            put(seq);
            put(self.repair.as_ref().map_or(0, |(_, _, counter)| *counter));
            put(u64::try_from(acked.len()).unwrap_or(u64::MAX));
            for (actor, txn) in &acked {
                put(actor.get());
                put(*txn);
            }
            bytes.extend(self.state.snapshot());
            store.checkpoint(&bytes)?;
        }
        self.base = seq;
        self.acked = acked;
        self.log.clear();
        self.by_txn.clear();
        Ok(())
    }

    /// Keep every commit in `store` from now on, and continue from what it already holds: its checkpoint
    /// and the commits after it. With an empty store the sequencer keeps the state it was made with.
    pub fn with_store(self, store: Box<dyn Store>) -> Result<Self, OpenError> {
        self.with_store_observing(store, |_| {})
    }

    /// Open a store and report actors already represented in its checkpoint
    /// or log. A snapshot can have writers without an acknowledged transaction
    /// in this store. Only use these observations after a successful open.
    pub fn with_store_observing(
        mut self,
        mut store: Box<dyn Store>,
        mut observe: impl FnMut(ActorId),
    ) -> Result<Self, OpenError> {
        let (checkpoint, records) = store.load().map_err(OpenError::Store)?;
        if let Some(bytes) = checkpoint {
            let bad = OpenError::Decode(DecodeError::Truncated);
            let (version, body) = bytes.split_first().ok_or(OpenError::Decode(DecodeError::Truncated))?;
            if *version != CHECKPOINT_VERSION {
                return Err(OpenError::Decode(DecodeError::Version));
            }
            let mut rest = body;
            let mut take = || -> Option<u64> {
                let (head, tail) = rest.split_at_checked(8)?;
                rest = tail;
                head.try_into().ok().map(u64::from_le_bytes)
            };
            let (Some(seq), Some(counter), Some(actors)) = (take(), take(), take()) else {
                return Err(bad);
            };
            for _ in 0..actors {
                let (Some(actor), Some(txn)) = (take(), take()) else {
                    return Err(bad);
                };
                observe(ActorId::new(actor));
                self.acked.insert(ActorId::new(actor), txn);
            }
            self.state = Document::from_snapshot_observing(rest, |actor, next| {
                observe(actor);
                if let Some((repairer, _, used)) = &mut self.repair
                    && *repairer == actor
                {
                    *used = (*used).max(next);
                }
            })
            .map_err(OpenError::Decode)?;
            self.base = seq;
            if let Some((_, _, used)) = &mut self.repair {
                *used = (*used).max(counter);
            }
        }
        for record in records {
            let commit = Commit::decode(&record).map_err(OpenError::Decode)?;
            let wrong = OpenError::Inconsistent { seq: commit.seq };
            if commit.seq != self.seq().saturating_add(1) {
                return Err(wrong);
            }
            let applied = match &commit.body {
                CommitBody::Ops(ops) => self.state.apply_all_at(ops, commit.seq).ok(),
                CommitBody::Refused { .. } => Some(self.state.clone()),
                CommitBody::Purge { horizon } => self.state.purge_before(*horizon).ok(),
            };
            let Some(state) = applied else {
                return Err(wrong);
            };
            if commit.state_hash.is_some_and(|hash| hash != state.state_hash()) {
                return Err(wrong);
            }
            observe(commit.actor);
            self.used_by_repair(&commit);
            self.state = state;
            if commit.txn != 0 {
                self.by_txn.insert((commit.actor, commit.txn), self.log.len());
            }
            self.log.push(commit);
        }
        self.versions = versions::load(&mut *store)?;
        self.store = Some(store);
        Ok(self)
    }

    /// Move the repair counter past every id of the repairing actor that a stored commit created.
    fn used_by_repair(&mut self, commit: &Commit) {
        let (Some((actor, _, used)), CommitBody::Ops(ops)) = (&mut self.repair, &commit.body) else {
            return;
        };
        for op in ops.iter() {
            let made = match op {
                Op::InsertNode { id, .. } => Some(*id),
                Op::InsertText { id0, text, .. } => {
                    id0.offset(u64::try_from(text.chars().count()).unwrap_or(0).saturating_sub(1)).ok()
                }
                Op::Delete { op, .. }
                | Op::Restore { op, .. }
                | Op::Merge { op, .. }
                | Op::SetAttr { op, .. }
                | Op::SetKind { op, .. } => Some(*op),
                _ => None,
            };
            if let Some(id) = made.filter(|id| id.actor() == *actor) {
                *used = (*used).max(id.counter().saturating_add(1));
            }
        }
    }
}

const CHECKPOINT_VERSION: u8 = 1;
