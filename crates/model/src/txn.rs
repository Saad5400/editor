//! Transactions, commits and the permission hook.

use core::fmt;
use std::sync::Arc;

use ed_base::ActorId;

use crate::doc::Document;
use crate::op::Op;
use crate::types::Fail;

/// What one actor submits: applied whole or not at all.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Txn {
    pub actor: ActorId,
    /// Unique per actor; a resubmission carries the same id.
    pub id: u64,
    /// The last commit the author had seen.
    pub base_seq: u64,
    pub ops: Arc<[Op]>,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum CommitBody {
    Ops(Arc<[Op]>),
    /// The transaction had no effect. It still takes a place in the log.
    Refused {
        reason: Fail,
        op_index: usize,
    },
    /// Every replica drops the deleted content whose deletions were all committed before `horizon`.
    Purge {
        horizon: u64,
    },
}

/// One entry of the server-ordered log.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Commit {
    pub seq: u64,
    pub actor: ActorId,
    pub txn: u64,
    pub body: CommitBody,
    /// The server's state hash after this commit, on the commits that carry one.
    pub state_hash: Option<u128>,
}

/// Decides whether an actor may apply an operation to a state. Must be deterministic.
pub trait Policy: Send + Sync {
    fn allows(&self, actor: ActorId, op: &Op, state: &Document) -> bool;
}

/// Adds operations to a commit that put right what concurrent edits broke. Must be deterministic.
pub trait Repair: Send + Sync {
    /// `before` and `after` are the server's state around the transaction's `ops`. New ids come from
    /// `actor`, starting at `counter`, which is moved past the ids used.
    fn repair(
        &self,
        actor: ActorId,
        before: &Document,
        after: &Document,
        ops: &[Op],
        counter: &mut u64,
    ) -> Vec<Op>;
}

impl fmt::Debug for dyn Repair {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Repair")
    }
}

/// Allows everything.
#[derive(Clone, Copy, Debug, Default)]
pub struct AllowAll;

impl Policy for AllowAll {
    fn allows(&self, _: ActorId, _: &Op, _: &Document) -> bool {
        true
    }
}

impl fmt::Debug for dyn Policy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Policy")
    }
}

impl Document {
    /// Apply a transaction atomically under `policy`; on refusal, the reason and the index of the operation.
    pub fn apply_txn(
        &self,
        actor: ActorId,
        ops: &[Op],
        policy: &dyn Policy,
        seq: u64,
    ) -> Result<Self, (Fail, usize)> {
        let mut next = self.clone();
        for (index, op) in ops.iter().enumerate() {
            if !policy.allows(actor, op, &next) {
                return Err((Fail::Denied, index));
            }
            next = next.apply_at(op, seq).map_err(|fail| (fail, index))?.0;
        }
        Ok(next)
    }
}
