//! Compare every WASM display list with the native PDF layout of the same snapshot.
//! `compare_pages FONT_DIRECTORY CAPTURE_DIRECTORY`

use std::io::Write;
use std::path::PathBuf;

use ed_api::{Registry, display::encode, model::Document};

fn main() -> Result<(), String> {
    let mut args = std::env::args_os().skip(1);
    let fonts = PathBuf::from(args.next().ok_or("missing font directory")?);
    let dir = PathBuf::from(args.next().ok_or("missing capture directory")?);
    let read = |name: &str| std::fs::read(dir.join(name)).map_err(|error| format!("{name}: {error}"));
    let doc = Document::from_snapshot(&read("snapshot.bin")?).map_err(|why| format!("{why:?}"))?;
    let registry = Registry::build(&ed_clm_cli::product::plugins()).map_err(|why| format!("{why:?}"))?;
    let pages = ed_bind_cli::paginate(&doc, &registry, &ed_bind_cli::fonts(&fonts)?)?;
    let count = pages.pages().len();
    let expected: usize = std::fs::read_to_string(dir.join("count.txt"))
        .map_err(|e| e.to_string())?
        .trim()
        .parse()
        .map_err(|_| "invalid browser page count")?;
    if count != expected || count == 0 {
        return Err(format!("native {count} pages, browser {expected}"));
    }
    let mut failed = Vec::new();
    for index in 0..count {
        let number = index.saturating_add(1);
        let browser = read(&format!("page-{number}.bin"))?;
        let native = encode(&pages.show(index).ok_or("page missing")?);
        if native != browser {
            std::fs::write(dir.join(format!("native-{number}.bin")), &native).map_err(|e| e.to_string())?;
            let at = first_difference(&native, &browser);
            failed.push(format!(
                "page {number} byte {at} (native {}, browser {})",
                native.len(),
                browser.len()
            ));
        }
    }
    if !failed.is_empty() {
        return Err(failed.join(", "));
    }
    writeln!(std::io::stdout(), "{count} pages have identical drawing instructions")
        .map_err(|e| e.to_string())
}

fn first_difference(a: &[u8], b: &[u8]) -> usize {
    a.iter().zip(b).position(|(x, y)| x != y).unwrap_or(a.len().min(b.len()))
}

#[test]
fn detects_changed_and_missing_bytes() {
    assert_eq!(first_difference(b"abc", b"abd"), 2);
    assert_eq!(first_difference(b"abc", b"ab"), 2);
}
