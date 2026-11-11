//! Clients and a sequencer under random interleaving, plus the two-order intent cases.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::too_many_lines,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    reason = "test code"
)]

use std::collections::VecDeque;
use std::sync::Arc;

use ed_base::{ActorId, ElemId, IdRange, IdRangeSet};
use ed_engine::{Received, Replica};
use ed_model::{
    AllowAll, Anchor, AttrKey, AttrValue, Body, CommitBody, Document, KindId, Node, NodePos, Op, Policy,
    Shape, Side, Txn,
};
use ed_sync::Sequencer;
use proptest::prelude::*;
use proptest::sample::Index;

type Id = ElemId;

fn id(actor: u64, counter: u64) -> Id {
    ElemId::new(ActorId::new(actor), counter).unwrap()
}

#[derive(Default)]
struct Scan {
    nodes: Vec<Id>,
    merged: Vec<Id>,
    chars: Vec<Id>,
}

fn scan(node: &Node, out: &mut Scan) {
    out.nodes.push(node.id());
    if node.merged().is_some() {
        out.merged.push(node.id());
    }
    match node.body() {
        Body::Leaf => {}
        Body::Blocks(children) => children.iter().for_each(|child| scan(child.node(), out)),
        Body::Inline(runs) => {
            for run in runs {
                out.chars.extend((0..run.len()).map(|k| ElemId::new(run.actor(), run.start() + k).unwrap()));
            }
        }
    }
}

/// Text of every live text container, in document order.
fn visible(node: &Node, out: &mut Vec<String>) {
    if !node.is_live() {
        return;
    }
    match node.body() {
        Body::Leaf => {}
        Body::Blocks(children) => children.iter().for_each(|child| visible(child.node(), out)),
        Body::Inline(runs) => {
            out.push(runs.iter().filter(|run| run.is_live()).map(ed_model::TextRun::text).collect());
        }
    }
}

fn text_of(doc: &Document) -> Vec<String> {
    let mut out = Vec::new();
    visible(doc.root(), &mut out);
    out
}

/// Refuses nodes of kind 2 and attribute 2, which clients do not know about.
struct Strict;

impl Policy for Strict {
    fn allows(&self, _: ActorId, op: &Op, _: &Document) -> bool {
        !matches!(op, Op::InsertNode { kind: KindId(2), .. } | Op::SetAttr { key: AttrKey(2), .. })
    }
}

struct Client {
    replica: Replica,
    received: usize,
    outbox: VecDeque<Txn>,
    counter: u64,
    last_typed: Option<Id>,
    deletes: Vec<(Id, IdRangeSet)>,
}

impl Client {
    fn fresh(&mut self, n: u64) -> Id {
        let first = self.counter;
        self.counter += n;
        ElemId::new(self.replica.actor(), first).unwrap()
    }
}

#[derive(Clone, Debug)]
struct Step {
    client: usize,
    what: u8,
    a: Index,
    b: Index,
    c: Index,
    flag: bool,
    text: String,
}

fn step() -> impl Strategy<Value = Step> {
    (0..3usize, 0..30u8, any::<Index>(), any::<Index>(), any::<Index>(), any::<bool>(), "[ab م😀]{1,4}")
        .prop_map(|(client, what, a, b, c, flag, text)| Step { client, what, a, b, c, flag, text })
}

fn pick(items: &[Id], index: Index) -> Option<Id> {
    (!items.is_empty()).then(|| items[index.index(items.len())])
}

