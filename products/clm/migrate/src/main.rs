//! Moves the documents of the old editor into a directory the new server serves.
//! `ed-clm-migrate <file> <directory> [fonts]`: the file holds one document on each line, the name it is to be
//! kept under, a tab, then the old document as JSON. A line without a tab is kept as `doc-<line>`.
//! A document already stored under its name is left as it is and said so; nothing is ever replaced.
//! With the directory of fonts the server makes files in, what floated over the old pages — a box
//! to sign in, a stamp — is put on the page it stood on by where the blocks stand in those fonts.
#![allow(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "a program that says what it moved and what it did not"
)]

use std::collections::BTreeMap;
use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let (Some(file), Some(dir)) = (args.next(), args.next()) else {
        eprintln!("usage: ed-clm-migrate <file> <directory> [fonts]");
        return ExitCode::FAILURE;
    };
    let lines = match std::fs::read_to_string(&file) {
        Ok(lines) => lines,
        Err(error) => {
            eprintln!("{file}: {error}");
            return ExitCode::FAILURE;
        }
    };
    let fonts = match args.next().map(|fonts| ed_clm_server::fonts(Path::new(&fonts))).transpose() {
        Ok(fonts) => fonts,
        Err(why) => {
            eprintln!("{why}");
            return ExitCode::FAILURE;
        }
    };
    let (mut moved, mut failed) = (0usize, 0usize);
    let mut left_out: BTreeMap<String, usize> = BTreeMap::new();
    for (number, line) in lines.lines().enumerate().filter(|(_, line)| !line.trim().is_empty()) {
        let number = number.saturating_add(1);
        let (name, json) = match line.split_once('\t') {
            Some((name, json)) => (name.trim().to_owned(), json),
            None => (format!("doc-{number}"), line),
        };
        let stored =
            ed_clm_import::import_in(json, fonts.clone()).map_err(|why| format!("{why:?}")).and_then(
                |(document, report)| ed_bind_server::seed(Path::new(&dir), &name, document).map(|()| report),
            );
        match stored {
            Ok(report) => {
                moved = moved.saturating_add(1);
                for (what, count) in report.left_out {
                    let total = left_out.entry(what).or_default();
                    *total = total.saturating_add(count);
                }
            }
            Err(why) => {
                failed = failed.saturating_add(1);
                println!("line {number} ({name}): not moved, {why}");
            }
        }
    }
    println!("{moved} documents moved, {failed} not moved");
    for (what, count) in left_out {
        println!("  left out {count} times: {what}");
    }
    if failed == 0 { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}
