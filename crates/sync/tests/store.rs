//! The log survives a restart, a crash in the middle of a write, and a checkpoint.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::too_many_lines,
    clippy::cast_possible_truncation,
    reason = "test code"
)]

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use ed_base::{ActorId, ElemId, IdRangeSet};
use ed_model::{AllowAll, Anchor, Commit, Document, KindId, NodePos, Op, Shape, TextProps, Txn};
use ed_sync::{FileStore, Loaded, MemoryStore, Sequencer, Store, StoreError, SubmitError};
use proptest::prelude::*;
use proptest::sample::Index;

fn cases(default: u32) -> u32 {
    std::env::var("ED_CASES").ok().and_then(|value| value.parse().ok()).unwrap_or(default)
}

fn id(actor: u64, counter: u64) -> ElemId {
    ElemId::new(ActorId::new(actor), counter).unwrap()
}

fn blank() -> Document {
    Document::new(id(1, 1), KindId(7))
}

/// A memory store the test keeps a handle to, so it can look at and damage what was stored.
#[derive(Clone, Debug, Default)]
struct Shared(Arc<Mutex<MemoryStore>>);

impl Store for Shared {
    fn append(&mut self, record: &[u8]) -> Result<(), StoreError> {
        self.0.lock().unwrap().append(record)
    }

    fn checkpoint(&mut self, bytes: &[u8]) -> Result<(), StoreError> {
        self.0.lock().unwrap().checkpoint(bytes)
    }

    fn load(&mut self) -> Result<Loaded, StoreError> {
        self.0.lock().unwrap().load()
    }

    fn put(&mut self, key: u64, bytes: &[u8]) -> Result<(), StoreError> {
        self.0.lock().unwrap().put(key, bytes)
    }

    fn get(&mut self, key: u64) -> Result<Option<Vec<u8>>, StoreError> {
        self.0.lock().unwrap().get(key)
    }

    fn remove(&mut self, key: u64) -> Result<(), StoreError> {
        self.0.lock().unwrap().remove(key)
    }

    fn keys(&mut self) -> Result<Vec<u64>, StoreError> {
        self.0.lock().unwrap().keys()
    }
}

fn open(store: Box<dyn Store>) -> Sequencer {
    Sequencer::new(blank(), Arc::new(AllowAll)).with_hash_every(3).with_store(store).unwrap()
}

#[derive(Clone, Debug)]
enum Step {
    Block(u8),
    Text(u8, Index, String),
    Delete(u8, Index),
    /// Names an id that does not exist, so the server records a refusal.
    Bad(u8),
    Purge,
    Checkpoint,
    Restart,
    /// Restart after losing this many bytes from the end of the log.
    Torn(Index),
    Resubmit(Index),
}

fn step() -> impl Strategy<Value = Step> {
    let actor = 0u8..3;
    prop_oneof![
        4 => actor.clone().prop_map(Step::Block),
        6 => (actor.clone(), any::<Index>(), "[a-zم]{1,4}").prop_map(|(a, at, text)| Step::Text(a, at, text)),
        3 => (actor.clone(), any::<Index>()).prop_map(|(a, at)| Step::Delete(a, at)),
        1 => actor.prop_map(Step::Bad),
        1 => Just(Step::Purge),
        2 => Just(Step::Checkpoint),
        2 => Just(Step::Restart),
        2 => any::<Index>().prop_map(Step::Torn),
        2 => any::<Index>().prop_map(Step::Resubmit),
    ]
}

/// What the test remembers about one committed sequence number.
#[derive(Clone)]
struct Seen {
    hash: u128,
    commit: Commit,
    txn: Option<Txn>,
}

struct World {
    store: Shared,
    server: Sequencer,
    seen: BTreeMap<u64, Seen>,
    counters: [u64; 3],
    txns: [u64; 3],
}

impl World {
    fn blocks(&self) -> Vec<ElemId> {
        let ed_model::Body::Blocks(children) = self.server.state().root().body() else { panic!() };
        children.iter().filter(|child| child.node().is_live()).map(|child| child.node().id()).collect()
    }

    fn fresh(&mut self, actor: u8, n: u64) -> ElemId {
        let first = id(10 + u64::from(actor), self.counters[actor as usize]);
        self.counters[actor as usize] += n;
        first
    }

