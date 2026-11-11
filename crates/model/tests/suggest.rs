//! Suggestions: what accepting, rejecting and reopening do, and that the order of arrival does not matter.
#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::too_many_lines,
    reason = "test code"
)]

use std::sync::Arc;

use ed_base::{ActorId, ElemId, IdRange, IdRangeSet};
use ed_model::{
    Anchor, Body, Document, Fail, KindId, Node, NodePos, Op, Outcome, Proposed, Shape, Side, Status,
    TextProps,
};

type Id = ElemId;

fn id(actor: u64, counter: u64) -> Id {
    Id::new(ActorId::new(actor), counter).unwrap()
}

fn ids(actor: u64, start: u64, end: u64) -> IdRangeSet {
    let mut set = IdRangeSet::new();
    set.insert(IdRange { actor: ActorId::new(actor), start, end });
    set
}

fn after(c: u64) -> Anchor {
    Anchor::Elem(id(0, c), Side::After)
}

/// Two paragraphs, blocks 1 and 2, holding "abc" and "def" as characters 11–13 and 21–23.
fn two() -> Document {
    let root = id(0, 0);
    let mut ops = Vec::new();
    for (n, text) in [(1, "abc"), (2, "def")] {
        let pos = if n == 1 { NodePos::FirstIn(root) } else { NodePos::After(id(0, n - 1)) };
        ops.push(Op::InsertNode { id: id(0, n), kind: KindId(1), shape: Shape::Inline, pos });
        ops.push(Op::InsertText {
            id0: id(0, n * 10 + 1),
            at: Anchor::Start(id(0, n)),
            text: Arc::from(text),
            props: TextProps::Inherit,
        });
    }
    Document::new(root, KindId(0)).apply_all(&ops).unwrap()
}

