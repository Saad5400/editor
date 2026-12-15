//! `cargo xtask site`: the docs, the playground, the examples and a built editor, as one static folder.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Where the site is built, and where the book's sources are gathered first.
const OUT: &str = "target/site";
const SOURCES: &str = "target/site-src";

/// Build the book and put the editor beside it. Run after `web`.
pub(crate) fn build() -> Result<(), String> {
    let root = std::env::current_dir().map_err(|e| format!("no working directory: {e}"))?;
    let (out, sources) = (root.join(OUT), root.join(SOURCES));
    for dir in [&out, &sources] {
        if dir.exists() {
            fs::remove_dir_all(dir).map_err(|e| format!("cannot empty {}: {e}", dir.display()))?;
        }
    }
    let arabic = sources.join("ar");
    copy_tree(&root.join("docs/ar"), &arabic.join("src"))?;
    book(&root, &arabic, "site/book.toml", &out)?;

    let english = sources.join("en");
    copy_tree(&root.join("docs"), &english.join("src"))?;
    for left_out in ["archive", "ar"] {
        fs::remove_dir_all(english.join("src").join(left_out))
            .map_err(|e| format!("cannot leave out {left_out}: {e}"))?;
    }
    contents(&english.join("src"))?;
    one_level_down(&english.join("src"))?;
    book(&root, &english, "site/book-en.toml", &out.join("en"))?;

    copy_tree(&root.join("site/playground"), &out.join("playground"))?;
    copy_tree(&root.join("site/examples"), &out.join("examples"))?;
    let shell = out.join("shell");
    for entry in listed(&root.join("shell"))? {
        if entry.extension().is_some_and(|ext| ext == "js") {
            copy_file(&entry, &shell)?;
        }
    }
    copy_tree(&root.join("shell/pkg"), &shell.join("pkg"))?;
    copy_tree(&root.join("shell/spell-pkg"), &shell.join("spell-pkg"))?;
    for entry in listed(&root.join("fixtures/fonts"))? {
        if entry.extension().is_some_and(|ext| ext == "ttf" || ext == "txt") {
            copy_file(&entry, &out.join("fonts"))?;
        }
    }
    copy_tree(&root.join("dictionaries"), &out.join("dictionaries"))?;
    for file in ["LICENSE-MIT", "LICENSE-APACHE", "THIRD-PARTY.md"] {
        copy_file(&root.join(file), &out)?;
    }
    fs::write(out.join(".nojekyll"), "").map_err(|e| format!(".nojekyll: {e}"))?;
    shrink(&shell.join("pkg/ed_clm_wasm_bg.wasm"))?;
    shrink(&shell.join("spell-pkg/ed_spell_wasm_bg.wasm"))?;
    println!("site: {} ({} KB)", out.display(), size(&out) / 1024);
    Ok(())
}

/// One book: its sources, the shared theme and its settings, built into `dest`.
fn book(root: &Path, sources: &Path, settings: &str, dest: &Path) -> Result<(), String> {
    copy_tree(&root.join("site/theme"), &sources.join("theme"))?;
    copy_file(&root.join("fixtures/fonts/ReadexPro-Variable.ttf"), &sources.join("src/fonts"))?;
    fs::copy(root.join(settings), sources.join("book.toml")).map_err(|e| format!("{settings}: {e}"))?;
    let (book, dest) = (sources.to_string_lossy().into_owned(), dest.to_string_lossy().into_owned());
    crate::run(&mdbook(), &["build", &book, "--dest-dir", &dest])
}

