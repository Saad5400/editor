//! What a lock stops an editor from doing, and what it must not stop.
#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::too_many_lines,
    clippy::arithmetic_side_effects,
    clippy::panic,
    reason = "test code"
)]

use std::sync::Arc;

use ed_base::{ActorId, ElemId, IdRange, IdRangeSet};
use ed_model::{
    Anchor, AttrKey, AttrValue, Axis, Document, Fail, KindId, NodePos, Op, PropKey, RangeKind, Role, Rules,
    Shape, Side, TextProps, UNSEQUENCED, cell_child_id,
};

type Id = ElemId;

const LOCK: RangeKind = RangeKind(7);
const NOTE: RangeKind = RangeKind(1);
const OWNER: u64 = 1;
const EDITOR: u64 = 2;
const READER: u64 = 3;

fn id(actor: u64, counter: u64) -> Id {
    Id::new(ActorId::new(actor), counter).unwrap()
}

fn ids(actor: u64, start: u64, end: u64) -> IdRangeSet {
    let mut set = IdRangeSet::new();
    set.insert(IdRange { actor: ActorId::new(actor), start, end });
    set
}

fn rules() -> Rules {
    Rules::new(Role::Editor, Some(LOCK))
        .with(ActorId::new(OWNER), Role::Owner)
        .with(ActorId::new(READER), Role::Reader)
}

fn before(c: u64) -> Anchor {
    Anchor::Elem(id(0, c), Side::Before)
}

fn after(c: u64) -> Anchor {
    Anchor::Elem(id(0, c), Side::After)
}

fn block(n: u64) -> Id {
    id(0, n)
}

fn typed(counter: u64, at: Anchor) -> Op {
    Op::InsertText { id0: id(EDITOR, counter), at, text: Arc::from("x"), props: TextProps::Inherit }
}

fn lock(n: u64, start: Anchor, end: Anchor) -> Op {
    Op::PutRange { id: id(OWNER, n), kind: LOCK, start, end, data: None }
}

/// Three paragraphs, blocks 1 to 3, holding "abc", "def", "ghi" as characters 11–13, 21–23, 31–33.
fn three() -> Document {
    let root = id(0, 0);
    let mut ops = Vec::new();
    for (n, text) in [(1, "abc"), (2, "def"), (3, "ghi")] {
        let pos = if n == 1 { NodePos::FirstIn(root) } else { NodePos::After(block(n - 1)) };
        ops.push(Op::InsertNode { id: block(n), kind: KindId(1), shape: Shape::Inline, pos });
        ops.push(Op::InsertText {
            id0: id(0, n * 10 + 1),
            at: Anchor::Start(block(n)),
            text: Arc::from(text),
            props: TextProps::Inherit,
        });
    }
    Document::new(root, KindId(0)).apply_all(&ops).unwrap()
}

fn allowed(doc: &Document, actor: u64, op: &Op) -> bool {
    match doc.apply_txn(ActorId::new(actor), std::slice::from_ref(op), &rules(), UNSEQUENCED) {
        Ok(_) => true,
        Err((Fail::Denied, _)) => false,
        Err((other, _)) => panic!("{op:?} failed with {other:?}"),
    }
}

fn check(doc: &Document, cases: &[(bool, Op)]) {
    for (expected, op) in cases {
        assert_eq!(allowed(doc, EDITOR, op), *expected, "editor: {op:?}");
        assert!(allowed(doc, OWNER, op), "owner: {op:?}");
        assert!(!allowed(doc, READER, op), "reader: {op:?}");
    }
}

fn bold(spans: Vec<(Anchor, Anchor)>) -> Op {
    Op::SetProps { spans, changes: vec![(PropKey::new(0, true), Some(AttrValue::Bool(true)))] }
}

