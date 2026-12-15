//! The sequencer a page holding the lease runs, as the shell holds it.
#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    reason = "test code"
)]

use ed_base::{ActorId, ElemId};
use ed_bind_wasm::host::Sequencing;
use ed_model::{Anchor, Commit, CommitBody, Op, TextProps, Txn};

fn typed(actor: u64, txn: u64) -> Vec<u8> {
    let op = Op::InsertText {
        id0: ElemId::new(ActorId::new(actor), txn * 10).unwrap(),
        at: Anchor::Start(ElemId::new(ActorId::new(5), 2).unwrap()),
        text: "words ".into(),
        props: TextProps::Inherit,
    };
    Txn { actor: ActorId::new(actor), id: txn, base_seq: 0, ops: vec![op].into() }.encode()
}

#[test]
fn a_page_holding_the_lease_orders_writers_and_refuses_who_the_application_said_may_not() {
    let blank = ed_product_clm::blank_by(5).unwrap().snapshot();
    let mut host = Sequencing::resume(
        &ed_product_clm::plugins(),
        ed_product_clm::seated,
        &blank,
        7,
        2,
        1,
        "700:3",
        "editor",
        "900:-",
    )
    .unwrap();
    // Saved before: nothing is committed again.
    assert_eq!(host.submit(&typed(700, 3)), [] as [u8; 0]);
    let made = Commit::decode(&host.submit(&typed(700, 4))).unwrap();
    assert_eq!((made.seq, matches!(made.body, CommitBody::Ops(_))), (8, true));
    let refused = Commit::decode(&host.submit(&typed(900, 1))).unwrap();
    assert!(matches!(refused.body, CommitBody::Refused { .. }));
    assert_eq!(host.log_since(7)[..4], 1u32.to_le_bytes());
    assert_eq!(host.log_since(3), 0u32.to_le_bytes());
    assert_eq!(host.unsaved()[..8], 8u64.to_le_bytes());
    host.saved(9);
    assert_eq!(host.unsaved(), [] as [u8; 0]);
    assert_eq!((host.acked(), host.term(), host.seq()), ("700:4,900:1".to_owned(), 2, 9));
    // A commit of another term is carried as its writer's own operations, without that term's repairs.
    let carried = Txn::decode(&Sequencing::carried(&made.encode(), 1)).unwrap();
    assert_eq!((carried.actor.get(), carried.id, carried.ops.len()), (700, 4, 1));
}