    fn submit(&mut self, actor: u8, ops: Vec<Op>) {
        self.txns[actor as usize] += 1;
        let txn = Txn {
            actor: ActorId::new(10 + u64::from(actor)),
            id: self.txns[actor as usize],
            base_seq: self.server.seq(),
            ops: ops.into(),
        };
        let commit = self.server.submit(&txn).unwrap();
        assert_eq!(commit.seq, self.server.seq());
        self.note(commit, Some(txn));
    }

    fn note(&mut self, commit: Commit, txn: Option<Txn>) {
        let hash = self.server.state().state_hash();
        self.seen.insert(commit.seq, Seen { hash, commit, txn });
    }

    /// Open the store again and check that it holds exactly the commits that were stored whole.
    fn restart(&mut self, lost: usize) {
        let before = self.server.seq();
        let cut = {
            let mut store = self.store.0.lock().unwrap();
            let keep = store.log.len().saturating_sub(lost);
            store.log.truncate(keep);
            ed_sync::unframe(&store.log).len() as u64
        };
        self.server = open(Box::new(self.store.clone()));
        let seq = self.server.seq();
        assert_eq!(seq, self.server.base() + cut, "the log holds a commit that was not stored whole");
        assert!(seq <= before);
        if lost == 0 {
            assert_eq!(seq, before, "a restart lost a commit");
        }
        if let Some(seen) = self.seen.get(&seq) {
            assert_eq!(self.server.state().state_hash(), seen.hash, "the state after a restart differs");
        }
        self.seen.retain(|at, _| *at <= seq);
        // Ids and transaction numbers of lost commits may be used again; start well past them.
        for counter in &mut self.counters {
            *counter += 1000;
        }
        for (actor, txn) in self.txns.iter_mut().enumerate() {
            *txn = self.server.acked(ActorId::new(10 + actor as u64));
        }
        self.server.state().check().unwrap();
    }

    fn play(&mut self, step: &Step) {
        match step {
            Step::Block(actor) => {
                let node = self.fresh(*actor, 1);
                let pos =
                    self.blocks().last().map_or(NodePos::FirstIn(id(1, 1)), |last| NodePos::After(*last));
                self.submit(
                    *actor,
                    vec![Op::InsertNode { id: node, kind: KindId(8), shape: Shape::Inline, pos }],
                );
            }
            Step::Text(actor, at, text) => {
                let blocks = self.blocks();
                if blocks.is_empty() {
                    return;
                }
                let block = blocks[at.index(blocks.len())];
                let id0 = self.fresh(*actor, text.chars().count() as u64);
                let op = Op::InsertText {
                    id0,
                    at: Anchor::Start(block),
                    text: Arc::from(text.as_str()),
                    props: TextProps::Inherit,
                };
                self.submit(*actor, vec![op]);
            }
            Step::Delete(actor, at) => {
                let blocks = self.blocks();
                if blocks.is_empty() {
                    return;
                }
                let block = blocks[at.index(blocks.len())];
                let mut elems = IdRangeSet::new();
                elems.insert_id(block);
                let op = self.fresh(*actor, 1);
                self.submit(*actor, vec![Op::Delete { op, elems }]);
            }
            Step::Bad(actor) => {
                let mut elems = IdRangeSet::new();
                elems.insert_id(id(99, 1));
                let op = self.fresh(*actor, 1);
                self.submit(*actor, vec![Op::Delete { op, elems }]);
            }
            Step::Purge => {
                if let Some(commit) = self.server.purge(self.server.seq()) {
                    self.note(commit, None);
                }
            }
            Step::Checkpoint => {
                let (seq, hash) = (self.server.seq(), self.server.state().state_hash());
                self.server.checkpoint().unwrap();
                assert_eq!((self.server.seq(), self.server.base()), (seq, seq));
                assert_eq!(self.server.state().state_hash(), hash);
                assert_eq!(self.server.log_since(seq).unwrap(), []);
                assert!(seq == 0 || self.server.log_since(seq - 1).is_none());
            }
            Step::Restart => self.restart(0),
            Step::Torn(lost) => {
                let len = self.store.0.lock().unwrap().log.len();
                self.restart(lost.index(len + 1));
            }
            Step::Resubmit(which) => {
                let known: Vec<Seen> =
                    self.seen.values().filter(|seen| seen.txn.is_some()).cloned().collect();
                if known.is_empty() {
                    return;
                }
                let seen = &known[which.index(known.len())];
                let (seq, hash) = (self.server.seq(), self.server.state().state_hash());
                match self.server.submit(seen.txn.as_ref().unwrap()) {
                    Ok(commit) => {
                        assert!(seen.commit.seq > self.server.base());
                        assert_eq!(commit, seen.commit, "a resubmission got a different answer");
                    }
                    Err(SubmitError::Stale) => assert!(seen.commit.seq <= self.server.base()),
                    Err(other) => panic!("{other}"),
                }
                assert_eq!((self.server.seq(), self.server.state().state_hash()), (seq, hash));
            }
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: cases(256), ..ProptestConfig::default() })]

    /// Whatever is committed is there after a restart; a crash loses only commits whose write was cut
    /// short; a resubmitted transaction gets its first answer or is told to start again, never a second
    /// commit.
    #[test]
    fn the_log_survives_restarts_crashes_and_checkpoints(steps in prop::collection::vec(step(), 1..60)) {
        let store = Shared::default();
        let server = open(Box::new(store.clone()));
        let mut world = World { store, server, seen: BTreeMap::new(), counters: [1; 3], txns: [0; 3] };
        for step in &steps {
            world.play(step);
        }
        world.restart(0);
    }
}