/// The English book sits under `en/`: its links to the playground and the examples go up one folder.
fn one_level_down(src: &Path) -> Result<(), String> {
    for path in listed(src)? {
        if path.extension().is_none_or(|ext| ext != "md") {
            continue;
        }
        let text = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let mut moved = text;
        for place in ["playground/", "examples/"] {
            for before in ["](", "src=\"", "href=\""] {
                moved = moved.replace(&format!("{before}{place}"), &format!("{before}../{place}"));
            }
        }
        fs::write(&path, moved).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    Ok(())
}

/// The book's contents: `docs/SUMMARY.md`, then every decision record under one page that lists them.
fn contents(src: &Path) -> Result<(), String> {
    let mut summary = fs::read_to_string(src.join("SUMMARY.md")).map_err(|e| format!("SUMMARY.md: {e}"))?;
    let mut index = String::from(
        "# Decision records\n\nEach file records one decision: what was decided, the test that enforces it, \
         and what is not built yet. They are history: read them for why, the guide for how.\n\n",
    );
    summary.push_str("\n# Decisions\n\n- [Decision records](adr/index.md)\n");
    for path in listed(&src.join("adr"))? {
        let Some(name) = path.file_name().and_then(|name| name.to_str()).map(str::to_owned) else {
            continue;
        };
        if path.extension().is_none_or(|ext| ext != "md") || name == "index.md" {
            continue;
        }
        let text = fs::read_to_string(&path).map_err(|e| format!("{name}: {e}"))?;
        let title =
            text.lines().next().unwrap_or_default().trim_start_matches('#').trim().replace(['[', ']'], "");
        summary.extend(["  - [", &title, "](adr/", &name, ")\n"]);
        index.extend(["- [", &title, "](", &name, ")\n"]);
    }
    fs::write(src.join("adr/index.md"), index).map_err(|e| format!("adr/index.md: {e}"))?;
    fs::write(src.join("SUMMARY.md"), summary).map_err(|e| format!("SUMMARY.md: {e}"))
}

/// `wasm-opt -Oz` over a built program, where `wasm-opt` is installed and can read it; else it stays as built.
fn shrink(wasm: &Path) -> Result<(), String> {
    let path = wasm.to_string_lossy().into_owned();
    let smaller = format!("{path}.opt");
    let features = [
        "--enable-bulk-memory",
        "--enable-nontrapping-float-to-int",
        "--enable-sign-ext",
        "--enable-reference-types",
        "--enable-multivalue",
        "--enable-mutable-globals",
    ];
    let mut args = vec!["-Oz", "--strip-debug"];
    args.extend(features);
    args.extend([path.as_str(), "-o", smaller.as_str()]);
    if crate::run("wasm-opt", &args).is_err() {
        println!("site: {path} is left as built: wasm-opt is missing or could not read it");
        return Ok(());
    }
    fs::rename(&smaller, wasm).map_err(|e| format!("cannot replace {path}: {e}"))
}

fn mdbook() -> String {
    let home = std::env::var("HOME").map(|home| format!("{home}/.cargo/bin/mdbook")).unwrap_or_default();
    if Command::new("mdbook").arg("--version").output().is_ok() || !Path::new(&home).exists() {
        "mdbook".to_owned()
    } else {
        home
    }
}

fn listed(dir: &Path) -> Result<Vec<PathBuf>, String> {
    let mut entries: Vec<PathBuf> = fs::read_dir(dir)
        .map_err(|e| format!("cannot read {}: {e}", dir.display()))?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .collect();
    entries.sort();
    Ok(entries)
}

fn copy_file(file: &Path, into: &Path) -> Result<(), String> {
    fs::create_dir_all(into).map_err(|e| format!("cannot make {}: {e}", into.display()))?;
    let name = file.file_name().ok_or_else(|| format!("{} has no name", file.display()))?;
    fs::copy(file, into.join(name)).map(|_| ()).map_err(|e| format!("cannot copy {}: {e}", file.display()))
}

fn copy_tree(from: &Path, to: &Path) -> Result<(), String> {
    fs::create_dir_all(to).map_err(|e| format!("cannot make {}: {e}", to.display()))?;
    for entry in listed(from)? {
        if entry.is_dir() {
            let name = entry.file_name().ok_or_else(|| format!("{} has no name", entry.display()))?;
            copy_tree(&entry, &to.join(name))?;
        } else {
            copy_file(&entry, to)?;
        }
    }
    Ok(())
}

fn size(dir: &Path) -> u64 {
    listed(dir).unwrap_or_default().iter().fold(0_u64, |all, entry| {
        let one = if entry.is_dir() { size(entry) } else { entry.metadata().map_or(0, |data| data.len()) };
        all.saturating_add(one)
    })
}
