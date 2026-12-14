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
use ed_engine::{Received, Replica, Session};
use ed_model::{
    AllowAll, Anchor, AttrKey, AttrValue, Axis, Body, Commit, CommitBody, Document, Fail, KindId, Node,
    NodePos, Op, Policy, PropKey, Proposed, RangeKind, Role, Rules, Shape, Side, Status, TextProps, Txn,
};
use ed_sync::Sequencer;
use proptest::prelude::*;
use proptest::sample::Index;

type Id = ElemId;

/// Number of random cases: `ED_CASES` if set, for long soak runs.
fn cases(default: u32) -> u32 {
    std::env::var("ED_CASES").ok().and_then(|value| value.parse().ok()).unwrap_or(default)
}

fn id(actor: u64, counter: u64) -> Id {
    ElemId::new(ActorId::new(actor), counter).unwrap()
}

#[derive(Default)]
struct Scan {
    nodes: Vec<Id>,
    chars: Vec<Id>,
    /// Characters a reader can see.
    shown: Vec<Id>,
    /// Every grid with its rows and columns.
    grids: Vec<(Id, Vec<Id>, Vec<Id>)>,
}

/// The cells of a grid that exist, row by row, each with whether its row and column are both live.
fn cells(grid: &ed_model::GridBody) -> Vec<(&Node, bool)> {
    let mut found = Vec::new();
    for row in grid.rows() {
        for col in grid.cols() {
            if let Some(cell) = grid.cell(row.id(), col.id()) {
                found.push((&**cell, row.is_live() && col.is_live()));
            }
        }
    }
    found
}

