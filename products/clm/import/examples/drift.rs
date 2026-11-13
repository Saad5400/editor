//! Measures how far what comes over stands from where the old editor showed it.
//!
//! The old editor's page of a contract, opened in a browser, says where each of its blocks stands
//! (a file a contract: `{ "blocks": [{ "id", "top", "h", … }] }`, `top` in pixels from the top of
//! the first sheet, the sheets one under another). This lays the same document out as it comes
//! over and says, block by block, how far it stands now from where it stood then.
//!
//! `cargo run --release -p ed-clm-import --example drift -- contracts.jsonl pairs.txt <font> [<font> …]`
//!
//! `pairs.txt` holds a line for each contract: the number of its line in the first file, and the
//! file of what the old page said. The first font is what text is set in where it says no family;
//! the others are looked in for letters it lacks. A number after the fonts shows that many blocks
//! of each contract one by one. A font may be given as `Family=file`, so that text that names the
//! family is set in it, and its bold face as `Family/bold=file`.

#![allow(clippy::print_stdout, reason = "a tool run by hand")]

use std::collections::BTreeMap;
use std::sync::Arc;

use ed_api::base::Au;
use ed_api::layout::{Geometry, Paginator, Policy};
use ed_api::model::AttrValue;
use ed_clm_import::{import, registry};
use ed_product_clm::paragraph;

/// A sheet of the old editor, in pixels: A4 at 96 to the inch.
const SHEET: f64 = 1122.52;

fn pixels(length: Au) -> f64 {
    f64::from(length.0) / 64.0 / 0.75
}

/// The fonts named after the two files, in order; a number among them is no font's name.
fn fonts(args: &[String]) -> ed_api::inline::Fonts {
    let mut fonts = ed_api::inline::Fonts::new();
    for (at, said) in args.iter().skip(2).filter(|path| path.parse::<usize>().is_err()).enumerate() {
        // A font may be given with the family the documents know it by: `Tajawal=tajawal.ttf`.
        let (name, path) = match said.split_once('=') {
            Some((name, path)) => (Some(name), path),
            None => (None, said.as_str()),
        };
        let Some(font) = std::fs::read(path).ok().and_then(ed_text::Font::new) else {
            println!("{path} is no font");
            std::process::exit(2);
        };
        // And as the family's bold face: `Tajawal/bold=tajawal-bold.ttf`.
        let (name, bold) = match name.and_then(|name| name.strip_suffix("/bold")) {
            Some(family) => (Some(family), true),
            None => (name, false),
        };
        let family = name.map_or_else(|| format!("font{at}"), str::to_owned);
        fonts.add(&family, bold, false, font);
        if !bold {
            fonts.fall_back_to(&family);
        }
    }
    fonts
}