// The server's store is not run inside wasm; there is no disk there to test it on.
#[cfg(not(target_family = "wasm"))]
#[test]
fn a_directory_on_disk_holds_the_log() {
    let dir = std::env::temp_dir().join(format!("ed-store-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let open_dir = || open(Box::new(FileStore::open(&dir).unwrap()));
    let insert = |n: u64, base: u64| Txn {
        actor: ActorId::new(10),
        id: n,
        base_seq: base,
        ops: vec![Op::InsertNode {
            id: id(10, n),
            kind: KindId(8),
            shape: Shape::Inline,
            pos: NodePos::FirstIn(id(1, 1)),
        }]
        .into(),
    };

    let mut server = open_dir();
    let first = server.submit(&insert(1, 0)).unwrap();
    server.submit(&insert(2, 1)).unwrap();
    let hash = server.state().state_hash();
    drop(server);

    let mut server = open_dir();
    assert_eq!((server.seq(), server.state().state_hash()), (2, hash));
    assert_eq!(server.submit(&insert(1, 0)).unwrap(), first);
    server.checkpoint().unwrap();
    server.submit(&insert(3, 2)).unwrap();
    server.submit(&insert(4, 3)).unwrap();
    let hash = server.state().state_hash();
    drop(server);

    let mut server = open_dir();
    assert_eq!((server.base(), server.seq(), server.state().state_hash()), (2, 4, hash));
    assert!(matches!(server.submit(&insert(1, 0)), Err(SubmitError::Stale)));
    assert_eq!(server.acked(ActorId::new(10)), 4);
    drop(server);

    // A crash in the middle of the last write: the half-written commit is gone, the rest is intact, and
    // the next commit lands after the intact part.
    let log = dir.join("log.1");
    let len = std::fs::metadata(&log).unwrap().len();
    std::fs::OpenOptions::new().write(true).open(&log).unwrap().set_len(len - 3).unwrap();
    let mut server = open_dir();
    assert_eq!(server.seq(), 3);
    server.submit(&insert(4, 3)).unwrap();
    drop(server);
    assert_eq!(open_dir().seq(), 4);

    // Versions live beside the log and outlast checkpoints and restarts.
    let mut server = open_dir();
    let named = server.save_version(Some("signed copy"), 100).unwrap().unwrap();
    assert_eq!(server.save_version(None, 101).unwrap(), None, "an automatic save of an unchanged document");
    let at_named = server.state().visible_hash();
    server.submit(&insert(5, 4)).unwrap();
    server.save_version(None, 102).unwrap().unwrap();
    server.submit(&insert(6, 5)).unwrap();
    server.save_version(None, 103).unwrap().unwrap();
    server.checkpoint().unwrap();
    drop(server);
    let mut server = open_dir();
    let listed: Vec<(u64, Option<&str>, u64)> = server
        .versions()
        .iter()
        .map(|version| (version.seq, version.name.as_deref(), version.time))
        .collect();
    assert_eq!(listed, [(4, Some("signed copy"), 100), (5, None, 102), (6, None, 103)]);
    assert_eq!(server.version(named.seq).unwrap().unwrap().visible_hash(), at_named);
    assert_eq!(named.visible_hash, at_named);
    server.prune_versions(1).unwrap();
    drop(server);
    let mut server = open_dir();
    let left: Vec<u64> = server.versions().iter().map(|version| version.seq).collect();
    assert_eq!(left, [4, 6], "pruning keeps named versions and the newest automatic ones");
    assert!(server.version(5).unwrap().is_none());
    drop(server);

    // A damaged checkpoint is an error, not an empty document.
    std::fs::write(dir.join("checkpoint"), b"damaged").unwrap();
    let opened =
        Sequencer::new(blank(), Arc::new(AllowAll)).with_store(Box::new(FileStore::open(&dir).unwrap()));
    assert!(opened.is_err());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_damaged_log_is_never_read_as_something_else() {
    let insert = |n: u64| Txn {
        actor: ActorId::new(10),
        id: n,
        base_seq: n - 1,
        ops: vec![Op::InsertNode {
            id: id(10, n),
            kind: KindId(8),
            shape: Shape::Inline,
            pos: NodePos::FirstIn(id(1, 1)),
        }]
        .into(),
    };
    let mut server = Sequencer::new(blank(), Arc::new(AllowAll)).with_hash_every(1);
    let commits: Vec<Commit> = (1..=4).map(|n| server.submit(&insert(n)).unwrap()).collect();
    let store_of = |commits: &[Commit]| {
        let mut store = MemoryStore::default();
        for commit in commits {
            store.append(&commit.encode()).unwrap();
        }
        store
    };
    let open_store = |store: MemoryStore| {
        Sequencer::new(blank(), Arc::new(AllowAll)).with_hash_every(1).with_store(Box::new(store))
    };
    assert_eq!(open_store(store_of(&commits)).unwrap().seq(), 4);

    // A commit missing from the middle, with and without a hash to give it away.
    let gap = [commits[0].clone(), commits[2].clone()];
    assert!(matches!(open_store(store_of(&gap)), Err(ed_sync::OpenError::Inconsistent { seq: 3 })));
    let unhashed = Commit { state_hash: None, ..commits[2].clone() };
    let gap = [commits[0].clone(), unhashed];
    assert!(matches!(open_store(store_of(&gap)), Err(ed_sync::OpenError::Inconsistent { seq: 3 })));
    // A commit whose recorded hash is not the hash of the state it leads to.
    let mut wrong = commits.clone();
    wrong[1].state_hash = Some(7);
    assert!(matches!(open_store(store_of(&wrong)), Err(ed_sync::OpenError::Inconsistent { seq: 2 })));
    // One flipped bit anywhere in the stored bytes: what opens is a prefix of the real log.
    let whole = store_of(&commits);
    for at in 0..whole.log.len() {
        let mut store = whole.clone();
        store.log[at] ^= 0x10;
        let opened = open_store(store).unwrap();
        assert!(opened.seq() < 4, "a flipped bit at {at} went unnoticed");
        let prefix = &commits[..opened.seq() as usize];
        assert_eq!(opened.log_since(0).unwrap(), prefix);
    }
}

#[test]
fn a_snapshot_can_hold_actors_and_repairs_that_never_wrote_to_this_store() {
    struct NoRepair;
    impl ed_model::Repair for NoRepair {
        fn repair(&self, _: ActorId, _: &Document, _: &Document, _: &[Op], _: &mut u64) -> Vec<Op> {
            Vec::new()
        }
    }

    let document = blank()
        .apply_all(&[
            Op::InsertNode {
                id: id(201, 1),
                kind: KindId(8),
                shape: Shape::Inline,
                pos: NodePos::FirstIn(id(1, 1)),
            },
            Op::InsertText {
                id0: id(2, 11),
                at: Anchor::Start(id(201, 1)),
                text: Arc::from("aب🙂"),
                props: TextProps::Inherit,
            },
        ])
        .unwrap();
    let disk = Shared::default();
    let mut server =
        Sequencer::new(document.clone(), Arc::new(AllowAll)).with_store(Box::new(disk.clone())).unwrap();
    server.checkpoint().unwrap();
    drop(server);
    for (start, expected) in [(1, 14), (19, 19)] {
        let mut writers = Vec::new();
        let opened = Sequencer::new(blank(), Arc::new(AllowAll))
            .with_repair(ActorId::new(2), start, Arc::new(NoRepair))
            .with_store_observing(Box::new(disk.clone()), |actor| writers.push(actor))
            .unwrap();
        assert_eq!(opened.repair_counter(), Some(expected));
        assert!(writers.contains(&ActorId::new(201)));
        assert_eq!(opened.acked(ActorId::new(201)), 0);
        assert_eq!(opened.state().state_hash(), document.state_hash());
    }
}