fn edit(client: &mut Client, step: &Step) -> Vec<Op> {
    let mut seen = Scan::default();
    scan(client.replica.view().root(), &mut seen);
    let root = seen.nodes[0];
    let side = if step.flag { Side::After } else { Side::Before };
    let anchor = match (step.c.index(4), client.last_typed, pick(&seen.chars, step.a)) {
        (0 | 1, Some(last), _) => Anchor::Elem(last, Side::After),
        (_, _, Some(c)) => Anchor::Elem(c, side),
        _ => Anchor::Start(pick(&seen.nodes, step.a).unwrap_or(root)),
    };
    let target = pick(&seen.nodes, step.b).unwrap_or(root);
    let pos = if step.flag { NodePos::After(target) } else { NodePos::FirstIn(target) };
    match step.what {
        0..=5 => {
            let n = step.text.chars().count() as u64;
            let id0 = client.fresh(n);
            client.last_typed = Some(id0.offset(n - 1).unwrap());
            vec![Op::InsertText { id0, at: anchor, text: Arc::from(step.text.as_str()) }]
        }
        6 | 7 => {
            let node = client.fresh(1);
            let first = client.fresh(1);
            client.last_typed = Some(first);
            let kind = KindId(step.a.index(3) as u32);
            vec![
                Op::InsertNode { id: node, kind, shape: Shape::Inline, pos },
                Op::InsertText { id0: first, at: Anchor::Start(node), text: Arc::from("n") },
            ]
        }
        8 => vec![Op::InsertNode { id: client.fresh(1), kind: KindId(1), shape: Shape::Blocks, pos }],
        9 | 10 => {
            let mut elems = IdRangeSet::new();
            if step.c.index(5) == 0 {
                elems.insert_id(target);
            } else if let Some(c) = pick(&seen.chars, step.a) {
                elems.insert(IdRange {
                    actor: c.actor(),
                    start: c.counter(),
                    end: c.counter() + 1 + step.c.index(3) as u64,
                });
            }
            let op = client.fresh(1);
            client.deletes.push((op, elems.clone()));
            vec![Op::Delete { op, elems }]
        }
        11 => match client.deletes.get(step.a.index(client.deletes.len().max(1))) {
            Some((op, elems)) => vec![Op::Restore { op: *op, elems: elems.clone() }],
            None => vec![],
        },
        12 | 13 => {
            let new_id = match pick(&seen.merged, step.b) {
                Some(tombstone) if step.flag => tombstone,
                _ => client.fresh(1),
            };
            vec![Op::Split { at: anchor, new_id }]
        }
        14 | 15 => vec![Op::Merge { op: client.fresh(1), right: target }],
        16 => vec![Op::Move { node: pick(&seen.nodes, step.a).unwrap_or(root), pos }],
        _ => vec![Op::SetAttr {
            op: client.fresh(1),
            node: target,
            key: AttrKey(step.a.index(3) as u32),
            value: step.flag.then(|| AttrValue::Int(step.c.index(9) as i64)),
        }],
    }
}

fn seeded() -> Document {
    let root = id(0, 0);
    Document::new(root, KindId(0))
        .apply_all(&[
            Op::InsertNode {
                id: id(0, 1),
                kind: KindId(1),
                shape: Shape::Inline,
                pos: NodePos::FirstIn(root),
            },
            Op::InsertText { id0: id(0, 10), at: Anchor::Start(id(0, 1)), text: Arc::from("abcd") },
            Op::InsertNode {
                id: id(0, 2),
                kind: KindId(1),
                shape: Shape::Inline,
                pos: NodePos::After(id(0, 1)),
            },
            Op::InsertText { id0: id(0, 20), at: Anchor::Start(id(0, 2)), text: Arc::from("efgh") },
        ])
        .unwrap()
}

