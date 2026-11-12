//! A contract made into a PDF file by the server's printer.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code"
)]

use std::path::PathBuf;
use std::sync::Arc;

use ed_api::{Args, Registry};
use ed_bind_server::{Hub, Refusal};
use ed_clm_server::{named, printer};
use ed_model::{AttrValue, Document};
use ed_product_clm::{blank, plugins};

fn fonts() -> PathBuf {
    PathBuf::from(format!("{}/../../../fixtures/fonts", env!("CARGO_MANIFEST_DIR")))
}

fn fresh(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ed-print-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A document with these paragraphs, brought over as the old editor would have stored them.
fn written(paragraphs: &[&str]) -> Document {
    let blocks: Vec<String> = paragraphs
        .iter()
        .map(|text| format!(r#"{{"type":"paragraph","content":[{{"type":"text","text":"{text}"}}]}}"#))
        .collect();
    let old = format!(r#"{{"type":"doc","content":[{}]}}"#, blocks.join(","));
    ed_clm_import::import(&old).unwrap().0
}

#[test]
fn a_font_file_s_name_says_its_family_and_its_weight() {
    let said = |file: &str| named(file);
    assert_eq!(said("amiri.ttf"), Some(("amiri".to_owned(), false, false)));
    assert_eq!(said("Amiri-Regular.ttf"), Some(("amiri".to_owned(), false, false)));
    assert_eq!(said("amiri-bold.otf"), Some(("amiri".to_owned(), true, false)));
    assert_eq!(said("Amiri-Italic.TTF"), Some(("amiri".to_owned(), false, true)));
    assert_eq!(said("amiri-bold-italic.ttf"), Some(("amiri".to_owned(), true, true)));
    assert_eq!(said("amiri-italic-bold.ttf"), Some(("amiri".to_owned(), true, true)));
    for no_font in ["amiri", "amiri.txt", ".ttf", "-bold.ttf", "amiri-heavy.ttf", "notes.md", "amiri.ttf.bak"]
    {
        assert_eq!(said(no_font), None, "{no_font}");
    }
}

#[test]
fn a_contract_is_made_into_a_pdf_file_in_the_fonts_of_a_directory() {
    let print = printer(&fonts()).unwrap();
    let registry = Registry::build(&plugins()).unwrap();
    let none = ed_bind_server::Wanted::default();
    // A short contract.
    let short = print(&written(&["A contract.", "عقد قصير."]), &registry, &none).unwrap();
    assert!(short.starts_with(b"%PDF-"), "{:?}", &short[..8]);
    assert!(short.ends_with(b"%%EOF\n") || short.ends_with(b"%%EOF"), "a whole file");
    // A long one is a longer file; the same document twice is the same file; an empty document is
    // a file too. How many pages each has is counted by `cargo xtask sync-test`, with tools from
    // outside.
    let line = "This paragraph is long enough to take several lines of the page when it is set. ".repeat(6);
    let many: Vec<&str> = (0..40).map(|_| line.as_str()).collect();
    let long_doc = written(&many);
    let long = print(&long_doc, &registry, &none).unwrap();
    assert!(long.len() > short.len(), "{} {}", long.len(), short.len());
    assert_eq!(print(&long_doc, &registry, &none).unwrap(), long);
    assert!(print(&blank().unwrap(), &registry, &none).unwrap().starts_with(b"%PDF-"));
    // A picture the document only names the address of is in the file when the application sends it
    // along, and left out when it does not: the server fetches nothing.
    let pictured = r#"{"type":"doc","content":[{"type":"paragraph","content":[{"type":"image","attrs":{"src":"/files/logo.png","width":120,"height":80}}]}]}"#;
    let with_picture = ed_clm_import::import(pictured).unwrap().0;
    let without = print(&with_picture, &registry, &none).unwrap();
    let logo =
        std::fs::read(format!("{}/../../../fixtures/images/red.png", env!("CARGO_MANIFEST_DIR"))).unwrap();
    let with_file = |address: &str, file: &[u8]| ed_bind_server::Wanted {
        pictures: ed_bind_server::Pictures::from([(address.to_owned(), file.to_vec())]),
        clean: false,
    };
    let sent = with_file("/files/logo.png", &logo);
    let with = print(&with_picture, &registry, &sent).unwrap();
    assert!(with.len() > without.len() + 50, "{} {}", with.len(), without.len());
    let other = with_file("/files/another.png", &logo);
    assert_eq!(print(&with_picture, &registry, &other).unwrap(), without, "a picture for another address");
    // A clean file is without the colours that mark fields: of a document with a field, another
    // file; of one without, the same.
    let fielded = r#"{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"Name: "},{"type":"variable","attrs":{"id":"who","type":"text","name":"Name","value":"Ali"}}]}]}"#;
    let with_field = ed_clm_import::import(fielded).unwrap().0;
    let clean = ed_bind_server::Wanted { clean: true, ..ed_bind_server::Wanted::default() };
    assert_ne!(print(&with_field, &registry, &clean).unwrap(), print(&with_field, &registry, &none).unwrap());
    let plain = written(&["No fields here."]);
    assert_eq!(print(&plain, &registry, &clean).unwrap(), print(&plain, &registry, &none).unwrap());
}

#[test]
fn a_printer_needs_a_directory_with_fonts_in_it() {
    let reason = |dir: &std::path::Path| printer(dir).err().unwrap();
    let missing = std::env::temp_dir().join("ed-print-no-such-directory");
    assert!(reason(&missing).contains("cannot read"));
    let empty = fresh("empty");
    assert!(reason(&empty).contains("no fonts"));
    // Files that are no fonts by their names are passed over; one that is by its name and is not is
    // said.
    std::fs::write(empty.join("notes.txt"), "not a font").unwrap();
    assert!(reason(&empty).contains("no fonts"));
    std::fs::write(empty.join("broken.ttf"), "not a font").unwrap();
    assert!(reason(&empty).contains("is no font"));
    let _ = std::fs::remove_dir_all(&empty);
}

#[test]
fn the_server_hands_the_application_a_document_as_a_file() {
    let dir = fresh("hub");
    let plain = Hub::new(dir.clone(), &plugins(), blank().unwrap()).unwrap();
    assert_eq!(plain.print("deal", &[]), Ok(None), "a server given no printer makes no file");
    drop(plain);
    let hub =
        Hub::new(dir.clone(), &plugins(), blank().unwrap()).unwrap().with_printer(printer(&fonts()).unwrap());
    let file = hub.print("deal", &[]).unwrap().unwrap();
    assert!(file.starts_with(b"%PDF-"));
    // What the application writes from its own side is in the next file.
    let word = |text: &str| AttrValue::Str(Arc::from(text));
    let typed = Args::new().with("text", word("x"));
    assert_eq!(hub.run("deal", &[], "insert-text", &typed), Ok(false), "no caret on this side");
    assert!(matches!(hub.print("../x", &[]), Err(Refusal::Room(_))));
    let _ = std::fs::remove_dir_all(&dir);
}