/// The visible text of each visible paragraph.
fn text(doc: &Document) -> Vec<String> {
    fn walk(node: &Node, out: &mut Vec<String>) {
        if !node.is_live() {
            return;
        }
        match node.body() {
            Body::Blocks(children) => children.iter().for_each(|child| walk(child.node(), out)),
            Body::Inline(runs) => {
                out.push(runs.iter().filter(|run| run.is_live()).map(ed_model::TextRun::text).collect());
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    walk(doc.root(), &mut out);
    out
}

const S: (u64, u64) = (5, 1);

fn open() -> Op {
    Op::OpenSuggestion { id: id(S.0, S.1), data: None }
}

fn under(op: Op) -> Op {
    Op::Suggest { id: id(S.0, S.1), op: Box::new(op) }
}

fn typed(actor: u64, counter: u64, at: Anchor, text: &str) -> Op {
    Op::InsertText { id0: id(actor, counter), at, text: Arc::from(text), props: TextProps::Inherit }
}

fn delete(actor: u64, start: u64, end: u64) -> Op {
    Op::Delete { op: id(9, start), elems: ids(actor, start, end) }
}

fn resolve(accept: bool) -> Op {
    Op::Resolve { op: id(8, 1), id: id(S.0, S.1), accept }
}

fn reopen() -> Op {
    Op::Reopen { op: id(8, 2), id: id(S.0, S.1) }
}

/// The text after `a` then `b`, having checked that `b` then `a` reads the same.
fn either_order(base: &Document, a: &[Op], b: &[Op]) -> Vec<String> {
    let first = base.apply_all(a).unwrap().apply_all(b).unwrap();
    let second = base.apply_all(b).unwrap().apply_all(a).unwrap();
    first.check().unwrap();
    second.check().unwrap();
    assert_eq!(text(&first), text(&second), "{a:?} and {b:?} depend on their order");
    assert_eq!(first.visible_hash(), second.visible_hash());
    text(&first)
}

#[test]
fn a_suggested_edit_is_in_the_text_and_a_suggested_deletion_is_not_done_yet() {
    let doc =
        two().apply_all(&[open(), under(typed(5, 10, after(11), "XY")), under(delete(0, 13, 14))]).unwrap();
    assert_eq!(text(&doc), ["aXYbc", "def"]);
    let found = doc.suggestion(id(S.0, S.1)).unwrap();
    assert_eq!(found.status, Status::Open);
    assert_eq!(found.inserted(), ids(5, 10, 12));
    assert_eq!(found.proposed, [Proposed::Delete(ids(0, 13, 14))]);

    let accepted = doc.apply(&resolve(true)).unwrap().0;
    assert_eq!(text(&accepted), ["aXYb", "def"]);
    let rejected = doc.apply(&resolve(false)).unwrap().0;
    assert_eq!(text(&rejected), ["abc", "def"]);
    for closed in [&accepted, &rejected] {
        assert_eq!(closed.apply(&resolve(true)).unwrap().1, Outcome::NoOp);
        assert_eq!(closed.apply(&resolve(false)).unwrap().1, Outcome::NoOp);
        let again = closed.apply(&reopen()).unwrap().0;
        assert_eq!(text(&again), ["aXYbc", "def"]);
        assert_eq!(again.suggestion(id(S.0, S.1)).unwrap().status, Status::Open);
        assert_eq!(again.visible_hash(), doc.visible_hash());
        assert_eq!(text(&again.apply(&resolve(false)).unwrap().0), ["abc", "def"]);
        assert_eq!(text(&again.apply(&resolve(true)).unwrap().0), ["aXYb", "def"]);
    }
    assert_eq!(doc.apply(&reopen()).unwrap().1, Outcome::NoOp);
}

#[test]
fn a_split_and_a_join_can_be_suggested() {
    let split = Op::Split { at: after(12), new_id: id(5, 20) };
    let join = Op::Merge { op: id(5, 21), right: id(0, 2) };
    let doc = two().apply_all(&[open(), under(split), under(join)]).unwrap();
    assert_eq!(text(&doc), ["ab", "c", "def"]);
    assert_eq!(text(&doc.apply(&resolve(true)).unwrap().0), ["ab", "cdef"]);
    let rejected = doc.apply(&resolve(false)).unwrap().0;
    assert_eq!(text(&rejected), ["abc", "def"]);
    assert_eq!(text(&rejected.apply(&reopen()).unwrap().0), ["ab", "c", "def"]);
    let accepted = doc.apply(&resolve(true)).unwrap().0;
    assert_eq!(text(&accepted.apply(&reopen()).unwrap().0), ["ab", "c", "def"]);
}

#[test]
fn someone_elses_text_inside_a_suggestion_is_not_part_of_it() {
    let base = two().apply_all(&[open(), under(typed(5, 10, after(11), "XY"))]).unwrap();
    let inside = [typed(6, 1, Anchor::Elem(id(5, 10), Side::After), "q")];
    assert_eq!(either_order(&base, &inside, &[resolve(false)]), ["aqbc", "def"]);
    assert_eq!(either_order(&base, &inside, &[resolve(true)]), ["aXqYbc", "def"]);
}

#[test]
fn a_part_that_arrives_after_the_suggestion_was_closed_is_closed_the_same_way() {
    let base =
        two().apply_all(&[open(), under(typed(5, 10, after(11), "X")), under(delete(0, 12, 13))]).unwrap();
    let more_text = [under(typed(5, 11, Anchor::Elem(id(5, 10), Side::After), "Y"))];
    let more_gone = [under(delete(0, 13, 14))];
    let a_split = [under(Op::Split { at: after(22), new_id: id(5, 30) })];
    let a_join = [under(Op::Merge { op: id(5, 31), right: id(0, 2) })];

    assert_eq!(either_order(&base, &more_text, &[resolve(true)]), ["aXYc", "def"]);
    assert_eq!(either_order(&base, &more_text, &[resolve(false)]), ["abc", "def"]);
    assert_eq!(either_order(&base, &more_gone, &[resolve(true)]), ["aX", "def"]);
    assert_eq!(either_order(&base, &more_gone, &[resolve(false)]), ["abc", "def"]);
    assert_eq!(either_order(&base, &a_split, &[resolve(true)]), ["aXc", "de", "f"]);
    assert_eq!(either_order(&base, &a_split, &[resolve(false)]), ["abc", "def"]);
    assert_eq!(either_order(&base, &a_join, &[resolve(true)]), ["aXcdef"]);
    assert_eq!(either_order(&base, &a_join, &[resolve(false)]), ["abc", "def"]);

    let late = base.apply(&resolve(false)).unwrap().0.apply_all(&more_text).unwrap();
    assert_eq!(text(&late.apply(&reopen()).unwrap().0), ["aXYbc", "def"]);
    let late = base.apply(&resolve(true)).unwrap().0.apply_all(&more_gone).unwrap();
    assert_eq!(text(&late.apply(&reopen()).unwrap().0), ["aXbc", "def"]);
}

#[test]
fn text_typed_into_text_proposed_for_deletion_survives_either_way() {
    let base = two().apply_all(&[open(), under(delete(0, 11, 14))]).unwrap();
    let inside = [typed(6, 1, after(12), "q")];
    assert_eq!(either_order(&base, &inside, &[resolve(true)]), ["q", "def"]);
    assert_eq!(either_order(&base, &inside, &[resolve(false)]), ["abqc", "def"]);
}

#[test]
fn two_suggestions_may_propose_deleting_the_same_text() {
    let other = id(6, 1);
    let base = two()
        .apply_all(&[
            open(),
            Op::OpenSuggestion { id: other, data: None },
            under(delete(0, 12, 13)),
            Op::Suggest { id: other, op: Box::new(delete(0, 12, 14)) },
        ])
        .unwrap();
    let close = |id, accept| Op::Resolve {
        op: Id::new(ActorId::new(8), 10 + u64::from(accept)).unwrap(),
        id,
        accept,
    };
    assert_eq!(either_order(&base, &[resolve(true)], &[close(other, false)]), ["ac", "def"]);
    assert_eq!(either_order(&base, &[resolve(false)], &[close(other, true)]), ["a", "def"]);
    assert_eq!(either_order(&base, &[resolve(true)], &[close(other, true)]), ["a", "def"]);
    let both = base.apply_all(&[resolve(true), close(other, true)]).unwrap();
    assert_eq!(text(&both.apply(&reopen()).unwrap().0), ["a", "def"], "the other deletion still stands");
}

#[test]
fn a_proposal_can_be_withdrawn() {
    let base = two()
        .apply_all(&[open(), under(delete(0, 11, 14)), under(Op::Merge { op: id(5, 2), right: id(0, 2) })])
        .unwrap();
    let part = Op::Retract { id: id(S.0, S.1), what: Proposed::Delete(ids(0, 12, 13)) };
    let join = Op::Retract { id: id(S.0, S.1), what: Proposed::Join(id(0, 2)) };
    let kept = base.apply(&part).unwrap().0;
    assert_eq!(text(&kept.apply(&resolve(true)).unwrap().0), ["bdef"]);
    let apart = kept.apply(&join).unwrap().0;
    assert_eq!(text(&apart.apply(&resolve(true)).unwrap().0), ["b", "def"]);
    assert_eq!(apart.apply(&join).unwrap().1, Outcome::NoOp);
    let closed = base.apply(&resolve(false)).unwrap().0;
    assert_eq!(closed.apply(&part).unwrap().1, Outcome::NoOp);
}

#[test]
fn what_cannot_be_suggested_is_refused() {
    let base = two().apply(&open()).unwrap().0;
    let fails = |op: Op| base.apply(&op).map(|(_, outcome)| outcome).unwrap_err();
    assert_eq!(fails(Op::Suggest { id: id(5, 99), op: Box::new(delete(0, 11, 12)) }), Fail::Dependency);
    assert_eq!(fails(under(delete(0, 90, 91))), Fail::Dependency);
    assert_eq!(fails(under(Op::Merge { op: id(5, 2), right: id(0, 77) })), Fail::Dependency);
    assert_eq!(fails(under(under(delete(0, 11, 12)))), Fail::Invalid);
    assert_eq!(fails(under(Op::Restore { op: id(5, 2), elems: ids(0, 11, 12) })), Fail::Invalid);
    assert_eq!(fails(under(resolve(true))), Fail::Invalid);
    assert_eq!(fails(Op::OpenSuggestion { id: id(0, 1), data: None }), Fail::Invalid);
    assert_eq!(fails(Op::Resolve { op: id(8, 1), id: id(5, 99), accept: true }), Fail::Dependency);
    assert_eq!(base.apply(&open()).unwrap().1, Outcome::NoOp);
}

#[test]
fn a_closed_suggestion_goes_at_purge_and_an_open_one_stays() {
    let other = id(6, 1);
    let doc = two()
        .apply_all_at(
            &[open(), under(typed(5, 10, after(11), "X")), Op::OpenSuggestion { id: other, data: None }],
            1,
        )
        .unwrap()
        .apply_at(&resolve(false), 2)
        .unwrap()
        .0;
    let early = doc.purge_before(2).unwrap();
    assert!(early.suggestion(id(S.0, S.1)).is_some());
    let late = doc.purge_before(3).unwrap();
    late.check().unwrap();
    assert!(late.suggestion(id(S.0, S.1)).is_none());
    assert!(late.suggestion(other).is_some());
    assert_eq!(late.visible_hash(), doc.visible_hash());
    assert_eq!(text(&late), ["abc", "def"]);
}
