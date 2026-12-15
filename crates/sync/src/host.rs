//! A sequencer for one term an application granted (ADR 0082): a page runs it while it holds the
//! lease, and the application runs the same over what that page saves, with the seats it knows.

use std::collections::BTreeMap;
use std::sync::Arc;

use ed_base::ActorId;
use ed_model::{Commit, DecodeError, Document, Policy, Repair, Txn};

use crate::{Sequencer, SubmitError};

/// The bit of the actors that repair commits: one per term, `REPAIR_BIT | term`. No page is given one.
pub const REPAIR_BIT: u64 = 1 << 62;

/// The actor whose ids the repairs of a term are made of.
pub fn repair_actor(term: u64) -> ActorId {
    ActorId::new(REPAIR_BIT | (term & (REPAIR_BIT - 1)))
}

/// A sequencer resumed from what the application saved, keeping each commit's transaction until it is saved.
#[derive(Debug)]
pub struct Host {
    sequencer: Sequencer,
    term: u64,
    /// The transactions after the last save, each with the number of the commit made of it.
    made: Vec<(u64, Txn)>,
}

impl Host {
    /// Go on from `snapshot`, saved at commit `seq`, in `term`. `repair_next` is the first counter of the
    /// term's repair actor the application has seen unused: a snapshot does not show every id a repair
    /// took, since an attribute keeps only its last writer. `acked` is, per actor, the last transaction saved.
    pub fn resume(
        snapshot: &[u8],
        seq: u64,
        term: u64,
        repair_next: u64,
        acked: BTreeMap<ActorId, u64>,
        policy: Arc<dyn Policy>,
        repair: Arc<dyn Repair>,
    ) -> Result<Self, DecodeError> {
        let actor = repair_actor(term);
        let mut next = repair_next.max(1);
        let state = Document::from_snapshot_observing(snapshot, |who, unused| {
            if who == actor {
                next = next.max(unused);
            }
        })?;
        let sequencer = Sequencer::new(state, policy)
            .with_hash_every(16)
            .with_repair(actor, next, repair)
            .resumed(seq, acked);
        Ok(Self { sequencer, term, made: Vec::new() })
    }

    pub fn term(&self) -> u64 {
        self.term
    }

    pub fn state(&self) -> &Document {
        self.sequencer.state()
    }

    pub fn seq(&self) -> u64 {
        self.sequencer.seq()
    }

    /// The first counter of the term's repair actor not used yet: what the application keeps at a save.
    pub fn repair_next(&self) -> u64 {
        self.sequencer.repair_counter().unwrap_or(1)
    }

    /// Per actor, the last transaction taken, saved or not.
    pub fn acked(&self) -> BTreeMap<ActorId, u64> {
        self.sequencer.all_acked()
    }

    /// Commit a transaction, or record its refusal. One made on a state older than the resumed one is
    /// taken as made on that state: nothing is transformed, and what was saved is told apart by `acked`.
    pub fn submit(&mut self, txn: &Txn) -> Result<Commit, SubmitError> {
        let before = self.sequencer.seq();
        let mut txn = txn.clone();
        txn.base_seq = txn.base_seq.max(self.sequencer.base());
        let commit = self.sequencer.submit(&txn)?;
        if commit.seq > before {
            self.made.push((commit.seq, txn));
        }
        Ok(commit)
    }

    /// Commits after `seq`, in order; `None` when `seq` is before the resumed state or after the last commit.
    pub fn log_since(&self, seq: u64) -> Option<&[Commit]> {
        self.sequencer.log_since(seq)
    }

    /// What is not saved yet: each commit's number and the transaction it was made of, in order.
    pub fn unsaved(&self) -> &[(u64, Txn)] {
        &self.made
    }

    /// The application saved every commit up to `seq`: they leave the log, so it never outgrows a save.
    pub fn saved(&mut self, seq: u64) {
        self.made.retain(|(made, _)| *made > seq);
        self.sequencer.forget_through(seq);
    }
}
