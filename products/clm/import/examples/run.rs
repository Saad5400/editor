//! Runs the import over stored documents: a file with one old document as JSON on each line. Says how
//! many came over, what was left out and how often, and how many pages they make.
//!
//! `cargo run --release -p ed-clm-import --example run -- contracts.jsonl`

#![allow(clippy::print_stdout, reason = "a tool run by hand")]

use std::collections::BTreeMap;
use std::sync::Arc;

use ed_api::base::Au;
use ed_api::layout::{Geometry, Paginator, Policy};
use ed_clm_import::{import, registry};

/// How many letters the text nodes under an old node hold.
fn letters(node: &serde_json::Value) -> usize {
    let own = node
        .get("text")
        .and_then(serde_json::Value::as_str)
        .filter(|_| node.get("type").and_then(serde_json::Value::as_str) == Some("text"));
    let own = own.map_or(0, |text| text.chars().filter(|c| !c.is_control() || *c == '\t').count());
    let inside = node.get("content").and_then(serde_json::Value::as_array);
    inside.map_or(own, |children| children.iter().map(letters).fold(own, usize::saturating_add))
}

fn main() {
    let Some(path) = std::env::args().nth(1).filter(|name| !name.starts_with("--")) else {
        println!("give a file with one document as JSON on each line");
        return;
    };
    let Ok(lines) = std::fs::read_to_string(&path) else {
        println!("{path} cannot be read");
        std::process::exit(2);
    };
    let Some(registry) = registry() else {
        println!("the plugins do not build");
        std::process::exit(2);
    };
    let (mut made, mut refused, mut unsound, mut lost) = (0usize, 0usize, 0usize, 0usize);
    let (mut blocks, mut fields, mut clauses, mut pages) = (0usize, 0usize, 0usize, 0usize);
    let mut floating = 0usize;
    let mut left_out: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    for (number, line) in lines.lines().enumerate().filter(|(_, line)| !line.trim().is_empty()) {
        let (doc, report) = match import(line) {
            Ok(done) => done,
            Err(why) => {
                println!("line {}: refused, {why:?}", number.saturating_add(1));
                refused = refused.saturating_add(1);
                continue;
            }
        };
        if let Err(why) = doc.check() {
            println!("line {}: not sound, {why:?}", number.saturating_add(1));
            unsound = unsound.saturating_add(1);
            continue;
        }
        // An A4 sheet with margins of an inch; a document that says its own sheet gets that one.
        let inch = Au::points(72);
        let sheet = Geometry {
            width: Au::points(595),
            height: Au::points(842),
            top: inch,
            bottom: inch,
            start: inch,
            end: inch,
            rtl: true,
        };
        // Every letter of the old document is in the new one.
        let old = serde_json::from_str::<serde_json::Value>(line).map_or(0, |old| letters(&old));
        let new: usize = ed_api::text_nodes(&doc)
            .into_iter()
            .filter_map(|node| doc.text(node))
            .map(|text| text.chars().filter(|c| *c != '\n' && *c != '\u{FFFC}').count())
            .sum();
        if new != old {
            println!("line {}: {old} letters before, {new} after", number.saturating_add(1));
            lost = lost.saturating_add(1);
        }
        let broken = registry.schema().problems(&doc);
        if !broken.is_empty() {
            println!(
                "line {}: breaks the rules of the plugins, {:?}",
                number.saturating_add(1),
                broken.first()
            );
            unsound = unsound.saturating_add(1);
            continue;
        }
        let mut paginator = Paginator::new(Arc::clone(registry.layouts()), Policy::default(), sheet);
        paginator.update(&doc);
        if !paginator.run(usize::MAX) || paginator.gave_up() {
            println!("line {}: its pages do not end", number.saturating_add(1));
            unsound = unsound.saturating_add(1);
            continue;
        }
        made = made.saturating_add(1);
        blocks = blocks.saturating_add(report.blocks);
        fields = fields.saturating_add(report.fields);
        clauses = clauses.saturating_add(report.clauses);
        floating = floating.saturating_add(report.floating);
        pages = pages.saturating_add(paginator.pages().len());
        for (what, count) in report.left_out {
            let entry = left_out.entry(what).or_default();
            *entry = (entry.0.saturating_add(count), entry.1.saturating_add(1));
        }
    }
    println!("{made} documents came over, {refused} refused, {unsound} not sound, {lost} with other letters");
    println!(
        "{blocks} blocks, {fields} fields ({floating} that float), {clauses} clauses, {pages} pages (without fonts)"
    );
    println!("left out (times, in how many documents):");
    for (what, (times, docs)) in left_out {
        println!("  {times:>6} {docs:>4}  {what}");
    }
}
