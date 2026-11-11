//! Rough timing of laying a large document out into pages and keeping the pages right while typing.
//! Informational; not a gate. The text is measured by the toy rule, so shaping real fonts is not in it.
#![allow(
    clippy::disallowed_types,
    clippy::print_stdout,
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    clippy::cast_precision_loss,
    clippy::indexing_slicing,
    reason = "a measurement tool reads the clock and prints"
)]

use std::sync::Arc;
use std::time::Instant;

use ed_api::{Registry, kind_id};
use ed_base::{ActorId, ElemId};
use ed_layout::{Au, Geometry, Paginator, Policy};
use ed_model::{Anchor, Document, NodePos, Op, Shape, Side, TextProps};
use ed_testkit::{Names, plugins};

fn id(actor: u64, counter: u64) -> ElemId {
    ElemId::new(ActorId::new(actor), counter).unwrap()
}

fn main() {
    let paragraphs: u64 = std::env::args().nth(1).and_then(|n| n.parse().ok()).unwrap_or(3000);
    let names = Names::new(1);
    let registry = Registry::build(&plugins(&names)).unwrap();
    let line = "العقد شريعة المتعاقدين and the parties agree to the following terms. ".repeat(3);
    let chars = line.chars().count() as u64;
    let root = id(0, 0);
    let mut doc = Document::new(root, kind_id(&names.root));
    let (mut counter, mut last) = (1, None);
    for _ in 0..paragraphs {
        let node = id(0, counter);
        let pos = last.map_or(NodePos::FirstIn(root), NodePos::After);
        let kind = kind_id(&names.para);
        doc = doc.apply(&Op::InsertNode { id: node, kind, shape: Shape::Inline, pos }).unwrap().0;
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
    // A4 with 72-point margins.
    let sheet = Geometry {
        width: Au::points(595),
        height: Au::points(842),
        top: Au::points(72),
        bottom: Au::points(72),
        start: Au::points(72),
        end: Au::points(72),
        rtl: false,
    };
    let mut pages = Paginator::new(Arc::clone(registry.layouts()), Policy::default(), sheet);
    let started = Instant::now();
    pages.update(&doc);
    pages.run(1);
    let first = started.elapsed();
    pages.run(usize::MAX);
    println!(
        "{paragraphs} paragraphs: first page after {first:?}, all {} pages after {:?}",
        pages.pages().len(),
        started.elapsed()
    );

    // Typing in the middle: most keys change no line count, some add a line.
    let middle = id(0, 1 + (paragraphs / 2) * (1 + chars) + 1 + chars / 2);
    let keys = 400u32;
    let mut at = Anchor::Elem(middle, Side::After);
    let mut times: Vec<u128> = Vec::new();
    let before = pages.stats();
    for key in 0..keys {
        let id0 = id(5, u64::from(key) + 1);
        let op = Op::InsertText { id0, at, text: Arc::from("x"), props: TextProps::Inherit };
        doc = doc.apply(&op).unwrap().0;
        at = Anchor::Elem(id0, Side::After);
        let started = Instant::now();
        pages.update(&doc);
        pages.run(usize::MAX);
        times.push(started.elapsed().as_nanos());
    }
    let after = pages.stats();
    times.sort_unstable();
    println!(
        "a key in the middle, all pages brought up to date: {:.1} µs for the usual key, {:.1} µs on \
         average, {:.1} µs at worst; {:.2} pages laid out per key",
        times[times.len() / 2] as f64 / 1000.0,
        times.iter().sum::<u128>() as f64 / f64::from(keys) / 1000.0,
        times[times.len() - 1] as f64 / 1000.0,
        (after.pages - before.pages) as f64 / f64::from(keys)
    );

    // A new paragraph near the top pushes everything after it down.
    let second = id(0, 1 + (1 + chars));
    let op = Op::InsertNode {
        id: id(6, 1),
        kind: kind_id(&names.para),
        shape: Shape::Inline,
        pos: NodePos::After(second),
    };
    doc = doc.apply(&op).unwrap().0;
    let before = pages.stats();
    let started = Instant::now();
    pages.update(&doc);
    pages.run(2);
    let shown = started.elapsed();
    pages.run(usize::MAX);
    let after = pages.stats();
    println!(
        "a new paragraph near the top: the first two pages after {shown:?}, every page after {:?} \
         ({} pages laid out, {} paragraphs worked out again)",
        started.elapsed(),
        after.pages - before.pages,
        after.prepared - before.prepared
    );
}