fn receive(client: &mut Client, server: &Sequencer, upto: usize, lenient: bool) -> Result<(), TestCaseError> {
    let batch = &server.log_since(client.received as u64)[..upto - client.received];
    if batch.is_empty() {
        return Ok(());
    }
    let actor = client.replica.actor();
    let only_own_accepted = batch.iter().all(|c| c.actor == actor && matches!(c.body, CommitBody::Ops(_)));
    let before = client.replica.view().clone();
    let got = client.replica.receive(batch).map_err(|e| TestCaseError::fail(e.to_string()))?;
    client.received = upto;
    if only_own_accepted && !lenient {
        prop_assert_eq!(got, Received::Unchanged);
        prop_assert!(Arc::ptr_eq(before.root(), client.replica.view().root()), "echo rebuilt the view");
    }
    if got == Received::Unchanged {
        prop_assert!(Arc::ptr_eq(before.root(), client.replica.view().root()));
    }
    client.replica.view().check().map_err(TestCaseError::fail)?;
    prop_assert_eq!(
        client.replica.view().dump(),
        client.replica.replayed_view().dump(),
        "view is not replay(confirmed, pending)"
    );
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(300))]

    #[test]
    fn replicas_converge(steps in prop::collection::vec(step(), 1..150), strict in any::<bool>()) {
        let base = seeded();
        let policy: Arc<dyn Policy> = if strict { Arc::new(Strict) } else { Arc::new(AllowAll) };
        let mut server = Sequencer::new(base.clone(), policy);
        let mut clients: Vec<Client> = (1..=3u64)
            .map(|actor| Client {
                replica: Replica::new(ActorId::new(actor), base.clone(), 0, Arc::new(AllowAll)),
                received: 0,
                outbox: VecDeque::new(),
                counter: 1,
                last_typed: None,
                deletes: vec![],
            })
            .collect();
        let mut refused = 0u32;
        for step in &steps {
            let client = &mut clients[step.client];
            match step.what {
                0..=17 => {
                    let ops = edit(client, step);
                    let before = client.replica.view().clone();
                    match client.replica.local(ops) {
                        Ok(txn) => client.outbox.push_back(txn),
                        Err(_) => prop_assert!(Arc::ptr_eq(before.root(), client.replica.view().root())),
                    }
                }
                18..=23 => {
                    if let Some(txn) = client.outbox.pop_front() {
                        let state = server.state().clone();
                        let commit = server.submit(&txn);
                        if matches!(commit.body, CommitBody::Refused { .. }) {
                            refused += 1;
                            prop_assert!(Arc::ptr_eq(state.root(), server.state().root()), "a refusal changed the state");
                        }
                        let seq = server.seq();
                        prop_assert_eq!(server.submit(&txn), commit, "resubmission is not idempotent");
                        prop_assert_eq!(server.seq(), seq);
                        server.state().check().map_err(TestCaseError::fail)?;
                    }
                }
                _ => {
                    let available = server.seq() as usize - client.received;
                    let upto = client.received + step.a.index(available + 1);
                    receive(client, &server, upto, strict)?;
                }
            }
        }
        for client in &mut clients {
            while let Some(txn) = client.outbox.pop_front() {
                server.submit(&txn);
            }
        }
        let expected = server.state().dump();
        for client in &mut clients {
            receive(client, &server, server.seq() as usize, strict)?;
            prop_assert_eq!(client.replica.pending_len(), 0);
            prop_assert_eq!(client.replica.seq(), server.seq());
            prop_assert_eq!(&client.replica.view().dump(), &expected);
            prop_assert_eq!(&client.replica.confirmed().dump(), &expected);
        }
        prop_assert!(strict || refused == 0, "an honest client was refused");
    }
}

fn after(base: &Document, order: &[&[Op]]) -> Document {
    let mut server = Sequencer::new(base.clone(), Arc::new(AllowAll));
    for (index, ops) in order.iter().enumerate() {
        let txn = Txn { actor: ActorId::new(7), id: index as u64, base_seq: 0, ops: Arc::from(*ops) };
        assert!(matches!(server.submit(&txn).body, CommitBody::Ops(_)), "refused: {ops:?}");
    }
    server.state().clone()
}

/// The visible text after `a` then `b`, having checked that `b` then `a` shows the same.
fn commute(base: &Document, a: &[Op], b: &[Op]) -> Vec<String> {
    let first = after(base, &[a, b]);
    let second = after(base, &[b, a]);
    assert_eq!(text_of(&first), text_of(&second));
    text_of(&first)
}

fn typed(counter: u64, at: Anchor, text: &str) -> Op {
    Op::InsertText { id0: id(2, counter), at, text: Arc::from(text) }
}

const P1: (u64, u64) = (0, 1);
const P2: (u64, u64) = (0, 2);

fn ch(counter: u64) -> Id {
    id(0, counter)
}

#[test]
fn insert_at_a_split_point_lands_on_the_anchored_side() {
    let base = seeded();
    let split = [Op::Split { at: Anchor::Elem(ch(12), Side::Before), new_id: id(1, 1) }];
    let at_the_point = commute(&base, &split, &[typed(1, Anchor::Elem(ch(11), Side::After), "X")]);
    assert_eq!(at_the_point, ["abX", "cd", "efgh"]);
    let past_it = commute(&base, &split, &[typed(1, Anchor::Elem(ch(12), Side::After), "X")]);
    assert_eq!(past_it, ["ab", "cXd", "efgh"]);
}

#[test]
fn text_typed_into_a_deleted_block_returns_with_it() {
    let base = seeded();
    let mut elems = IdRangeSet::new();
    elems.insert_id(id(P1.0, P1.1));
    let delete = [Op::Delete { op: id(1, 1), elems: elems.clone() }];
    let typing = [typed(1, Anchor::Elem(ch(13), Side::After), "Z")];
    assert_eq!(commute(&base, &delete, &typing), ["efgh"]);
    let restored = after(&base, &[&delete, &typing, &[Op::Restore { op: id(1, 1), elems }]]);
    assert_eq!(text_of(&restored), ["abcdZ", "efgh"]);
}