fn scan(node: &Node, live: bool, out: &mut Scan) {
    let live = live && node.is_live();
    out.nodes.push(node.id());
    match node.body() {
        Body::Leaf => {}
        Body::Blocks(children) => children.iter().for_each(|child| scan(child.node(), live, out)),
        Body::Grid(grid) => {
            let rows: Vec<Id> = grid.rows().map(ed_model::Line::id).collect();
            let cols: Vec<Id> = grid.cols().map(ed_model::Line::id).collect();
            for (cell, shown) in cells(grid) {
                scan(cell, live && shown, out);
            }
            out.grids.push((node.id(), rows, cols));
        }
        Body::Inline(runs) => {
            for run in runs {
                let ids = (0..run.len()).map(|k| ElemId::new(run.actor(), run.start() + k).unwrap());
                out.chars.extend(ids.clone());
                if live && run.is_live() {
                    out.shown.extend(ids);
                }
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
        Body::Grid(grid) => {
            cells(grid).into_iter().filter(|(_, shown)| *shown).for_each(|(cell, _)| visible(cell, out));
        }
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
    session: Session,
    received: usize,
    outbox: VecDeque<Txn>,
    last_typed: Option<Id>,
    /// The suggestion this client's edits go under, while it is in suggestion mode.
    suggesting: Option<Id>,
    log: Vec<String>,
}

impl Client {
    fn new(actor: u64, base: &Document) -> Self {
        Self::with_policy(actor, base, Arc::new(AllowAll))
    }

    fn with_policy(actor: u64, base: &Document, policy: Arc<dyn Policy>) -> Self {
        let replica = Replica::new(ActorId::new(actor), base.clone(), 0, policy);
        Self {
            session: Session::new(replica, 1),
            received: 0,
            outbox: VecDeque::new(),
            last_typed: None,
            suggesting: None,
            log: vec![],
        }
    }

    /// The suggestion to edit under: the current one while it is still open.
    fn open_suggestion(&mut self) -> Option<Id> {
        let open = |id: &Id| self.view().suggestion(*id).is_some_and(|found| found.status == Status::Open);
        self.suggesting = self.suggesting.filter(open);
        self.suggesting
    }

    /// Enter or leave suggestion mode, or accept or reject some suggestion.
    fn suggestion_step(&mut self, step: &Step) -> Option<Txn> {
        match (step.c.index(4), self.open_suggestion()) {
            (0 | 1, None) => {
                let (id, txn) = self.session.open_suggestion(None)?;
                self.suggesting = Some(id);
                Some(txn)
            }
            (0 | 1, Some(_)) => {
                self.suggesting = None;
                None
            }
            (2, Some(own)) => self.session.resolve(own, step.flag),
            _ => {
                let all: Vec<Id> = self.view().suggestions().map(|(id, _)| id).collect();
                self.session.resolve(pick(&all, step.a)?, step.flag)
            }
        }
    }

    fn fresh(&mut self, n: u64) -> Id {
        self.session.fresh(n).unwrap()
    }

    fn view(&self) -> &Document {
        self.session.replica().view()
    }

    /// Run one user action; anything produced goes to the outbox.
    fn act(&mut self, step: &Step) -> Result<(), TestCaseError> {
        let before = self.view().clone();
        let sent = match step.what {
            17 => self.session.undo(),
            18 => self.session.redo(),
            32..=34 => self.suggestion_step(step),
            _ => {
                let ops = edit(self, step);
                let result = match self.open_suggestion() {
                    Some(id) => self.session.suggest(id, ops),
                    None => self.session.edit(ops),
                };
                if result.is_err() {
                    prop_assert!(
                        Arc::ptr_eq(before.root(), self.view().root()),
                        "a failed edit changed the view"
                    );
                }
                result.ok()
            }
        };
        let line =
            sent.as_ref().map(|txn| format!("{} {:?}\n{}", step.what, txn.ops, shown_doc(self.view())));
        self.log.extend(line);
        self.outbox.extend(sent);
        self.view().check().map_err(TestCaseError::fail)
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
    (0..3usize, 0..35u8, any::<Index>(), any::<Index>(), any::<Index>(), any::<bool>(), "[ab م😀]{1,4}")
        .prop_map(|(client, what, a, b, c, flag, text)| Step { client, what, a, b, c, flag, text })
}

fn pick(items: &[Id], index: Index) -> Option<Id> {
    (!items.is_empty()).then(|| items[index.index(items.len())])
}

fn edit(client: &mut Client, step: &Step) -> Vec<Op> {
    let mut seen = Scan::default();
    scan(client.view().root(), true, &mut seen);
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
        0..=5 | 11 => {
            let n = step.text.chars().count() as u64;
            let id0 = client.fresh(n);
            client.last_typed = Some(id0.offset(n - 1).unwrap());
            vec![Op::InsertText {
                id0,
                at: anchor,
                text: Arc::from(step.text.as_str()),
                props: TextProps::Inherit,
            }]
        }
        6 | 7 => {
            let node = client.fresh(1);
            let first = client.fresh(1);
            client.last_typed = Some(first);
            let kind = KindId(step.a.index(3) as u32);
            vec![
                Op::InsertNode { id: node, kind, shape: Shape::Inline, pos },
                Op::InsertText {
                    id0: first,
                    at: Anchor::Start(node),
                    text: Arc::from("n"),
                    props: TextProps::Inherit,
                },
            ]
        }
        8 => {
            let grid_shape = Shape::Grid { cell: KindId(5), child: KindId(1) };
            // A purge can leave a grid with no lines at all; only grids with both kinds are edited.
            let usable: Vec<&(Id, Vec<Id>, Vec<Id>)> =
                seen.grids.iter().filter(|(_, rows, cols)| !rows.is_empty() && !cols.is_empty()).collect();
            let existing = (!usable.is_empty()).then(|| usable[step.a.index(usable.len())]);
            match existing {
                Some((grid, rows, cols)) if !step.flag => {
                    let (axis, lines) =
                        if step.c.index(2) == 0 { (Axis::Row, rows) } else { (Axis::Col, cols) };
                    let line = client.fresh(1);
                    let (row, col) = match axis {
                        Axis::Row => (line, pick(cols, step.b).unwrap()),
                        Axis::Col => (pick(rows, step.b).unwrap(), line),
                    };
                    let typed = client.fresh(1);
                    vec![
                        Op::InsertLine { axis, id: line, grid: *grid, after: pick(lines, step.c) },
                        Op::Materialise { grid: *grid, row, col },
                        Op::InsertText {
                            id0: typed,
                            at: Anchor::Start(ed_model::cell_child_id(*grid, row, col)),
                            text: Arc::from("t"),
                            props: TextProps::Inherit,
                        },
                    ]
                }
                Some((grid, rows, cols)) if step.c.index(2) == 0 => vec![Op::SetRegion {
                    id: client.fresh(1),
                    grid: *grid,
                    r1: pick(rows, step.a).unwrap(),
                    c1: pick(cols, step.b).unwrap(),
                    r2: pick(rows, step.c).unwrap(),
                    c2: pick(cols, step.a).unwrap(),
                }],
                _ => {
                    let (grid, row, col) = (client.fresh(1), client.fresh(1), client.fresh(1));
                    vec![
                        Op::InsertNode { id: grid, kind: KindId(4), shape: grid_shape, pos },
                        Op::InsertLine { axis: Axis::Row, id: row, grid, after: None },
                        Op::InsertLine { axis: Axis::Col, id: col, grid, after: None },
                        Op::Materialise { grid, row, col },
                    ]
                }
            }
        }
        9 | 10 => {
            let mut elems = IdRangeSet::new();
            let lines: Vec<Id> =
                seen.grids.iter().flat_map(|(_, rows, cols)| rows.iter().chain(cols).copied()).collect();
            if step.c.index(5) == 4 && !lines.is_empty() {
                elems.insert_id(pick(&lines, step.b).unwrap());
            } else if step.c.index(5) == 0 {
                elems.insert_id(target);
            } else if let Some(c) = pick(&seen.chars, step.a) {
                elems.insert(IdRange {
                    actor: c.actor(),
                    start: c.counter(),
                    end: c.counter() + 1 + step.c.index(3) as u64,
                });
            }
            vec![Op::Delete { op: client.fresh(1), elems }]
        }
        13 => {
            let (Some(from), Some(to)) = (pick(&seen.shown, step.a), pick(&seen.shown, step.b)) else {
                return vec![];
            };
            let ranges: Vec<Id> = client.view().ranges().map(|(id, _)| id).collect();
            match pick(&ranges, step.c) {
                Some(range) if step.flag => vec![Op::SetRangeData {
                    op: client.fresh(1),
                    id: range,
                    data: Some(AttrValue::Int(step.c.index(5) as i64)),
                }],
                _ => vec![Op::PutRange {
                    id: client.fresh(1),
                    kind: RangeKind(0),
                    start: Anchor::Elem(from, Side::Before),
                    end: Anchor::Elem(to, Side::After),
                    data: None,
                }],
            }
        }
        12 => {
            let Some(shown) = pick(&seen.shown, step.a) else {
                return vec![];
            };
            let anchor = Anchor::Elem(shown, side);
            let new_id = client.fresh(1);
            vec![Op::Split { at: anchor, new_id }]
        }
        14 => vec![Op::Merge { op: client.fresh(1), right: target }],
        15 => {
            let key = PropKey::new(step.b.index(2) as u32, step.flag);
            let value = (step.c.index(3) > 0).then(|| AttrValue::Int(step.c.index(3) as i64));
            let end = pick(&seen.chars, step.b).map_or(anchor, |c| Anchor::Elem(c, Side::After));
            vec![Op::SetProps { spans: vec![(anchor, end)], changes: vec![(key, value)] }]
        }
        16 => vec![Op::Move { node: pick(&seen.nodes, step.a).unwrap_or(root), pos }],
        19 if step.b.index(3) == 0 => {
            vec![Op::SetKind { op: client.fresh(1), node: target, kind: KindId(step.a.index(3) as u32) }]
        }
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
            Op::InsertText {
                id0: id(0, 10),
                at: Anchor::Start(id(0, 1)),
                text: Arc::from("abcd"),
                props: TextProps::Inherit,
            },
            Op::InsertNode {
                id: id(0, 2),
                kind: KindId(1),
                shape: Shape::Inline,
                pos: NodePos::After(id(0, 1)),
            },
            Op::InsertText {
                id0: id(0, 20),
                at: Anchor::Start(id(0, 2)),
                text: Arc::from("efgh"),
                props: TextProps::Inherit,
            },
        ])
        .unwrap()
}

fn receive(client: &mut Client, server: &Sequencer, upto: usize, lenient: bool) -> Result<(), TestCaseError> {
    let batch = &server.log_since(client.received as u64).unwrap()[..upto - client.received];
    if batch.is_empty() {
        return Ok(());
    }
    let actor = client.session.replica().actor();
    let only_own_accepted = batch.iter().all(|c| c.actor == actor && matches!(c.body, CommitBody::Ops(_)));
    let before = client.view().clone();
    // Commits reach a client as bytes.
    let wire: Vec<Commit> = batch.iter().map(|commit| Commit::decode(&commit.encode()).unwrap()).collect();
    prop_assert_eq!(&wire[..], batch, "a commit changed on the wire");
    let got = client.session.replica_mut().receive(&wire).map_err(|e| TestCaseError::fail(e.to_string()))?;
    client.received = upto;
    if only_own_accepted && !lenient {
        prop_assert_eq!(got, Received::Unchanged);
        prop_assert!(Arc::ptr_eq(before.root(), client.view().root()), "echo rebuilt the view");
    }
    if got == Received::Unchanged {
        prop_assert!(Arc::ptr_eq(before.root(), client.view().root()));
    }
    client.view().check().map_err(TestCaseError::fail)?;
    prop_assert_eq!(
        client.view().dump(),
        client.session.replica().replayed_view().dump(),
        "view is not replay(confirmed, pending)"
    );
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(cases(300)))]

    #[test]
    fn replicas_converge(steps in prop::collection::vec(step(), 1..150), strict in any::<bool>()) {
        let base = seeded();
        let policy: Arc<dyn Policy> = if strict { Arc::new(Strict) } else { Arc::new(AllowAll) };
        let mut server = Sequencer::new(base.clone(), policy).with_hash_every(3);
        let mut clients: Vec<Client> = (1..=3u64).map(|actor| Client::new(actor, &base)).collect();
        let mut refused = 0u32;
        let mut first_refusal: Option<String> = None;
        let mut had_refusal = [false; 3];
        let mut purges = 0u32;
        let mut saved: Option<(u64, Vec<u8>)> = None;
        for step in &steps {
            if step.what == 26 && step.flag && saved.is_none() {
                saved = Some((server.seq(), server.state().snapshot()));
            }
            let client = &mut clients[step.client];
            match step.what {
                0..=19 | 32..=34 => client.act(step)?,
                26 if !step.flag && step.c.index(3) == 0 => {
                    // The client lost its connection and starts again from a snapshot.
                    let snapshot = Document::from_snapshot(&server.state().snapshot()).unwrap();
                    let actor = client.session.replica().actor();
                    client.session.replica_mut().reset(snapshot, server.seq(), server.acked(actor));
                    client.received = server.seq() as usize;
                    client.view().check().map_err(TestCaseError::fail)?;
                    let unsent: Vec<u64> = client.outbox.iter().map(|txn| txn.id).collect();
                    let queued: Vec<u64> = client.session.replica().unconfirmed().map(|txn| txn.id).collect();
                    prop_assert_eq!(queued, unsent, "a reset lost or kept the wrong work");
                }
                25 if step.flag && step.c.index(3) == 0 => {
                    // Purge as far as every client has already received, as the horizon rule requires.
                    let horizon = clients.iter().map(|client| client.received as u64).min().unwrap_or(0);
                    let before = server.state().clone();
                    if server.purge(horizon).is_some() {
                        purges += 1;
                        // Ranges on purged text are re-anchored, so compare everything but the range lines.
                        let content = |doc: &Document| -> String {
                            shown_doc(doc).lines().filter(|line| !line.starts_with("range ")).collect()
                        };
                        prop_assert_eq!(content(server.state()), content(&before), "a purge changed what is shown");
                        server.state().check().map_err(TestCaseError::fail)?;
                    }
                }
                20..=25 => {
                    if let Some(txn) = client.outbox.pop_front() {
                        let state = server.state().clone();
                        let txn = Txn::decode(&txn.encode()).map_err(|e| TestCaseError::fail(e.to_string()))?;
                        let commit = server.submit(&txn).unwrap();
                        if let CommitBody::Refused { reason, .. } = &commit.body {
                            // Two people merging overlapping cells at once is the one honest edit the
                            // server refuses; what was built on the refused edit then fails with it.
                            let inner = |op: &Op| matches!(op, Op::SetRegion { .. } | Op::Restore { .. });
                            let regions = txn.ops.iter().any(|op| match op {
                                Op::Suggest { op, .. } => inner(op),
                                plain => inner(plain),
                            });
                            // After a purge, an edit made before it may name content that is gone.
                            let follows = *reason == Fail::Dependency && (had_refusal[step.client] || purges > 0);
                            if !regions && !follows {
                                refused += 1;
                                first_refusal.get_or_insert_with(|| format!("{:?} for {:?}\n{}", commit.body, txn.ops, state.dump()));
                            }
                            had_refusal[step.client] = true;
                            prop_assert!(Arc::ptr_eq(state.root(), server.state().root()), "a refusal changed the state");
                        }
                        let seq = server.seq();
                        prop_assert_eq!(server.submit(&txn).unwrap(), commit, "resubmission is not idempotent");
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
                server.submit(&txn).unwrap();
            }
        }
        let expected = server.state().dump();
        for client in &mut clients {
            receive(client, &server, server.seq() as usize, strict)?;
            prop_assert_eq!(client.session.replica().pending_len(), 0);
            prop_assert_eq!(client.session.replica().seq(), server.seq());
            prop_assert_eq!(&client.view().dump(), &expected);
            prop_assert_eq!(&client.session.replica().confirmed().dump(), &expected);
            prop_assert_eq!(client.session.replica().confirmed().state_hash(), server.state().state_hash());
        }
        prop_assert!(strict || refused == 0, "an honest client was refused: {}", first_refusal.unwrap_or_default());
        // A snapshot taken on the way plus the commits after it is the same document.
        if let Some((seq, bytes)) = saved {
            let mut loaded = Document::from_snapshot(&bytes).map_err(|e| TestCaseError::fail(e.to_string()))?;
            for commit in server.log_since(seq).unwrap() {
                loaded = match &commit.body {
                    CommitBody::Ops(ops) => loaded.apply_all_at(ops, commit.seq).unwrap(),
                    CommitBody::Purge { horizon } => loaded.purge_before(*horizon).unwrap(),
                    CommitBody::Refused { .. } => loaded,
                };
            }
            loaded.check().map_err(TestCaseError::fail)?;
            prop_assert_eq!(loaded.state_hash(), server.state().state_hash(), "snapshot plus tail differs");
        }
    }
}

fn after(base: &Document, order: &[&[Op]]) -> Document {
    let mut server = Sequencer::new(base.clone(), Arc::new(AllowAll));
    for (index, ops) in order.iter().enumerate() {
        let txn = Txn { actor: ActorId::new(7), id: index as u64, base_seq: 0, ops: Arc::from(*ops) };
        assert!(matches!(server.submit(&txn).unwrap().body, CommitBody::Ops(_)), "refused: {ops:?}");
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
    Op::InsertText { id0: id(2, counter), at, text: Arc::from(text), props: TextProps::Inherit }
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
                props: TextProps::Inherit,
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

/// What a reader sees: live nodes with their ids, kinds, set attributes and live characters with ids.
fn shown_node(node: &Node, depth: usize, out: &mut String) {
    shown(node, depth, out);
}

fn shown(node: &Node, depth: usize, out: &mut String) {
    use std::fmt::Write as _;
    if !node.is_live() {
        return;
    }
    let _ = write!(out, "{:depth$}{} kind={}", "", node.id(), node.kind().0);
    for (key, value, _) in node.attrs() {
        if let Some(value) = value {
            let _ = write!(out, " {}={value:?}", key.0);
        }
    }
    out.push('\n');
    match node.body() {
        Body::Leaf => {}
        Body::Blocks(children) => children.iter().for_each(|child| shown(child.node(), depth + 1, out)),
        Body::Grid(grid) => {
            let live = |lines: Vec<&ed_model::Line>| -> Vec<String> {
                lines.into_iter().filter(|line| line.is_live()).map(|line| line.id().to_string()).collect()
            };
            let _ = writeln!(
                out,
                "{:depth$} rows {:?} cols {:?}",
                "",
                live(grid.rows().collect()),
                live(grid.cols().collect())
            );
            for (id, region) in grid.regions().filter(|(_, region)| region.is_live()) {
                let _ = writeln!(
                    out,
                    "{:depth$} region {id} {} {} {} {}",
                    "", region.r1, region.c1, region.r2, region.c2
                );
            }
            cells(grid)
                .into_iter()
                .filter(|(_, shown)| *shown)
                .for_each(|(cell, _)| shown_node(cell, depth + 1, out));
        }
        Body::Inline(runs) => {
            for run in runs.iter().filter(|run| run.is_live()) {
                let props: Vec<String> =
                    run.props().iter().map(|(k, v)| format!(" p{}={v:?}", k.raw())).collect();
                for (k, c) in run.text().chars().enumerate() {
                    let at = run.start() + k as u64;
                    let _ = writeln!(out, "{:depth$} {}:{at} {c:?}{}", "", run.actor().get(), props.concat());
                }
            }
        }
    }
}

fn shown_doc(doc: &Document) -> String {
    use std::fmt::Write as _;
    let mut out = String::new();
    shown(doc.root(), 0, &mut out);
    for (id, range) in doc.ranges().filter(|(_, range)| range.is_live()) {
        let _ = writeln!(out, "range {id} {:?}..{:?} data={:?}", range.start, range.end, range.data);
    }
    out
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(cases(400)))]

    #[test]
    fn undo_everything_then_redo_everything(
        steps in prop::collection::vec(step(), 1..60),
        suggesting in any::<bool>(),
    ) {
        let base = seeded();
        let mut client = Client::new(1, &base);
        let start = shown_doc(client.view());
        if suggesting {
            // Undo and redo must work the same when every edit is made under a suggestion.
            client.suggesting = client.session.open_suggestion(None).map(|(id, _)| id);
        }
        for step in steps.iter().filter(|step| step.what < 17 || step.what == 19) {
            client.act(step)?;
        }
        let end = shown_doc(client.view());
        let mut undone = 0;
        while client.session.can_undo() {
            let txn = client.session.undo();
            let line = txn.map(|txn| format!("undo {:?}\n{}", txn.ops, shown_doc(client.view())));
            client.log.extend(line);
            undone += 1;
            client.view().check().map_err(TestCaseError::fail)?;
        }
        prop_assert_eq!(&shown_doc(client.view()), &start, "after {} undos\n{}", undone, client.log.join("\n"));
        while client.session.can_redo() {
            let txn = client.session.redo();
            let line = txn.map(|txn| format!("redo {:?}\n{}", txn.ops, shown_doc(client.view())));
            client.log.extend(line);
        }
        prop_assert_eq!(shown_doc(client.view()), end, "after redo\n{}", client.log.join("\n"));
        while client.session.can_undo() {
            client.session.undo();
        }
        prop_assert_eq!(&shown_doc(client.view()), &start, "second undo pass");
    }
}

#[test]
fn undo_removes_only_the_undoers_own_deletion() {
    let base = seeded();
    let mut server = Sequencer::new(base.clone(), Arc::new(AllowAll));
    let mut a = Client::new(1, &base);
    let mut b = Client::new(2, &base);
    let mut elems = IdRangeSet::new();
    elems.insert(IdRange { actor: ActorId::new(0), start: 11, end: 13 });
    for client in [&mut a, &mut b] {
        let op = client.fresh(1);
        let txn = client.session.edit(vec![Op::Delete { op, elems: elems.clone() }]).unwrap();
        server.submit(&txn).unwrap();
    }
    server.submit(&a.session.undo().unwrap()).unwrap();
    assert_eq!(text_of(server.state()), ["ad", "efgh"]);
    b.session.replica_mut().receive(server.log_since(0).unwrap()).unwrap();
    server.submit(&b.session.undo().unwrap()).unwrap();
    assert_eq!(text_of(server.state()), ["abcd", "efgh"]);
}

fn node_set(node: Id) -> IdRangeSet {
    let mut elems = IdRangeSet::new();
    elems.insert_id(node);
    elems
}

#[test]
fn undo_of_a_split_is_skipped_when_the_left_block_is_gone() {
    let base = seeded();
    let mut server = Sequencer::new(base.clone(), Arc::new(AllowAll));
    let mut a = Client::new(1, &base);
    let mut b = Client::new(2, &base);
    let new_id = a.fresh(1);
    server
        .submit(&a.session.edit(vec![Op::Split { at: Anchor::Elem(ch(22), Side::Before), new_id }]).unwrap())
        .unwrap();
    let op = b.fresh(1);
    server
        .submit(&b.session.edit(vec![Op::Delete { op, elems: node_set(id(P2.0, P2.1)) }]).unwrap())
        .unwrap();
    a.session.replica_mut().receive(server.log_since(0).unwrap()).unwrap();
    assert_eq!(text_of(a.view()), ["abcd", "gh"]);
    assert!(a.session.undo().is_none(), "the split no longer has its left block to merge into");
    assert_eq!(text_of(a.view()), ["abcd", "gh"]);
}

#[test]
fn undo_of_a_move_is_skipped_when_someone_moved_the_block_again() {
    let base = seeded()
        .apply_all(&[Op::InsertNode {
            id: id(0, 3),
            kind: KindId(1),
            shape: Shape::Blocks,
            pos: NodePos::After(id(0, 2)),
        }])
        .unwrap();
    let mut server = Sequencer::new(base.clone(), Arc::new(AllowAll));
    let mut a = Client::new(1, &base);
    let mut b = Client::new(2, &base);
    let p2 = id(P2.0, P2.1);
    server
        .submit(&a.session.edit(vec![Op::Move { node: p2, pos: NodePos::FirstIn(id(0, 0)) }]).unwrap())
        .unwrap();
    b.session.replica_mut().receive(server.log_since(0).unwrap()).unwrap();
    server
        .submit(&b.session.edit(vec![Op::Move { node: p2, pos: NodePos::FirstIn(id(0, 3)) }]).unwrap())
        .unwrap();
    a.session.replica_mut().receive(server.log_since(0).unwrap()).unwrap();
    assert!(a.session.undo().is_none());
    assert_eq!(a.view().parent_of(p2), Some(id(0, 3)));
}

#[test]
fn undo_takes_back_one_step_in_reverse_order() {
    let base = seeded();
    let mut a = Client::new(1, &base);
    let p1 = id(P1.0, P1.1);
    let (first, second) = (a.fresh(1), a.fresh(1));
    let set = |op, value| Op::SetAttr { op, node: p1, key: AttrKey(0), value: Some(AttrValue::Int(value)) };
    a.session.edit(vec![set(first, 1), set(second, 2)]).unwrap();
    assert_eq!(a.view().node(p1).unwrap().attr(AttrKey(0)), Some(&AttrValue::Int(2)));
    a.session.undo().unwrap();
    assert_eq!(a.view().node(p1).unwrap().attr(AttrKey(0)), None);
    a.session.redo().unwrap();
    assert_eq!(a.view().node(p1).unwrap().attr(AttrKey(0)), Some(&AttrValue::Int(2)));
}

#[test]
fn a_new_edit_clears_redo() {
    let base = seeded();
    let mut a = Client::new(1, &base);
    let typed_id = a.fresh(1);
    a.session
        .edit(vec![Op::InsertText {
            id0: typed_id,
            at: Anchor::Elem(ch(13), Side::After),
            text: Arc::from("X"),
            props: TextProps::Inherit,
        }])
        .unwrap();
    a.session.undo().unwrap();
    assert!(a.session.can_redo());
    let other = a.fresh(1);
    a.session
        .edit(vec![Op::InsertText {
            id0: other,
            at: Anchor::Elem(ch(13), Side::After),
            text: Arc::from("Y"),
            props: TextProps::Inherit,
        }])
        .unwrap();
    assert!(!a.session.can_redo());
    assert!(a.session.redo().is_none());
    assert_eq!(text_of(a.view()), ["abcdY", "efgh"]);
}

/// The live characters that carry property 0, per live text container.
fn marked(node: &Node, out: &mut Vec<String>) {
    if !node.is_live() {
        return;
    }
    match node.body() {
        Body::Leaf => {}
        Body::Blocks(children) => children.iter().for_each(|child| marked(child.node(), out)),
        Body::Grid(grid) => {
            cells(grid).into_iter().filter(|(_, shown)| *shown).for_each(|(cell, _)| marked(cell, out));
        }
        Body::Inline(runs) => {
            let has =
                |run: &&ed_model::TextRun| run.is_live() && run.props().get(PropKey::new(0, true)).is_some();
            out.push(runs.iter().filter(has).map(ed_model::TextRun::text).collect());
        }
    }
}

#[test]
fn formatting_across_a_concurrent_merge_covers_the_selection_and_text_typed_inside() {
    let base = seeded();
    let bold = vec![(PropKey::new(0, true), Some(AttrValue::Bool(true)))];
    let span = (Anchor::Elem(ch(11), Side::Before), Anchor::Elem(ch(21), Side::After));
    let format = [Op::SetProps { spans: vec![span], changes: bold }];
    let merge = [Op::Merge { op: id(1, 1), right: id(P2.0, P2.1) }];
    let typing = [typed(1, Anchor::Elem(ch(12), Side::After), "X")];
    let orders: [[&[Op]; 3]; 6] = [
        [&format, &merge, &typing],
        [&format, &typing, &merge],
        [&merge, &format, &typing],
        [&merge, &typing, &format],
        [&typing, &format, &merge],
        [&typing, &merge, &format],
    ];
    for order in orders {
        let doc = after(&base, &order);
        assert_eq!(text_of(&doc), ["abcXdefgh"]);
        let mut bolded = Vec::new();
        marked(doc.root(), &mut bolded);
        assert_eq!(bolded, ["bcXdef"]);
    }
}

#[test]
fn undo_of_formatting_leaves_a_later_change_by_someone_else() {
    let base = seeded();
    let mut server = Sequencer::new(base.clone(), Arc::new(AllowAll));
    let mut a = Client::new(1, &base);
    let mut b = Client::new(2, &base);
    let key = PropKey::new(0, true);
    let set = |from: u64, to: u64, value: i64| Op::SetProps {
        spans: vec![(Anchor::Elem(ch(from), Side::Before), Anchor::Elem(ch(to), Side::After))],
        changes: vec![(key, Some(AttrValue::Int(value)))],
    };
    server.submit(&a.session.edit(vec![set(10, 13, 1)]).unwrap()).unwrap();
    b.session.replica_mut().receive(server.log_since(0).unwrap()).unwrap();
    server.submit(&b.session.edit(vec![set(12, 13, 2)]).unwrap()).unwrap();
    a.session.replica_mut().receive(server.log_since(0).unwrap()).unwrap();
    server.submit(&a.session.undo().unwrap()).unwrap();
    let value = |server: &Sequencer, counter: u64| {
        let range = IdRange { actor: ActorId::new(0), start: counter, end: counter + 1 };
        server.state().char_props(range)[0].1.get(key).cloned()
    };
    assert_eq!([value(&server, 10), value(&server, 11)], [None, None]);
    assert_eq!([value(&server, 12), value(&server, 13)], [Some(AttrValue::Int(2)), Some(AttrValue::Int(2))]);
    server.submit(&a.session.redo().unwrap()).unwrap();
    assert_eq!([value(&server, 10), value(&server, 11)], [Some(AttrValue::Int(1)), Some(AttrValue::Int(1))]);
    assert_eq!([value(&server, 12), value(&server, 13)], [Some(AttrValue::Int(2)), Some(AttrValue::Int(2))]);
}

#[test]
fn two_changes_to_a_comment_undo_one_at_a_time() {
    let base = seeded();
    let mut a = Client::new(1, &base);
    let range = a.fresh(1);
    let put = Op::PutRange {
        id: range,
        kind: RangeKind(0),
        start: Anchor::Elem(ch(10), Side::Before),
        end: Anchor::Elem(ch(12), Side::After),
        data: None,
    };
    a.session.edit(vec![put]).unwrap();
    for value in [1, 2] {
        let op = a.fresh(1);
        a.session.edit(vec![Op::SetRangeData { op, id: range, data: Some(AttrValue::Int(value)) }]).unwrap();
    }
    let data = |a: &Client| a.view().range(range).unwrap().data.clone();
    a.session.undo().unwrap();
    assert_eq!(data(&a), Some(AttrValue::Int(1)));
    a.session.undo().unwrap();
    assert_eq!(data(&a), None);
    a.session.undo().unwrap();
    assert!(!a.view().range(range).unwrap().is_live());
    for expected in [None, Some(AttrValue::Int(1)), Some(AttrValue::Int(2))] {
        a.session.redo().unwrap();
        assert!(a.view().range(range).unwrap().is_live());
        assert_eq!(data(&a), expected);
    }
}

#[test]
fn a_replica_that_differs_from_the_server_finds_out_from_the_hash() {
    let base = seeded();
    let mut server = Sequencer::new(base.clone(), Arc::new(AllowAll)).with_hash_every(1);
    let drifted = base.apply(&typed(900, Anchor::Start(id(P1.0, P1.1)), "x")).unwrap().0;
    let mut honest = Replica::new(ActorId::new(3), base.clone(), 0, Arc::new(AllowAll));
    let mut wrong = Replica::new(ActorId::new(4), drifted, 0, Arc::new(AllowAll));
    let ops: Arc<[Op]> = Arc::from(vec![typed(1, Anchor::Start(id(P2.0, P2.1)), "y")]);
    let commit = server.submit(&Txn { actor: ActorId::new(2), id: 1, base_seq: 0, ops }).unwrap();
    assert!(commit.state_hash.is_some());
    assert_eq!(honest.receive(std::slice::from_ref(&commit)), Ok(Received::Changed));
    assert_eq!(wrong.receive(&[commit]), Err(ed_engine::ReplicaError::Diverged { seq: 1 }));
}

#[test]
fn an_edit_inside_text_that_was_locked_meanwhile_is_refused_and_leaves_the_view() {
    let base = seeded();
    let lock_kind = RangeKind(9);
    let rules: Arc<dyn Policy> =
        Arc::new(Rules::new(Role::Editor, Some(lock_kind)).with(ActorId::new(1), Role::Owner));
    let mut server = Sequencer::new(base.clone(), Arc::clone(&rules));
    let mut owner = Replica::new(ActorId::new(1), base.clone(), 0, Arc::clone(&rules));
    let mut editor = Replica::new(ActorId::new(2), base.clone(), 0, Arc::clone(&rules));

    let lock = Op::PutRange {
        id: id(1, 1),
        kind: lock_kind,
        start: Anchor::Elem(ch(10), Side::Before),
        end: Anchor::Elem(ch(13), Side::After),
        data: None,
    };
    let locking = owner.local(vec![lock]).unwrap();
    let inside = editor.local(vec![typed(1, Anchor::Elem(ch(11), Side::After), "X")]).unwrap();
    let outside = editor.local(vec![typed(2, Anchor::Elem(ch(21), Side::After), "Y")]).unwrap();
    assert_eq!(text_of(editor.view()), ["abXcd", "efYgh"]);

    let commits =
        [server.submit(&locking).unwrap(), server.submit(&inside).unwrap(), server.submit(&outside).unwrap()];
    assert!(matches!(commits[1].body, CommitBody::Refused { reason: Fail::Denied, op_index: 0 }));
    assert!(matches!(commits[2].body, CommitBody::Ops(_)));
    assert_eq!(editor.receive(&commits), Ok(Received::Changed));
    owner.receive(&commits).unwrap();
    assert_eq!(text_of(editor.view()), ["abcd", "efYgh"]);
    assert_eq!(text_of(owner.view()), ["abcd", "efYgh"]);
    assert_eq!(editor.confirmed().state_hash(), server.state().state_hash());

    let denied = editor.local(vec![typed(3, Anchor::Elem(ch(11), Side::After), "Z")]);
    assert_eq!(denied.map(|_| ()), Err((Fail::Denied, 0)));
    assert!(owner.local(vec![typed(1, Anchor::Elem(ch(11), Side::After), "Z")]).is_ok());
}

/// What is shown, without the ranges: annotations are not suggestions.
fn content(doc: &Document) -> String {
    let mut out = String::new();
    for line in shown_doc(doc).lines().filter(|line| !line.starts_with("range ")) {
        out.push_str(line);
        out.push('\n');
    }
    out
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(cases(400)))]

    #[test]
    fn everything_suggested_goes_when_rejected_and_stands_when_accepted(
        steps in prop::collection::vec(step(), 1..60),
    ) {
        let base = seeded();
        let mut client = Client::new(1, &base);
        let start = content(client.view());
        let (suggestion, _) = client.session.open_suggestion(None).unwrap();
        client.suggesting = Some(suggestion);
        for step in steps.iter().filter(|step| step.what < 17 || step.what == 19) {
            client.act(step)?;
        }
        let pending = client.view().clone();
        let found = pending.suggestion(suggestion).unwrap().clone();

        // Accepting does what was proposed, and nothing else.
        let mut expected = pending.clone();
        for (n, proposed) in found.proposed.iter().enumerate() {
            let op = id(50, n as u64 + 1);
            let direct = match proposed {
                Proposed::Delete(elems) => Op::Delete { op, elems: elems.clone() },
                Proposed::Join(right) => Op::Merge { op, right: *right },
            };
            expected = expected.apply(&direct).unwrap().0;
        }
        for accept in [false, true] {
            prop_assert!(client.session.resolve(suggestion, accept).is_some());
            client.view().check().map_err(TestCaseError::fail)?;
            let want = if accept { content(&expected) } else { start.clone() };
            prop_assert_eq!(&content(client.view()), &want, "accept={}\n{}", accept, client.log.join("\n"));
            prop_assert!(client.session.resolve(suggestion, !accept).is_none(), "closed twice");
            prop_assert!(client.session.undo().is_some(), "closing could not be undone");
            prop_assert_eq!(content(client.view()), content(&pending), "reopened after accept={}", accept);
            prop_assert!(client.session.redo().is_some());
            prop_assert_eq!(&content(client.view()), &want, "closed again, accept={}", accept);
            prop_assert!(client.session.undo().is_some());
        }
    }

    /// Nothing a suggest-only user gets past the server changes what rejecting their suggestions leaves,
    /// whether it comes from their editor or is sent to the server directly.
    #[test]
    fn a_suggest_only_user_cannot_change_the_original(steps in prop::collection::vec(step(), 1..80)) {
        let base = seeded();
        let rules: Arc<dyn Policy> =
            Arc::new(Rules::new(Role::Editor, None).with(ActorId::new(1), Role::Suggester));
        let mut server = Sequencer::new(base.clone(), Arc::clone(&rules));
        let mut client = Client::with_policy(1, &base, Arc::clone(&rules));
        // What is left after rejecting every open suggestion of the user, newest first.
        let original = |doc: &Document| -> String {
            let open: Vec<Id> = doc
                .suggestions_of(ActorId::new(1))
                .filter(|(_, found)| found.status == Status::Open)
                .map(|(id, _)| id)
                .collect();
            let mut left = doc.clone();
            for (n, suggestion) in open.iter().rev().enumerate() {
                let reject = Op::Resolve { op: id(60, n as u64 + 1), id: *suggestion, accept: false };
                left = left.apply(&reject).unwrap().0;
            }
            content(&left)
        };
        let start = original(server.state());
        let mut forged = 1_000_000;
        let mut honest_edits = 0;
        for step in steps.iter().filter(|step| step.what < 20 || step.what >= 32) {
            let direct = step.b.index(4) == 0 && step.what < 17;
            if direct {
                let ops = edit(&mut client, step);
                forged += 1;
                let base_seq = client.session.replica().seq();
                client.outbox.push_back(Txn { actor: ActorId::new(1), id: forged, base_seq, ops: ops.into() });
            } else {
                if client.open_suggestion().is_none() && step.what < 32 {
                    let (suggestion, txn) = client.session.open_suggestion(None).unwrap();
                    client.suggesting = Some(suggestion);
                    client.outbox.push_back(txn);
                }
                if step.what < 32 {
                    client.act(step)?;
                } else if let Some(own) = client.open_suggestion().filter(|_| step.flag) {
                    // Withdraw the current suggestion.
                    let txn = client.session.resolve(own, false);
                    prop_assert!(txn.is_some(), "a suggester could not withdraw their own suggestion");
                    client.outbox.extend(txn);
                } else {
                    client.suggesting = None;
                }
            }
            while let Some(txn) = client.outbox.pop_front() {
                let before = server.state().clone();
                let commit = server.submit(&txn).unwrap();
                if matches!(commit.body, CommitBody::Ops(_)) {
                    prop_assert_eq!(
                        original(server.state()),
                        original(&before),
                        "{:?}\n{}\n{}",
                        &txn.ops,
                        server.state().dump().lines().filter(|line| line.starts_with("suggestion")).collect::<Vec<_>>().join("\n"),
                        client.log.join("\n")
                    );
                    honest_edits += u32::from(!direct);
                } else {
                    prop_assert!(direct, "an honest suggestion was refused: {:?} {:?}", &txn.ops, &commit.body);
                    prop_assert!(Arc::ptr_eq(before.root(), server.state().root()));
                }
            }
            receive(&mut client, &server, server.seq() as usize, true)?;
        }
        prop_assert_eq!(original(server.state()), start);
        let _ = honest_edits;
    }
}

