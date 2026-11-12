//! Makes the files the server makes — a PDF and a Word file — of documents stored as snapshots,
//! without a server: to try the writers on many documents at once.
//!
//! `cargo run --release -p ed-clm-server --example files -- <fonts directory> <snapshot> [<snapshot> …]`
//!
//! Beside each snapshot `name` it writes `name.pdf` and `name.docx`, and says how large each is,
//! or why it could not be made.

#![allow(clippy::print_stdout, reason = "a tool run by hand")]

use std::path::Path;

use ed_api::Registry;
use ed_api::model::Document;
use ed_bind_server::{FileKind, Wanted};

fn main() {
    let mut args = std::env::args().skip(1);
    let Some(fonts) = args.next() else {
        println!("give a directory of fonts, then snapshots");
        return;
    };
    let printer = match ed_clm_server::printer(Path::new(&fonts)) {
        Ok(printer) => printer,
        Err(why) => {
            println!("{why}");
            std::process::exit(2);
        }
    };
    let Ok(registry) = Registry::build(&ed_product_clm::plugins()) else {
        println!("the plugins do not build");
        std::process::exit(2);
    };
    let mut failed = 0usize;
    for path in args {
        let doc = std::fs::read(&path).ok().and_then(|bytes| Document::from_snapshot(&bytes).ok());
        let Some(doc) = doc else {
            println!("FAIL {path}: no snapshot");
            failed = failed.saturating_add(1);
            continue;
        };
        for (kind, ending) in [(FileKind::Pdf, "pdf"), (FileKind::Word, "docx")] {
            let wanted = Wanted { kind, ..Wanted::default() };
            match printer(&doc, &registry, &wanted) {
                Ok(bytes) => {
                    let out = format!("{path}.{ending}");
                    let written = std::fs::write(&out, &bytes).is_ok();
                    println!("ok   {out}: {} bytes, written: {written}", bytes.len());
                }
                Err(why) => {
                    println!("FAIL {path}.{ending}: {why}");
                    failed = failed.saturating_add(1);
                }
            }
        }
    }
    if failed > 0 {
        std::process::exit(1);
    }
}
