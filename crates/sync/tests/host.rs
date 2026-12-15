//! A host resumed from what an application saved, and the same transactions replayed by the application.
#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    reason = "test code"
)]

use std::collections::BTreeMap;
use std::sync::Arc;

use ed_base::{ActorId, ElemId};
use ed_model::{
    AllowAll, AttrKey, AttrValue, CommitBody, Document, KindId, NodePos, Op, Policy, Repair, Shape, Txn,
};
use ed_sync::{Host, SubmitError, repair_actor};

fn id(actor: u64, counter: u64) -> ElemId {
    ElemId::new(ActorId::new(actor), counter).unwrap()
}

const MARK: AttrKey = AttrKey(3);

/// Marks every node a transaction puts in, with an id of the repairing actor.
struct Marks;

impl Repair for Marks {
    fn repair(&self, actor: ActorId, _: &Document, _: &Document, ops: &[Op], counter: &mut u64) -> Vec<Op> {
        let mut extra = Vec::new();
        for op in ops {
            if let Op::InsertNode { id: node, .. } = op {
                let op = ElemId::new(actor, *counter).unwrap();
                *counter += 1;
                extra.push(Op::SetAttr { op, node: *node, key: MARK, value: Some(AttrValue::Int(1)) });
            }
        }
        extra
    }
}

/// Only the actors it names may write.
struct Only(Vec<u64>);

impl Policy for Only {
    fn allows(&self, actor: ActorId, _: &Op, _: &Document) -> bool {
        self.0.contains(&actor.get())
    }
}

fn base() -> Vec<u8> {
    Document::new(id(1, 1), KindId(7)).snapshot()
}

fn insert(actor: u64, txn: u64, counter: u64) -> Txn {
    let op = Op::InsertNode {
        id: id(actor, counter),
        kind: KindId(8),
        shape: Shape::Inline,
        pos: NodePos::FirstIn(id(1, 1)),
    };
    Txn { actor: ActorId::new(actor), id: txn, base_seq: 0, ops: vec![op].into() }
}

fn host(snapshot: &[u8], seq: u64, term: u64, repair_next: u64, policy: Arc<dyn Policy>) -> Host {
    Host::resume(snapshot, seq, term, repair_next, BTreeMap::new(), policy, Arc::new(Marks)).unwrap()
}

fn repair_ids(ops: &CommitBody) -> Vec<ElemId> {
    let CommitBody::Ops(ops) = ops else { return Vec::new() };
    ops.iter().filter_map(|op| if let Op::SetAttr { op, .. } = op { Some(*op) } else { None }).collect()
}

#[test]
fn two_terms_repair_with_ids_of_their_own() {
    let mut third = host(&base(), 0, 3, 1, Arc::new(AllowAll));
    let mut fourth = host(&base(), 0, 4, 1, Arc::new(AllowAll));
    let one = third.submit(&insert(100, 1, 1)).unwrap();
    let other = fourth.submit(&insert(100, 1, 1)).unwrap();
    assert_eq!(repair_ids(&one.body), [ElemId::new(repair_actor(3), 1).unwrap()]);
    assert_eq!(repair_ids(&other.body), [ElemId::new(repair_actor(4), 1).unwrap()]);
}

#[test]
fn a_resumed_host_takes_up_the_repair_counter_the_application_kept() {
    let mut first = host(&base(), 0, 5, 1, Arc::new(AllowAll));
    first.submit(&insert(100, 1, 1)).unwrap();
    // The user's own mark wins over the repair's: the snapshot no longer shows the repair's id.
    let over = Op::SetAttr { op: id(100, 2), node: id(100, 1), key: MARK, value: Some(AttrValue::Int(2)) };
    first.submit(&Txn { actor: ActorId::new(100), id: 2, base_seq: 1, ops: vec![over].into() }).unwrap();
    let (saved, kept) = (first.state().snapshot(), first.repair_next());
    assert_eq!(kept, 2);
    let mut next = host(&saved, first.seq(), 5, kept, Arc::new(AllowAll));
    let made = next.submit(&insert(100, 3, 3)).unwrap();
    assert_eq!(repair_ids(&made.body), [ElemId::new(repair_actor(5), 2).unwrap()]);
}

#[test]
fn the_application_replaying_what_a_host_made_gets_its_state_and_drops_only_who_may_not_write() {
    let mut page = host(&base(), 0, 2, 1, Arc::new(AllowAll));
    for txn in [insert(100, 1, 1), insert(200, 1, 1), insert(100, 2, 2)] {
        page.submit(&txn).unwrap();
    }
    let mut same = host(&base(), 0, 2, 1, Arc::new(Only(vec![100, 200])));
    for (_, txn) in page.unsaved() {
        same.submit(txn).unwrap();
    }
    assert_eq!(same.state().state_hash(), page.state().state_hash());
    assert_eq!((same.seq(), same.repair_next()), (page.seq(), page.repair_next()));
    // An actor who may not write keeps its place in the log and nothing else changes.
    let mut filtered = host(&base(), 0, 2, 1, Arc::new(Only(vec![100])));
    let bodies: Vec<_> = page.unsaved().iter().map(|(_, txn)| filtered.submit(txn).unwrap().body).collect();
    assert!(matches!(bodies[1], CommitBody::Refused { .. }));
    assert!(matches!(bodies[2], CommitBody::Ops(_)));
    assert_eq!(filtered.seq(), 3);
    assert_ne!(filtered.state().state_hash(), page.state().state_hash());
}

#[test]
fn what_was_saved_is_not_taken_again_and_a_save_drops_what_it_kept() {
    let mut page = host(&base(), 0, 1, 1, Arc::new(AllowAll));
    page.submit(&insert(100, 1, 1)).unwrap();
    page.submit(&insert(100, 2, 2)).unwrap();
    page.saved(1);
    assert_eq!(page.unsaved().iter().map(|(seq, _)| *seq).collect::<Vec<_>>(), [2]);
    // The log keeps only what came after the save: a page behind it starts again from the saved document.
    assert!(page.log_since(0).is_none());
    assert!(page.log_since(1).is_some_and(|log| log.len() == 1 && log[0].seq == 2));
    assert!(matches!(page.submit(&insert(100, 1, 1)), Err(SubmitError::Stale)));
    assert_eq!(page.submit(&insert(100, 2, 2)).unwrap().seq, 2);
    let acked = page.acked();
    let mut next =
        Host::resume(&page.state().snapshot(), 2, 2, 1, acked, Arc::new(AllowAll), Arc::new(Marks)).unwrap();
    assert!(matches!(next.submit(&insert(100, 2, 2)), Err(SubmitError::Stale)));
    // A transaction made on an older state than the resumed one is still taken.
    let late = Txn { base_seq: 0, ..insert(100, 3, 3) };
    assert_eq!(next.submit(&late).unwrap().seq, 3);
    assert!(next.log_since(2).is_some_and(|log| log.len() == 1));
}