#[test]
fn in_suggestion_mode_backspacing_your_own_text_really_deletes_it() {
    let base = seeded();
    let mut client = Client::new(1, &base);
    let (suggestion, _) = client.session.open_suggestion(None).unwrap();
    let first = client.fresh(3);
    let type_it = typed_by(first, Anchor::Elem(ch(11), Side::After), "XYZ");
    client.session.suggest(suggestion, vec![type_it]).unwrap();
    let mut elems = IdRangeSet::new();
    elems.insert(IdRange { actor: ActorId::new(1), start: first.counter() + 2, end: first.counter() + 3 });
    elems.insert(IdRange { actor: ActorId::new(0), start: 12, end: 13 });
    let op = client.fresh(1);
    client.session.suggest(suggestion, vec![Op::Delete { op, elems }]).unwrap();
    assert_eq!(text_of(client.view()), ["abXYcd", "efgh"]);
    let found = client.view().suggestion(suggestion).unwrap();
    let mut other = IdRangeSet::new();
    other.insert(IdRange { actor: ActorId::new(0), start: 12, end: 13 });
    assert_eq!(found.proposed, [Proposed::Delete(other)], "only the text that was there before is proposed");

    client.session.undo().unwrap();
    assert_eq!(text_of(client.view()), ["abXYZcd", "efgh"]);
    assert_eq!(client.view().suggestion(suggestion).unwrap().proposed, [], "the proposal was withdrawn");
    client.session.undo().unwrap();
    assert_eq!(text_of(client.view()), ["abcd", "efgh"]);
    client.session.redo().unwrap();
    client.session.redo().unwrap();
    assert_eq!(text_of(client.view()), ["abXYcd", "efgh"]);
    client.session.resolve(suggestion, true).unwrap();
    assert_eq!(text_of(client.view()), ["abXYd", "efgh"]);
    client.session.undo().unwrap();
    assert_eq!(text_of(client.view()), ["abXYcd", "efgh"]);
    client.session.resolve(suggestion, false).unwrap();
    assert_eq!(text_of(client.view()), ["abcd", "efgh"]);
}