#[test]
fn an_insert_at_the_start_of_a_merged_block_lands_at_the_join() {
    let base = seeded();
    let merge = [Op::Merge { op: id(1, 1), right: id(P2.0, P2.1) }];
    let typing = [typed(1, Anchor::Start(id(P2.0, P2.1)), "X")];
    assert_eq!(commute(&base, &merge, &typing), ["abcdXefgh"]);
}

#[test]
fn an_edit_inside_a_moved_block_moves_with_it() {
    let base = seeded()
        .apply_all(&[Op::InsertNode {
            id: id(0, 3),
            kind: KindId(1),
            shape: Shape::Blocks,
            pos: NodePos::After(id(0, 2)),
        }])
        .unwrap();
    let moving = [Op::Move { node: id(P1.0, P1.1), pos: NodePos::FirstIn(id(0, 3)) }];
    let typing = [typed(1, Anchor::Elem(ch(11), Side::After), "X")];
    assert_eq!(commute(&base, &moving, &typing), ["efgh", "abXcd"]);
    let moved = after(&base, &[&moving, &typing]);
    assert_eq!(moved.parent_of(id(P1.0, P1.1)), Some(id(0, 3)));
}

#[test]
fn runs_typed_at_one_gap_never_interleave() {
    let base = seeded();
    let run = |actor: u64, letter: &str| -> Vec<Op> {
        (0..3u64)
            .map(|k| Op::InsertText {
                id0: id(actor, 1 + k),
                at: if k == 0 {
                    Anchor::Elem(ch(11), Side::After)
                } else {
                    Anchor::Elem(id(actor, k), Side::After)
                },
                text: Arc::from(letter),
            })
            .collect()
    };
    let (a, b) = (run(1, "x"), run(2, "y"));
    for mask in 0u32..64 {
        if mask.count_ones() != 3 {
            continue;
        }
        let (mut ia, mut ib) = (0, 0);
        let mut doc = base.clone();
        for bit in 0..6 {
            let op = if mask >> bit & 1 == 1 {
                ia += 1;
                &a[ia - 1]
            } else {
                ib += 1;
                &b[ib - 1]
            };
            doc = doc.apply(op).unwrap().0;
        }
        let first = &text_of(&doc)[0];
        assert!(first == "abxxxyyycd" || first == "abyyyxxxcd", "{first} for order {mask:06b}");
    }
}

#[test]
fn undoing_a_merge_restores_the_same_block_in_its_slot() {
    let base = seeded();
    let split = Op::Split { at: Anchor::Elem(ch(11), Side::After), new_id: id(1, 1) };
    let merge = Op::Merge { op: id(1, 2), right: id(1, 1) };
    let merged = after(&base, &[&[split.clone(), merge.clone()]]);
    assert_eq!(text_of(&merged), ["abcd", "efgh"]);
    let boundary = merged.node(id(1, 1)).unwrap().merged().unwrap().boundary;
    assert_eq!(boundary, Anchor::Elem(ch(12), Side::Before));
    let resplit = Op::Split { at: boundary, new_id: id(1, 1) };
    let restored = after(&base, &[&[split.clone(), merge.clone(), resplit.clone()]]);
    assert_eq!(restored.dump(), after(&base, &[std::slice::from_ref(&split)]).dump());

    let dead = Op::InsertNode {
        id: id(1, 5),
        kind: KindId(1),
        shape: Shape::Inline,
        pos: NodePos::After(id(P1.0, P1.1)),
    };
    let mut elems = IdRangeSet::new();
    elems.insert_id(id(1, 5));
    let kill = Op::Delete { op: id(1, 6), elems };
    let in_slot = after(&base, &[&[split.clone(), merge.clone(), dead.clone(), kill, resplit.clone()]]);
    let order = |doc: &Document| -> Vec<Id> {
        let Body::Blocks(children) = doc.root().body() else { panic!("root holds blocks") };
        children.iter().map(|c| c.node().id()).collect()
    };
    assert_eq!(order(&in_slot), [id(0, 1), id(1, 5), id(1, 1), id(0, 2)]);

    let reattached = after(&base, &[&[split, merge, dead, resplit]]);
    assert_eq!(order(&reattached), [id(0, 1), id(1, 1), id(1, 5), id(0, 2)]);
    assert_eq!(text_of(&reattached), ["ab", "cd", "", "efgh"]);
}