/// Where each block stood on the old page: by its name, its page, how far down that page and how
/// tall; and how many pages there were.
fn stood(measured: &serde_json::Value) -> (BTreeMap<String, (usize, f64, f64)>, usize) {
    let mut then: BTreeMap<String, (usize, f64, f64)> = BTreeMap::new();
    let mut sheets = 1usize;
    for block in measured.get("blocks").and_then(serde_json::Value::as_array).into_iter().flatten() {
        let said = |name: &str| block.get(name).and_then(serde_json::Value::as_f64);
        let id = block.get("id").and_then(serde_json::Value::as_str);
        let (Some(id), Some(top), Some(tall)) = (id, said("top"), said("h")) else { continue };
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a page number")]
        let page = (top / SHEET).floor().max(0.0) as usize;
        #[allow(clippy::cast_precision_loss, reason = "a page number")]
        let down = top - page as f64 * SHEET;
        sheets = sheets.max(page.saturating_add(1));
        then.entry(id.to_owned()).or_insert((page, down, tall));
    }
    (then, sheets)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let read = |at: usize| args.get(at).and_then(|path| std::fs::read_to_string(path).ok());
    let (Some(lines), Some(pairs)) = (read(0), read(1)) else {
        println!("give the documents, a line each; the pairs of line and measured file; then font files");
        return;
    };
    let lines: Vec<&str> = lines.lines().collect();
    let Some(registry) = registry() else {
        println!("the plugins do not build");
        std::process::exit(2);
    };
    let shown: usize = args.last().and_then(|last| last.parse().ok()).unwrap_or(0);
    let fonts = fonts(&args);
    let fonts = Arc::new(fonts);
    let inch = Au::points(72);
    let sheet = Geometry {
        width: Au::points(595),
        height: Au::points(842),
        top: inch,
        bottom: inch,
        start: inch,
        end: inch,
        rtl: false,
    };
    let mut all: Vec<f64> = Vec::new();
    let (mut same_page, mut other_page) = (0usize, 0usize);
    for pair in pairs.lines() {
        let mut parts = pair.split_whitespace();
        let (Some(number), Some(path)) = (parts.next().and_then(|n| n.parse::<usize>().ok()), parts.next())
        else {
            continue;
        };
        let Some(line) = number.checked_sub(1).and_then(|at| lines.get(at)) else { continue };
        let measured = std::fs::read_to_string(path).ok();
        let measured = measured.and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok());
        let (Some(measured), Ok((doc, _))) = (measured, import(line)) else { continue };
        let (then, sheets) = stood(&measured);
        let policy = Policy::default();
        let mut pages = Paginator::new(Arc::clone(registry.layouts()), policy, sheet);
        pages.set_resources(ed_api::layout::Resources::new().with(Arc::clone(&fonts)));
        pages.update(&doc);
        pages.run(usize::MAX);
        let mut here: Vec<f64> = Vec::new();
        let (mut same, mut other) = (0usize, 0usize);
        let mut told = 0usize;
        for node in ed_api::text_nodes(&doc) {
            let name = doc.node(node).and_then(|found| {
                match found.attr(ed_api::attr_key(&ed_api::Name::new(paragraph::REF))) {
                    Some(AttrValue::Str(name)) => Some(name.to_string()),
                    _ => None,
                }
            });
            let Some((name, (was_on, was_down, was_tall))) =
                name.and_then(|name| then.get(&name).map(|was| (name, *was)))
            else {
                continue;
            };
            let Some((page, rect)) = pages.frame(node) else { continue };
            let (down, tall) = (pixels(rect.y), pixels(rect.height));
            if told < shown {
                told = told.saturating_add(1);
                let text: String = doc.text(node).unwrap_or_default().chars().take(18).collect();
                println!(
                    "  {name:.8} then p{was_on} {was_down:7.1} tall {was_tall:6.1} | now p{page} {down:7.1} tall {tall:6.1} | {text}"
                );
            }
            if page == was_on {
                same = same.saturating_add(1);
                here.push(down - was_down);
            } else {
                other = other.saturating_add(1);
            }
        }
        here.sort_by(|a, b| a.abs().total_cmp(&b.abs()));
        let at =
            |share: usize| here.get(here.len().saturating_mul(share) / 100).copied().unwrap_or(0.0).abs();
        println!(
            "line {number}: {sheets} pages then, {} now; {same} blocks on their page ({other} on another), half within {:.0} pixels, nine in ten within {:.0}",
            pages.pages().len(),
            at(50),
            at(90)
        );
        same_page = same_page.saturating_add(same);
        other_page = other_page.saturating_add(other);
        all.extend(here);
    }
    all.sort_by(|a, b| a.abs().total_cmp(&b.abs()));
    let at = |share: usize| all.get(all.len().saturating_mul(share) / 100).copied().unwrap_or(0.0).abs();
    println!(
        "all: {same_page} blocks on the page they were on, {other_page} on another; of those on their page half within {:.0} pixels of where they stood, nine in ten within {:.0}",
        at(50),
        at(90)
    );
}