fn typed_by(id0: Id, at: Anchor, text: &str) -> Op {
    Op::InsertText { id0, at, text: Arc::from(text), props: TextProps::Inherit }
}

#[test]
fn a_suggest_only_user_is_held_to_suggesting_by_the_server() {
    let base = seeded();
    let rules: Arc<dyn Policy> =
        Arc::new(Rules::new(Role::Editor, None).with(ActorId::new(1), Role::Suggester));
    let mut server = Sequencer::new(base.clone(), Arc::clone(&rules));
    let mut next = 0;
    let mut send = |server: &mut Sequencer, actor: u64, ops: Vec<Op>| {
        next += 1;
        let txn = Txn { actor: ActorId::new(actor), id: next, base_seq: 0, ops: ops.into() };
        matches!(server.submit(&txn).unwrap().body, CommitBody::Ops(_))
    };
    let mut chars = IdRangeSet::new();
    chars.insert(IdRange { actor: ActorId::new(0), start: 10, end: 12 });
    let (own, theirs) = (id(1, 1), id(2, 1));
    let typing = |n| typed_by(id(1, n), Anchor::Elem(ch(11), Side::After), "X");
    let under = |suggestion, op| Op::Suggest { id: suggestion, op: Box::new(op) };

    assert!(!send(&mut server, 1, vec![typing(10)]), "plain typing");
    assert!(
        !send(&mut server, 1, vec![Op::Delete { op: id(1, 11), elems: chars.clone() }]),
        "plain deletion"
    );
    assert!(
        !send(&mut server, 1, vec![Op::OpenSuggestion { id: id(2, 9), data: None }]),
        "someone else's id"
    );
    assert!(send(&mut server, 1, vec![Op::OpenSuggestion { id: own, data: None }]));
    assert!(send(&mut server, 2, vec![Op::OpenSuggestion { id: theirs, data: None }]));
    assert!(send(
        &mut server,
        1,
        vec![under(own, typing(20)), under(own, Op::Delete { op: id(1, 21), elems: chars.clone() })]
    ));
    assert!(!send(&mut server, 1, vec![under(theirs, typing(30))]), "into someone else's suggestion");
    assert!(!send(&mut server, 1, vec![Op::Resolve { op: id(1, 31), id: own, accept: true }]), "accepting");
    assert!(
        !send(&mut server, 1, vec![Op::Resolve { op: id(1, 32), id: theirs, accept: false }]),
        "rejecting another's"
    );
    let mut mine = IdRangeSet::new();
    mine.insert_id(id(1, 20));
    assert!(
        !send(&mut server, 1, vec![Op::Delete { op: id(1, 33), elems: mine.clone() }]),
        "outside the suggestion"
    );
    assert!(send(&mut server, 1, vec![under(own, Op::Delete { op: id(1, 33), elems: mine.clone() })]));
    assert_eq!(text_of(server.state()), ["abcd", "efgh"], "their own suggested text is really deleted");
    assert!(send(&mut server, 1, vec![under(own, Op::Restore { op: id(1, 33), elems: mine })]));
    assert!(
        !send(&mut server, 1, vec![under(own, Op::Restore { op: id(1, 21), elems: chars.clone() })]),
        "restoring other text"
    );
    assert_eq!(text_of(server.state()), ["abXcd", "efgh"]);

    assert!(
        send(&mut server, 2, vec![Op::Resolve { op: id(2, 2), id: own, accept: true }]),
        "an editor accepts"
    );
    assert_eq!(text_of(server.state()), ["Xcd", "efgh"]);
    assert!(!send(&mut server, 1, vec![under(own, typing(40))]), "into a closed suggestion");
    assert!(!send(&mut server, 1, vec![Op::Reopen { op: id(1, 41), id: own }]), "reopening");
    assert!(
        !send(&mut server, 1, vec![Op::Resolve { op: id(1, 42), id: own, accept: false }]),
        "withdrawing it"
    );

    let (start, end) = (Anchor::Elem(ch(12), Side::Before), Anchor::Elem(ch(13), Side::After));
    let range = |id| Op::PutRange { id, kind: RangeKind(7), start, end, data: None };
    let data = |op, id| Op::SetRangeData { op, id, data: None };
    assert!(send(&mut server, 2, vec![range(id(2, 50))]));
    assert!(
        send(&mut server, 1, vec![range(id(1, 50)), data(id(1, 51), id(1, 50))]),
        "a comment of their own"
    );
    assert!(!send(&mut server, 1, vec![range(id(2, 52))]), "under someone else's id");
    assert!(
        !send(&mut server, 1, vec![data(id(1, 53), id(2, 50))]),
        "changing or settling another's comment"
    );
}