#[test]
fn a_lock_on_one_word_leaves_the_rest_of_its_paragraph_editable() {
    let doc = three().apply(&lock(1, before(22), after(22))).unwrap().0;
    let attr =
        |node| Op::SetAttr { op: id(EDITOR, 90), node, key: AttrKey(1), value: Some(AttrValue::Int(1)) };
    check(
        &doc,
        &[
            (true, typed(1, after(21))),
            (true, typed(1, after(22))),
            (true, typed(1, before(23))),
            (true, typed(1, Anchor::Start(block(2)))),
            (true, Op::Delete { op: id(EDITOR, 1), elems: ids(0, 21, 22) }),
            (true, Op::Delete { op: id(EDITOR, 1), elems: ids(0, 23, 24) }),
            (false, Op::Delete { op: id(EDITOR, 1), elems: ids(0, 22, 23) }),
            (false, Op::Delete { op: id(EDITOR, 1), elems: ids(0, 21, 24) }),
            (true, bold(vec![(before(21), after(21))])),
            (true, bold(vec![(before(23), after(23))])),
            (false, bold(vec![(before(21), after(23))])),
            (false, bold(vec![(after(23), before(22))])),
            (false, Op::SetPropsOn { elems: ids(0, 22, 23), changes: vec![(PropKey::new(0, true), None)] }),
            (true, Op::Split { at: after(21), new_id: id(EDITOR, 1) }),
            (true, Op::Split { at: after(22), new_id: id(EDITOR, 1) }),
            (true, Op::Merge { op: id(EDITOR, 1), right: block(2) }),
            (true, Op::Merge { op: id(EDITOR, 1), right: block(3) }),
            (false, attr(block(2))),
            (true, attr(block(1))),
            (false, Op::Move { node: block(2), pos: NodePos::FirstIn(id(0, 0)) }),
            (true, Op::Move { node: block(3), pos: NodePos::FirstIn(id(0, 0)) }),
            (false, Op::Delete { op: id(EDITOR, 1), elems: ids(0, 2, 3) }),
            (true, Op::Delete { op: id(EDITOR, 1), elems: ids(0, 1, 2) }),
            (false, lock(2, before(11), after(11))),
            (false, Op::Delete { op: id(EDITOR, 1), elems: ids(OWNER, 1, 2) }),
            (false, Op::SetRangeData { op: id(EDITOR, 1), id: id(OWNER, 1), data: None }),
            (
                true,
                Op::PutRange { id: id(EDITOR, 1), kind: NOTE, start: before(22), end: after(22), data: None },
            ),
        ],
    );
}

#[test]
fn a_lock_across_paragraphs_covers_the_breaks_between_them() {
    let doc = three().apply(&lock(1, before(12), after(32))).unwrap().0;
    let node = |pos| Op::InsertNode { id: id(EDITOR, 1), kind: KindId(1), shape: Shape::Inline, pos };
    check(
        &doc,
        &[
            (true, typed(1, before(12))),
            (false, typed(1, after(12))),
            (false, typed(1, Anchor::Start(block(2)))),
            (true, typed(1, after(32))),
            (false, Op::Merge { op: id(EDITOR, 1), right: block(2) }),
            (false, Op::Merge { op: id(EDITOR, 1), right: block(3) }),
            (false, node(NodePos::After(block(1)))),
            (false, node(NodePos::After(block(2)))),
            (true, node(NodePos::After(block(3)))),
            (true, node(NodePos::FirstIn(id(0, 0)))),
            (false, Op::Split { at: after(21), new_id: id(EDITOR, 1) }),
            (true, Op::Split { at: after(11), new_id: id(EDITOR, 1) }),
            (true, Op::Split { at: after(32), new_id: id(EDITOR, 1) }),
            (false, Op::Move { node: block(3), pos: NodePos::FirstIn(id(0, 0)) }),
        ],
    );
}

#[test]
fn a_lock_whose_end_is_anchored_outside_takes_in_text_typed_at_that_edge() {
    let doc = three().apply(&lock(1, after(21), before(23))).unwrap().0;
    check(
        &doc,
        &[
            (false, typed(1, after(21))),
            (false, typed(1, before(22))),
            (false, typed(1, after(22))),
            (false, typed(1, before(23))),
            (true, typed(1, after(23))),
            (true, typed(1, before(21))),
            (true, Op::Delete { op: id(EDITOR, 1), elems: ids(0, 21, 22) }),
            (true, Op::Delete { op: id(EDITOR, 1), elems: ids(0, 23, 24) }),
        ],
    );
    let gap = three().apply(&lock(1, after(21), before(22))).unwrap().0;
    check(&gap, &[(false, typed(1, after(21))), (true, typed(1, after(22))), (true, typed(1, before(21)))]);
}

