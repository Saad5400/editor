//! Rough timing of typing into a large document. Informational; not a gate.
#![allow(
    clippy::disallowed_types,
    clippy::print_stdout,
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    clippy::cast_precision_loss,
    reason = "a measurement tool reads the clock and prints"
)]

use std::sync::Arc;
use std::time::Instant;

use ed_api::{Args, CommitRepair, Registry, Selection};
use ed_base::{ActorId, ElemId};
use ed_engine::{Editor, Ran, Replica, Session};
use ed_model::{AllowAll, Anchor, AttrValue, Document, KindId, NodePos, Op, Shape, Side, TextProps};
use ed_sync::Sequencer;
use ed_testkit::{Names, plugins};

fn id(actor: u64, counter: u64) -> ElemId {
    ElemId::new(ActorId::new(actor), counter).unwrap()
}

fn main() {
    let paragraphs: u64 = std::env::args().nth(1).and_then(|n| n.parse().ok()).unwrap_or(3000);
    let line = "العقد شريعة المتعاقدين and the parties agree to the following terms. ".repeat(3);
    let chars = line.chars().count() as u64;
    let root = id(0, 0);
    let mut doc = Document::new(root, KindId(0));
    let built = Instant::now();
    let mut counter = 1;
    let mut last = None;
    for _ in 0..paragraphs {
        let node = id(0, counter);
        let pos = last.map_or(NodePos::FirstIn(root), NodePos::After);
        doc = doc.apply(&Op::InsertNode { id: node, kind: KindId(1), shape: Shape::Inline, pos }).unwrap().0;
        let text = Op::InsertText {
            id0: id(0, counter + 1),
            at: Anchor::Start(node),
            text: Arc::from(line.as_str()),
            props: TextProps::Inherit,
        };
        doc = doc.apply(&text).unwrap().0;
        counter += 1 + chars;
        last = Some(node);
    }
    println!("{paragraphs} paragraphs, {} characters, built in {:?}", paragraphs * chars, built.elapsed());

    let middle = id(0, 1 + (paragraphs / 2) * (1 + chars) + 1 + chars / 2);
    let mut server = Sequencer::new(doc.clone(), Arc::new(AllowAll));
    let mut session = Session::new(Replica::new(ActorId::new(1), doc.clone(), 0, Arc::new(AllowAll)), 1);
    // The first hash covers the whole document; later ones only what changed. Time it apart.
    let started = Instant::now();
    let _ = doc.state_hash();
    println!("first state hash of the whole document: {:?}", started.elapsed());
    let keys = 2000u32;
    let mut at = Anchor::Elem(middle, Side::After);
    let (mut local, mut commit, mut echo) = (0u128, 0u128, 0u128);
    for _ in 0..keys {
        let id0 = session.fresh(1).unwrap();
        let op = Op::InsertText { id0, at, text: Arc::from("x"), props: TextProps::Inherit };
        let started = Instant::now();
        let txn = session.edit(vec![op]).unwrap();
        local += started.elapsed().as_nanos();
        let started = Instant::now();
        let committed = server.submit(&txn).unwrap();
        commit += started.elapsed().as_nanos();
        let started = Instant::now();
        session.replica_mut().receive(&[committed]).unwrap();
        echo += started.elapsed().as_nanos();
        at = Anchor::Elem(id0, Side::After);
    }
    let per = |total: u128| total as f64 / f64::from(keys) / 1000.0;
    println!(
        "per keystroke: local edit {:.1} µs, server commit {:.1} µs, own echo {:.1} µs",
        per(local),
        per(commit),
        per(echo)
    );

    let started = Instant::now();
    let splits = 200u32;
    for _ in 0..splits {
        let new_id = session.fresh(1).unwrap();
        session.edit(vec![Op::Split { at, new_id }]).unwrap();
        session.undo().unwrap();
    }
    println!(
        "split + undo: {:.1} µs per pair",
        started.elapsed().as_nanos() as f64 / f64::from(splits) / 1000.0
    );
    let started = Instant::now();
    session.replica().view().check().unwrap();
    println!("full invariant check: {:?}", started.elapsed());

    // The same typing as a command through the plugin layer, with the server repairing commits.
    let names = Names::new(1);
    // Without the notes plugin: its toy state recounts the whole document on every change.
    let chosen: Vec<_> = plugins(&names).into_iter().filter(|plugin| plugin.id() != names.notes).collect();
    let registry = Arc::new(Registry::build(&chosen).unwrap());
    let repair = Arc::new(CommitRepair(Arc::clone(&registry)));
    let mut server = Sequencer::new(doc.clone(), Arc::new(AllowAll)).with_repair(ActorId::new(2), 1, repair);
    let replica = Replica::new(ActorId::new(3), doc, 0, Arc::new(AllowAll));
    let mut editor = Editor::new(registry, replica, 1);
    editor.select(Some(Selection::caret(Anchor::Elem(middle, Side::After))));
    let args = Args::new().with("text", AttrValue::Str(Arc::from("x")));
    let (mut local, mut commit, mut echo) = (0u128, 0u128, 0u128);
    for _ in 0..keys {
        let started = Instant::now();
        let Ran::Sent(txn) = editor.run(&names.type_text, &args).unwrap() else {
            return;
        };
        local += started.elapsed().as_nanos();
        let started = Instant::now();
        let committed = server.submit(&txn).unwrap();
        commit += started.elapsed().as_nanos();
        let started = Instant::now();
        editor.receive(&[committed]).unwrap();
        echo += started.elapsed().as_nanos();
    }
    println!(
        "through the plugin layer: command {:.1} µs, server commit with repair {:.1} µs, own echo {:.1} µs",
        per(local),
        per(commit),
        per(echo)
    );
}
