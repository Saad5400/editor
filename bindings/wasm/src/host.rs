//! The sequencer a page runs while it holds the lease an application granted (ADR 0082), as the shell
//! holds it: transactions in as bytes, commits out as bytes, and what is not saved yet for the save.

use std::collections::BTreeMap;
use std::sync::Arc;

use ed_api::model::{Document, Op, Policy};
use ed_api::{CommitRepair, Plugin, Registry};
use ed_base::ActorId;
use ed_model::{Commit, CommitBody, Txn};

use crate::wire::Out;

/// Each actor does what the seat said for it allows, everyone else what the writers' seat allows.
struct Seats {
    writers: Arc<dyn Policy>,
    said: BTreeMap<ActorId, Option<Arc<dyn Policy>>>,
}

impl Policy for Seats {
    fn allows(&self, actor: ActorId, op: &Op, state: &Document) -> bool {
        match self.said.get(&actor) {
            Some(Some(policy)) => policy.allows(actor, op, state),
            Some(None) => false,
            None => self.writers.allows(actor, op, state),
        }
    }
}

/// `actor:number,actor:number`: what the shell hands over as words.
fn pairs(said: &str) -> impl Iterator<Item = (u64, &str)> {
    said.split(',').filter_map(|pair| {
        let (actor, value) = pair.split_once(':')?;
        Some((actor.trim().parse().ok()?, value.trim()))
    })
}

#[derive(Debug)]
pub struct Sequencing(ed_sync::Host);

impl Sequencing {
    /// Go on from the saved `snapshot` at `seq` in `term`. `acked` and `seats` as `actor:value` pairs
    /// between commas: the last transaction saved of each, and the seat of those whose seat is not the
    /// writers' (`-` for none). `seated` makes a seat's policy.
    #[allow(clippy::too_many_arguments, reason = "each is what the application said")]
    pub fn resume(
        plugins: &[Arc<dyn Plugin>],
        seated: fn(&str) -> Arc<dyn Policy>,
        snapshot: &[u8],
        seq: u64,
        term: u64,
        repair_next: u64,
        acked: &str,
        writers: &str,
        seats: &str,
    ) -> Result<Self, String> {
        let registry = Arc::new(Registry::build(plugins).map_err(|error| format!("{error:?}"))?);
        let acked =
            pairs(acked).filter_map(|(actor, txn)| Some((ActorId::new(actor), txn.parse().ok()?))).collect();
        let said = pairs(seats)
            .map(|(actor, seat)| (ActorId::new(actor), (seat != "-").then(|| seated(seat))))
            .collect();
        let policy = Arc::new(Seats { writers: seated(writers), said });
        let repair = Arc::new(CommitRepair(registry));
        ed_sync::Host::resume(snapshot, seq, term, repair_next, acked, policy, repair)
            .map(Self)
            .map_err(|error| format!("{error:?}"))
    }

    /// The commit a transaction made, its bytes; nothing when it cannot be read or was saved before.
    pub fn submit(&mut self, txn: &[u8]) -> Vec<u8> {
        let Ok(txn) = Txn::decode(txn) else { return Vec::new() };
        self.0.submit(&txn).map(|commit| commit.encode()).unwrap_or_default()
    }

    /// The commits after `seq`, each a run of bytes, after a word that is 1; a word that is 0 where
    /// they are not all kept.
    pub fn log_since(&self, seq: u64) -> Vec<u8> {
        let mut out = Out::default();
        match self.0.log_since(seq) {
            Some(commits) => {
                out.word(1);
                for commit in commits {
                    out.bytes(&commit.encode());
                }
            }
            None => out.word(0),
        }
        out.0
    }

    /// What is not saved yet: for each commit its number (two words) and its transaction's bytes.
    pub fn unsaved(&self) -> Vec<u8> {
        let mut out = Out::default();
        for (seq, txn) in self.0.unsaved() {
            out.long(*seq);
            out.bytes(&txn.encode());
        }
        out.0
    }

    pub fn saved(&mut self, seq: u64) {
        self.0.saved(seq);
    }

    pub fn seq(&self) -> u64 {
        self.0.seq()
    }

    pub fn term(&self) -> u64 {
        self.0.term()
    }

    pub fn repair_next(&self) -> u64 {
        self.0.repair_next()
    }

    pub fn state_hash(&self) -> String {
        format!("{:032x}", self.0.state().state_hash())
    }

    /// Per actor the last transaction taken, as `actor:txn` pairs between commas.
    pub fn acked(&self) -> String {
        self.0
            .acked()
            .iter()
            .map(|(actor, txn)| format!("{}:{txn}", actor.get()))
            .collect::<Vec<_>>()
            .join(",")
    }

    pub fn snapshot(&self) -> Vec<u8> {
        self.0.state().snapshot()
    }

    /// The transaction a commit of another term was made of: its first `own` operations, the rest
    /// being that term's repairs. What a new host submits again, in the order they were committed.
    pub fn carried(commit: &[u8], own: u32) -> Vec<u8> {
        let Ok(commit) = Commit::decode(commit) else { return Vec::new() };
        let CommitBody::Ops(ops) = &commit.body else { return Vec::new() };
        let ops: Vec<Op> = ops.iter().take(usize::try_from(own).unwrap_or(usize::MAX)).cloned().collect();
        Txn { actor: commit.actor, id: commit.txn, base_seq: commit.seq.saturating_sub(1), ops: ops.into() }
            .encode()
    }
}