/// A paragraph "ab" (characters 11, 12), a 2×2 table whose cells hold one letter each (characters 100–103,
/// row by row), and a paragraph "yz" (characters 41, 42).
fn with_table() -> (Document, Id, [Id; 2], [Id; 2]) {
    let root = id(0, 0);
    let (first, grid, last) = (block(1), block(2), block(4));
    let (rows, cols) = ([id(0, 50), id(0, 51)], [id(0, 60), id(0, 61)]);
    let text =
        |id0, at, text: &str| Op::InsertText { id0, at, text: Arc::from(text), props: TextProps::Inherit };
    let mut ops = vec![
        Op::InsertNode { id: first, kind: KindId(1), shape: Shape::Inline, pos: NodePos::FirstIn(root) },
        text(id(0, 11), Anchor::Start(first), "ab"),
        Op::InsertNode {
            id: grid,
            kind: KindId(2),
            shape: Shape::Grid { cell: KindId(3), child: KindId(1) },
            pos: NodePos::After(first),
        },
        Op::InsertNode { id: last, kind: KindId(1), shape: Shape::Inline, pos: NodePos::After(grid) },
        text(id(0, 41), Anchor::Start(last), "yz"),
        Op::InsertLine { axis: Axis::Row, id: rows[0], grid, after: None },
        Op::InsertLine { axis: Axis::Row, id: rows[1], grid, after: Some(rows[0]) },
        Op::InsertLine { axis: Axis::Col, id: cols[0], grid, after: None },
        Op::InsertLine { axis: Axis::Col, id: cols[1], grid, after: Some(cols[0]) },
    ];
    let mut counter = 100;
    for row in rows {
        for col in cols {
            ops.push(Op::Materialise { grid, row, col });
            ops.push(text(id(0, counter), Anchor::Start(cell_child_id(grid, row, col)), "c"));
            counter += 1;
        }
    }
    (Document::new(root, KindId(0)).apply_all(&ops).unwrap(), grid, rows, cols)
}

#[test]
fn a_lock_in_one_cell_leaves_the_other_rows_and_columns_alone() {
    let (doc, grid, rows, cols) = with_table();
    let doc = doc.apply(&lock(1, before(100), after(100))).unwrap().0;
    let delete =
        |line: Id| Op::Delete { op: id(EDITOR, 1), elems: ids(0, line.counter(), line.counter() + 1) };
    let line = |axis, after| Op::InsertLine { axis, id: id(EDITOR, 1), grid, after };
    let region = |r1, c1, r2, c2| Op::SetRegion { id: id(EDITOR, 1), grid, r1, c1, r2, c2 };
    check(
        &doc,
        &[
            (false, delete(rows[0])),
            (true, delete(rows[1])),
            (false, delete(cols[0])),
            (true, delete(cols[1])),
            (true, line(Axis::Row, None)),
            (true, line(Axis::Row, Some(rows[0]))),
            (true, line(Axis::Col, Some(cols[0]))),
            (false, region(rows[0], cols[0], rows[0], cols[1])),
            (true, region(rows[1], cols[0], rows[1], cols[1])),
            (true, typed(1, after(101))),
            (false, Op::Delete { op: id(EDITOR, 1), elems: ids(0, 2, 3) }),
        ],
    );
}

#[test]
fn a_lock_around_a_table_covers_its_rows_and_columns() {
    let (doc, grid, rows, cols) = with_table();
    let doc = doc.apply(&lock(1, before(12), after(41))).unwrap().0;
    let delete =
        |line: Id| Op::Delete { op: id(EDITOR, 1), elems: ids(0, line.counter(), line.counter() + 1) };
    let line = |axis, after| Op::InsertLine { axis, id: id(EDITOR, 1), grid, after };
    let mut cases = vec![
        (false, delete(rows[1])),
        (false, delete(cols[1])),
        (false, line(Axis::Row, None)),
        (false, line(Axis::Row, Some(rows[1]))),
        (false, line(Axis::Col, None)),
        (false, line(Axis::Col, Some(cols[1]))),
        (false, typed(1, after(103))),
        (true, typed(1, before(12))),
        (true, typed(1, after(41))),
    ];
    let wide = doc
        .apply(&Op::InsertLine { axis: Axis::Col, id: id(OWNER, 9), grid, after: Some(cols[1]) })
        .unwrap()
        .0;
    cases.push((
        true,
        Op::PutRange { id: id(EDITOR, 1), kind: NOTE, start: before(100), end: after(100), data: None },
    ));
    check(&doc, &cases);
    check(&wide, &[(false, Op::Materialise { grid, row: rows[0], col: id(OWNER, 9) })]);
}