#[test]
fn undoing_a_suggested_split_really_rejoins_the_paragraph() {
    let base = seeded();
    let mut client = Client::new(1, &base);
    let (suggestion, _) = client.session.open_suggestion(None).unwrap();
    let new_id = client.fresh(1);
    client
        .session
        .suggest(suggestion, vec![Op::Split { at: Anchor::Elem(ch(11), Side::After), new_id }])
        .unwrap();
    assert_eq!(text_of(client.view()), ["ab", "cd", "efgh"]);
    client.session.undo().unwrap();
    assert_eq!(text_of(client.view()), ["abcd", "efgh"], "the join is done, not proposed");
    assert_eq!(client.view().suggestion(suggestion).unwrap().proposed, []);
    client.session.redo().unwrap();
    assert_eq!(text_of(client.view()), ["ab", "cd", "efgh"]);
    client.session.resolve(suggestion, false).unwrap();
    assert_eq!(text_of(client.view()), ["abcd", "efgh"]);
}

#[test]
fn a_suggest_only_user_can_undo_and_redo_their_suggested_edits() {
    let base = seeded();
    let rules: Arc<dyn Policy> =
        Arc::new(Rules::new(Role::Editor, None).with(ActorId::new(1), Role::Suggester));
    let mut server = Sequencer::new(base.clone(), Arc::clone(&rules));
    let mut client = Client::with_policy(1, &base, Arc::clone(&rules));
    let (suggestion, opening) = client.session.open_suggestion(None).unwrap();
    let mut sent = vec![opening];
    let (first, block, op) = (client.fresh(2), client.fresh(1), client.fresh(1));
    let mut elems = IdRangeSet::new();
    elems.insert(IdRange { actor: ActorId::new(0), start: 20, end: 22 });
    let edits = vec![
        typed_by(first, Anchor::Elem(ch(11), Side::After), "XY"),
        Op::Split { at: Anchor::Elem(first, Side::After), new_id: block },
        Op::Delete { op, elems },
    ];
    for edit in edits {
        sent.push(client.session.suggest(suggestion, vec![edit]).unwrap());
    }
    assert_eq!(text_of(client.view()), ["abX", "Ycd", "efgh"]);
    // The first undo only withdraws the proposed deletion, so the text does not change.
    for expected in [["abX", "Ycd", "efgh"].as_slice(), &["abXYcd", "efgh"], &["abcd", "efgh"]] {
        sent.push(client.session.undo().expect("a suggest-only user could not undo"));
        assert_eq!(text_of(client.view()), expected);
    }
    assert_eq!(client.view().suggestion(suggestion).unwrap().proposed, []);
    for _ in 0..3 {
        sent.push(client.session.redo().expect("a suggest-only user could not redo"));
    }
    assert_eq!(text_of(client.view()), ["abX", "Ycd", "efgh"]);
    for txn in &sent {
        assert!(matches!(server.submit(txn).unwrap().body, CommitBody::Ops(_)), "refused: {:?}", txn.ops);
    }
    assert_eq!(text_of(server.state()), ["abX", "Ycd", "efgh"]);
    let reject = Op::Resolve { op: id(2, 1), id: suggestion, accept: false };
    assert_eq!(text_of(&server.state().apply(&reject).unwrap().0), ["abcd", "efgh"]);
    let accept = Op::Resolve { op: id(2, 1), id: suggestion, accept: true };
    assert_eq!(text_of(&server.state().apply(&accept).unwrap().0), ["abX", "Ycd", "gh"]);
}