#[test]
fn positions_compare_in_reading_order() {
    let (doc, ..) = with_table();
    let order = [
        Anchor::Start(block(1)),
        before(11),
        after(11),
        after(12),
        before(100),
        after(100),
        before(101),
        before(102),
        after(103),
        Anchor::Start(block(4)),
        before(41),
        after(42),
    ];
    let places: Vec<_> = order.iter().map(|anchor| doc.position(anchor).unwrap()).collect();
    for pair in places.windows(2) {
        assert!(pair[0] <= pair[1], "{pair:?}");
    }
    assert_eq!(doc.position(&after(11)), doc.position(&before(12)));
    assert_eq!(doc.position(&Anchor::Start(block(1))), doc.position(&before(11)));
    assert!(doc.position(&after(12)).unwrap() < doc.position(&before(100)).unwrap());
}

#[test]
fn a_lock_across_cells_follows_the_table_row_by_row() {
    let (doc, grid, rows, cols) = with_table();
    let delete =
        |line: Id| Op::Delete { op: id(EDITOR, 1), elems: ids(0, line.counter(), line.counter() + 1) };
    let line = |axis, after| Op::InsertLine { axis, id: id(EDITOR, 1), grid, after };

    let second = doc.apply(&lock(1, before(101), after(101))).unwrap().0;
    check(
        &second,
        &[
            (false, delete(rows[0])),
            (true, delete(rows[1])),
            (true, delete(cols[0])),
            (false, delete(cols[1])),
            (true, typed(1, after(102))),
        ],
    );

    let first_row = doc.apply(&lock(1, before(100), after(101))).unwrap().0;
    check(
        &first_row,
        &[
            (false, typed(1, after(100))),
            (true, typed(1, after(102))),
            (true, typed(1, after(103))),
            (false, line(Axis::Col, Some(cols[0]))),
            (true, line(Axis::Col, Some(cols[1]))),
            (true, line(Axis::Row, Some(rows[0]))),
        ],
    );

    let first_col = doc.apply(&lock(1, before(100), after(102))).unwrap().0;
    check(
        &first_col,
        &[
            (false, typed(1, after(101))),
            (true, typed(1, after(103))),
            (false, line(Axis::Row, Some(rows[0]))),
            (true, line(Axis::Row, Some(rows[1]))),
            (true, line(Axis::Row, None)),
            (false, delete(cols[1])),
        ],
    );
}

#[test]
fn a_move_to_a_place_that_holds_no_nodes_is_refused_whatever_else_is_true_of_it() {
    use ed_model::{Axis, cell_child_id};
    let id = |actor: u64, counter: u64| ed_base::ElemId::new(ed_base::ActorId::new(actor), counter).unwrap();
    let root = id(9, 1);
    let (grid, row, col) = (id(1, 1), id(1, 2), id(1, 3));
    let cells = Shape::Grid { cell: KindId(5), child: KindId(1) };
    let doc = Document::new(root, KindId(0))
        .apply_all(&[
            Op::InsertNode {
                id: id(9, 2),
                kind: KindId(1),
                shape: Shape::Inline,
                pos: NodePos::FirstIn(root),
            },
            Op::InsertNode { id: grid, kind: KindId(4), shape: cells, pos: NodePos::After(id(9, 2)) },
            Op::InsertLine { axis: Axis::Row, id: row, grid, after: None },
            Op::InsertLine { axis: Axis::Col, id: col, grid, after: None },
            Op::Materialise { grid, row, col },
        ])
        .unwrap();
    // The block of text in the table's cell holds no nodes. Moving the table into it would also
    // put the table inside itself, which is no move at all — but it is refused first, as it is
    // once someone else has carried that block out of the table: one who asks for it is told so
    // at once, and is not refused later for what another did meanwhile.
    let child = cell_child_id(grid, row, col);
    let into = [Op::Move { node: grid, pos: NodePos::FirstIn(child) }];
    assert!(doc.apply_all(&into).is_err());
    let out = [Op::Move { node: child, pos: NodePos::After(id(9, 2)) }];
    assert!(doc.apply_all(&out).unwrap().apply_all(&into).is_err());
    // A node moved into itself where the place could hold it is still no move, and no fault.
    let cell = ed_model::cell_id(grid, row, col);
    let itself = [Op::Move { node: grid, pos: NodePos::FirstIn(cell) }];
    let after = doc.apply_all(&itself).unwrap();
    assert_eq!(after.parent_of(grid), Some(root));
}