#[test]
fn a_client_that_fell_behind_starts_again_from_a_snapshot_and_keeps_its_work() {
    let base = seeded();
    let mut server = Sequencer::new(base.clone(), Arc::new(AllowAll)).with_hash_every(1);
    let mut busy = Client::new(1, &base);
    let mut away = Client::new(2, &base);

    let first = away.fresh(1);
    let sent = away.session.edit(vec![typed_by(first, Anchor::Elem(ch(21), Side::After), "S")]).unwrap();
    server.submit(&sent).unwrap();
    let unsent_id = away.fresh(1);
    let unsent =
        away.session.edit(vec![typed_by(unsent_id, Anchor::Elem(ch(22), Side::After), "U")]).unwrap();
    let mut gone = IdRangeSet::new();
    gone.insert(IdRange { actor: ActorId::new(0), start: 10, end: 14 });
    let doomed_id = away.fresh(1);
    let doomed =
        away.session.edit(vec![typed_by(doomed_id, Anchor::Elem(ch(11), Side::After), "D")]).unwrap();

    // Meanwhile the first paragraph's text is deleted and purged, so `doomed` names text that is gone.
    let op = busy.fresh(1);
    let delete = busy.session.edit(vec![Op::Delete { op, elems: gone }]).unwrap();
    server.submit(&delete).unwrap();
    server.purge(server.seq() + 1).unwrap();

    let snapshot = Document::from_snapshot(&server.state().snapshot()).unwrap();
    let lost = away.session.replica_mut().reset(snapshot, server.seq(), server.acked(ActorId::new(2)));
    // What is still queued now counts as made on the state handed over.
    let rebased = |txn: &Txn| Txn { base_seq: server.seq(), ..txn.clone() };
    assert_eq!(lost, [rebased(&doomed)], "the edit on purged text is handed back");
    assert_eq!(text_of(away.view()), ["", "efSgUh"]);
    let queued: Vec<Txn> = away.session.replica().unconfirmed().cloned().collect();
    assert_eq!(queued, [rebased(&unsent), rebased(&doomed)]);

    let from = server.seq();
    let commits: Vec<Commit> = queued.iter().map(|txn| server.submit(txn).unwrap()).collect();
    assert!(matches!(commits[1].body, CommitBody::Refused { reason: Fail::Dependency, .. }));
    assert_eq!(server.log_since(from).unwrap().len(), 2);
    assert_eq!(away.session.replica_mut().receive(&commits), Ok(Received::Unchanged));
    assert_eq!(away.session.replica().pending_len(), 0);
    assert_eq!(text_of(away.view()), ["", "efSgUh"]);
    assert_eq!(away.session.replica().confirmed().state_hash(), server.state().state_hash());

    // Someone who joins now needs nothing but the snapshot.
    let late = Replica::new(
        ActorId::new(3),
        Document::from_snapshot(&server.state().snapshot()).unwrap(),
        server.seq(),
        Arc::new(AllowAll),
    );
    assert_eq!(late.view().state_hash(), server.state().state_hash());
}

#[test]
fn undo_leaves_alone_what_someone_else_changed_since() {
    let base = seeded();
    let mut server = Sequencer::new(base.clone(), Arc::new(AllowAll));
    let mut a = Client::new(1, &base);
    let mut b = Client::new(2, &base);
    let (first, second, root) = (id(P1.0, P1.1), id(P2.0, P2.1), id(0, 0));

    // A changes the kind of a block and moves it; then B does both again.
    let op = a.fresh(1);
    let kind = a.session.edit(vec![Op::SetKind { op, node: first, kind: KindId(7) }]).unwrap();
    let moved = a.session.edit(vec![Op::Move { node: first, pos: NodePos::After(second) }]).unwrap();
    server.submit(&kind).unwrap();
    server.submit(&moved).unwrap();
    b.session.replica_mut().receive(server.log_since(0).unwrap()).unwrap();
    let op = b.fresh(1);
    let theirs = b
        .session
        .edit(vec![
            Op::SetKind { op, node: first, kind: KindId(8) },
            Op::Move { node: first, pos: NodePos::FirstIn(root) },
        ])
        .unwrap();
    server.submit(&theirs).unwrap();
    a.session.replica_mut().receive(server.log_since(0).unwrap()).unwrap();
    assert_eq!(text_of(a.view()), ["abcd", "efgh"]);

    // Neither of A's steps is still what the document shows, so undoing them changes nothing.
    assert!(a.session.undo().is_none(), "undo moved a block someone else had moved since");
    assert!(a.session.undo().is_none(), "undo changed a kind someone else had set since");
    assert_eq!(a.view().node(first).unwrap().kind(), KindId(8));
    assert_eq!(text_of(a.view()), ["abcd", "efgh"]);

    // B's own step is still current and is undone in full.
    server.submit(&b.session.undo().unwrap()).unwrap();
    assert_eq!(server.state().node(first).unwrap().kind(), KindId(7));
    assert_eq!(text_of(server.state()), ["efgh", "abcd"]);
}

#[test]
fn a_proposal_withdrawn_directly_comes_back_on_undo() {
    let base = seeded();
    let mut client = Client::new(1, &base);
    let (suggestion, _) = client.session.open_suggestion(None).unwrap();
    let mut elems = IdRangeSet::new();
    elems.insert(IdRange { actor: ActorId::new(0), start: 10, end: 12 });
    let op = client.fresh(1);
    client.session.suggest(suggestion, vec![Op::Delete { op, elems: elems.clone() }]).unwrap();
    let what = Proposed::Delete(elems);
    client.session.edit(vec![Op::Retract { id: suggestion, what: what.clone() }]).unwrap();
    assert_eq!(client.view().suggestion(suggestion).unwrap().proposed, []);
    client.session.undo().unwrap();
    assert_eq!(client.view().suggestion(suggestion).unwrap().proposed, [what]);
    client.session.redo().unwrap();
    assert_eq!(client.view().suggestion(suggestion).unwrap().proposed, []);
}

#[test]
fn a_client_behind_a_checkpoint_starts_again_and_keeps_its_work() {
    let root = id(0, 0);
    let para = id(0, 1);
    let doc = Document::new(root, KindId(0));
    let block =
        Op::InsertNode { id: para, kind: KindId(1), shape: Shape::Inline, pos: NodePos::FirstIn(root) };
    let doc = doc.apply(&block).unwrap().0;
    let mut server = Sequencer::new(doc.clone(), Arc::new(AllowAll));
    let replica = |actor: u64| Replica::new(ActorId::new(actor), doc.clone(), 0, Arc::new(AllowAll));
    let (mut online, mut offline) = (Session::new(replica(1), 1), Session::new(replica(2), 1));
    let typed = |session: &mut Session, text: &str| {
        let id0 = session.fresh(text.chars().count() as u64).unwrap();
        let op =
            Op::InsertText { id0, at: Anchor::Start(para), text: Arc::from(text), props: TextProps::Inherit };
        session.edit(vec![op]).unwrap()
    };
    // The offline user's first transaction reaches the server; its answer never reaches them.
    let sent = typed(&mut offline, "a");
    server.submit(&sent).unwrap();
    let queued = typed(&mut offline, "b");
    for text in ["x", "y"] {
        let txn = typed(&mut online, text);
        server.submit(&txn).unwrap();
        let log = server.log_since(online.replica().seq()).unwrap().to_vec();
        online.replica_mut().receive(&log).unwrap();
    }
    server.checkpoint().unwrap();

    // Back online: everything they could ask for is gone from the log.
    assert!(matches!(server.submit(&queued), Err(ed_sync::SubmitError::Stale)));
    assert!(matches!(server.submit(&sent), Err(ed_sync::SubmitError::Stale)));
    assert!(server.log_since(offline.replica().seq()).is_none());
    let acked = server.acked(ActorId::new(2));
    let dropped = offline.replica_mut().reset(server.state().clone(), server.seq(), acked);
    assert_eq!(dropped, vec![]);
    let again: Vec<Txn> = offline.replica().unconfirmed().cloned().collect();
    assert_eq!(again.len(), 1, "only the transaction the server never saw is sent again");
    for txn in &again {
        let resent = Txn { base_seq: server.seq(), ..txn.clone() };
        let commit = server.submit(&resent).unwrap();
        offline.replica_mut().receive(&[commit]).unwrap();
    }
    let online_log = server.log_since(online.replica().seq()).unwrap().to_vec();
    online.replica_mut().receive(&online_log).unwrap();
    assert_eq!(offline.replica().view().visible_hash(), server.state().visible_hash());
    assert_eq!(online.replica().view().visible_hash(), server.state().visible_hash());
    assert_eq!(server.state().text(para).unwrap().chars().count(), 4);
}

#[test]
fn going_back_to_a_version_is_one_step_that_can_be_undone() {
    let root = id(0, 0);
    let para = id(0, 1);
    let block =
        Op::InsertNode { id: para, kind: KindId(1), shape: Shape::Inline, pos: NodePos::FirstIn(root) };
    let doc = Document::new(root, KindId(0)).apply(&block).unwrap().0;
    let mut server = Sequencer::new(doc.clone(), Arc::new(AllowAll));
    let mut session = Session::new(Replica::new(ActorId::new(1), doc, 0, Arc::new(AllowAll)), 1);
    let send = |session: &mut Session, server: &mut Sequencer, txn: Txn| {
        let commit = server.submit(&txn).unwrap();
        session.replica_mut().receive(&[commit]).unwrap();
    };
    let typed = |session: &mut Session, at: Anchor, text: &str| {
        let id0 = session.fresh(text.chars().count() as u64).unwrap();
        let op = Op::InsertText { id0, at, text: Arc::from(text), props: TextProps::Inherit };
        (id0, session.edit(vec![op]).unwrap())
    };
    let (first, txn) = typed(&mut session, Anchor::Start(para), "the agreed text");
    send(&mut session, &mut server, txn);
    let version = server.save_version(Some("agreed"), 1).unwrap().unwrap();
    let agreed = session.replica().view().visible_hash();
    assert_eq!(version.visible_hash, agreed);

    // Later edits: more text, a deletion, a new paragraph by a split.
    let (_, txn) = typed(&mut session, Anchor::Elem(first, Side::Before), "NOT ");
    send(&mut session, &mut server, txn);
    let op = session.fresh(1).unwrap();
    let mut elems = IdRangeSet::new();
    elems.insert(IdRange { actor: ActorId::new(1), start: first.counter(), end: first.counter() + 4 });
    let txn = session.edit(vec![Op::Delete { op, elems }]).unwrap();
    send(&mut session, &mut server, txn);
    let new_id = session.fresh(1).unwrap();
    let at = Anchor::Elem(first.offset(8).unwrap(), Side::Before);
    let txn = session.edit(vec![Op::Split { at, new_id }]).unwrap();
    send(&mut session, &mut server, txn);
    let edited = session.replica().view().visible_hash();
    assert_ne!(edited, agreed);

    // Going back reads exactly as the version did, under the same ids, and the server agrees.
    let old = server.version(version.seq).unwrap().unwrap();
    let txn = session.restore(&old, None).unwrap().unwrap();
    send(&mut session, &mut server, txn);
    assert_eq!(session.replica().view().text(para).unwrap(), "the agreed text");
    assert_eq!(server.state().visible_hash(), agreed);
    assert!(matches!(session.restore(&old, None), Ok(None)), "nothing is left to restore");
    // One undo takes the whole restore back; one redo applies it again.
    let txn = session.undo().unwrap();
    send(&mut session, &mut server, txn);
    assert_eq!(server.state().visible_hash(), edited);
    let txn = session.redo().unwrap();
    send(&mut session, &mut server, txn);
    assert_eq!(server.state().visible_hash(), agreed);
}
