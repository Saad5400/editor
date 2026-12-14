# Working on the editor

For someone who changes the engine, the plugins or the shell. `AGENTS.md` is the same rules in
short form.

## Setting up

| Tool | For | How |
| --- | --- | --- |
| Rust, the version in `rust-toolchain.toml` | everything | `rustup` installs it on the first `cargo` command |
| `wasm32-unknown-unknown` target | the browser build | listed in `rust-toolchain.toml` |
| `wasm-bindgen` 0.2.130 | `cargo xtask web` | `cargo install wasm-bindgen-cli --version 0.2.130` (the version must be the one pinned in `Cargo.toml`) |
| `wasm32-wasip1` target, Node | `cargo xtask wasm-test` | `rustup target add wasm32-wasip1` |
| `uv`, Chromium for Playwright 1.63.0 | `web-test`, `sync-test` | `uv run --with playwright==1.63.0 playwright install chromium` |
| `qpdf`, poppler (`pdftotext`, `pdftoppm`, `pdfinfo`) | `pdf-test`, `sync-test` | your package manager |
| LibreOffice | the last part of `docx-test` | optional: without it the Word file is read back but not opened |
| `mdbook`, `wasm-opt` (binaryen) | `cargo xtask site` | `cargo install mdbook --locked`; `wasm-opt` is optional |

The release of Playwright is named in `tools/xtask/src/main.rs` because each release drives only
the Chromium it downloaded itself.

## The checks

```bash
cargo xtask ci
```

is the gate: formatting, Clippy with warnings as errors, every test, the build for wasm, and the
dependency rules. It must pass before a commit. Check its own exit code — piping it through `head`
and chaining `&& git commit` commits on a red gate.

| Command | What it proves | Time |
| --- | --- | --- |
| `cargo xtask ci` | the above | minutes |
| `cargo xtask all` | the gate, then `pdf-test`, `docx-test`, the three browsers and `sync-test`, stopping at the first that fails: what a change is held against before it is called done | a quarter of an hour |
| `cargo xtask web` | builds `shell/pkg`; run it before looking at anything in a browser | under a minute |
| `cargo xtask web-test` | the built editor driven in Chromium: typing, clicks, keys, touch, what is drawn | a minute |
| `cargo xtask firefox-test` | the same checks in Firefox, without composing and fingers (needs `playwright install firefox`) | a minute |
| `cargo xtask webkit-test` | the same checks in WebKit, Safari's engine, without composing and fingers (needs `playwright install webkit`) | a minute |
| `cargo xtask monkey-test` | a user who does anything at random — keys, clicks, drags, the bar's buttons, commands, pasted HTML — in the three browsers from three seeds each: nothing thrown, what was made opens again the same, and undone step by step is the empty document (`tools/web/monkey.py <browser> <seed> <steps>` for one run; a failure prints the seed and its last steps) | minutes |
| `cargo xtask sync-test` | the server, two pages, the application's HTTP side, files | two minutes |
| `cargo xtask wasm-test` | every test again inside 32-bit wasm, the kind of machine a browser is | minutes |
| `cargo xtask pdf-test`, `docx-test` | the files, read back with tools from outside | seconds |
| `cargo xtask site` | the docs site, playground and examples with a built editor, into `target/site` ([Maintenance](maintenance.md#the-docs-site)) | a minute after `web` |

`ED_CASES=24 cargo test …` sets how many cases the random tests try — fewer while you work, many
more for a long soak; without it each test tries its usual number.

### Many documents at once

Three tools run by hand try the editor on documents it has not seen. None is part of the gate:
they need files that are not in the repository.

| Tool | What it does |
| --- | --- |
| `uv run --with playwright==… python3 tools/web/corpus.py <directory> [table.json]` | opens every `.docx` of a directory in the built editor and says of each whether it was read and laid out, how many blocks, pages, tables and pictures it made, how long it took, and how many of the words LibreOffice reads in it came over; with `ED_SNAPSHOTS=<directory>` it stores each document as the editor stores one |
| `editor-cli --profile clm print pdf --fonts <fonts> < request.json` (`cargo build --release -p ed-bind-cli --features clm`) | makes the PDF (or with `docx` the Word file) CLM would make of a stored document; the request is `{"snapshot": "<base64>"}` |
| `cargo run --release -p ed-clm-import --example run -- <file>` and `--example drift -- …` | runs the old editor's stored documents through the import; `drift` measures where each block stands against where the old editor's page showed it (ADR 0049) |

On 2026-11-12, over 69 contracts gathered from public sources (41 Arabic, 4 in two languages, 24
English; from one page to 840): all read and laid out without a fault, all 69 PDFs sound, all 69
Word files opened by LibreOffice.

## Where things are

```
crates/        the engine: model, layout, text, the plugin API, sync, PDF and Word writers
plugins/       one crate per feature; each depends on the plugin API only
products/clm/  the default product: its plugin list, roles, server, browser build, CLM's import
bindings/      the engine for the browser (wasm), the server's rooms, and editor-cli
shell/         the browser side: plain JavaScript modules, no build step
site/          the docs site's book.toml, playground and examples
tools/         cargo xtask, browser and file checks, mutation lists
docs/          this guide, ADRs (docs/adr), the archive of old work logs
fixtures/      openly licensed fonts and images the tests use
dictionaries/  Hunspell dictionaries for spell checking, with their licences
```

`AGENTS.md` has the table of crates. The short version:

- `crates/model` is the document: a tree whose every character and node has an id that never
  changes, operations addressed by those ids (so edits made at once by different people still apply once the server has ordered them),
  suggestions, ranges, versions.
- `crates/layout`, `crates/text`, `crates/inline` turn it into pages: shaping, line breaking in
  both directions, where a page ends, what a page draws.
- `crates/api` is what plugins see. `crates/engine` runs their commands for one user: selection,
  undo, the view with its pages.
- `crates/sync` and `bindings/server` put everyone's changes in one order and keep them;
  `bindings/wasm` is the engine as the browser holds it: requests in as bytes, replies out.
- `crates/pdf` and `crates/docx` write files and know nothing of documents: one is handed what
  pages draw, the other the document's prose.

A change usually touches one layer. If it wants to reach across two, read the ADR that drew the
line first (`docs/adr/0001` for the layers, `0002` for the plugin API).

## The rules, and why

- **No panics outside tests.** No `unwrap`, `expect`, `panic!`, indexing or unchecked arithmetic:
  the engine runs in every user's browser and on the server, on documents other programs wrote.
  The lints enforce it; use `get`, `saturating_*`, `checked_*`, and return what went wrong.
- **The same answer everywhere.** Core crates use no `HashMap`/`HashSet`, clock, thread or float
  intrinsic: the browser and the server must agree bit for bit, or two users' documents diverge.
- **Dependencies are listed.** A new crate or dependency is added to `LAYERS` in
  `tools/xtask/src/main.rs` in the same commit, exact versions pinned. A plugin may not depend on
  the model directly, a file writer may not depend on plugins, and so on; `arch-check` refuses it.
- **Never weaken a gate in the commit that needs it weakened.** If a lint is wrong, say so in a
  commit of its own.
- **Every claim has a test that fails when the claim is broken.** The repository checks this with
  planted bugs: `tools/mutants/<part>.py` is a list of small wrong changes to one part, and
  `python3 tools/mutants/run.py tools/mutants/<part>.py` (on a copy of the tree, `MUT_ROOT=…`)
  plants each in turn and reports which the tests caught. A survivor means a test is missing, or
  the code is doing nothing. Add to the list when you add a part.
- **Decisions are written down.** `docs/adr/NNNN-….md`: what was decided, the test that enforces
  each decision, and what is not built yet. The old backlog and work log are kept in
  `docs/archive/` and no longer updated.

## Writing a test

- For anything a user can see or do: `products/clm/tests/pages.rs`. `World::new(sheet(260, 2000))`
  gives a document, an editor and pages with real fonts; `world.write(&[…])`, `world.caret(block,
  offset)`, `world.pick(…)`, `world.run(command, &args)`, `world.settle()` (finish the pages and
  check them against a layout from nothing). Tests are named as sentences and read as stories.
- For what crosses the bridge to the browser: `bindings/wasm/tests/session.rs` sends the same
  bytes the shell sends.
- For the server: `bindings/server/tests/rooms.rs`.
- For the browser itself: `tools/web/test.py` and `tools/web/sync.py` (Playwright).
- Core crates are tested against a schema whose names come from a random seed
  (`tools/testkit`), never against real node names: the core must not know them.

## Trying a change by hand

```bash
cargo xtask web && python3 -m http.server 8000
```

then <http://localhost:8000/shell/index.html>. In the browser's console `window.editor` is the
view and `window.wire` the request builder: `editor.run('toggle-bold')`, `editor.ask('fields')`.

To look at a stored contract of the old editor as this editor lays it out:

```bash
cargo run --release -p ed-clm-import --example run -- contracts.jsonl 12 out.pdf    # or out.docx
```

with one old document as JSON a line in the file; the number is the line to write out.

## Commits

One thing a commit, its message a sentence saying what is now true. Run the gate first. Background
runs on copies of the tree must build on the real disk (`CARGO_TARGET_DIR` under `target/bg/`).

## Comparing native pages with a browser capture

Build the optional diagnostic with `cargo build --release -p ed-bind-cli --features clm --example compare_pages`.
Run `target/release/examples/compare_pages FONT_DIRECTORY CAPTURE_DIRECTORY`.
Use the same server revision and fonts that produced the capture. Keep test snapshots private.

The directory holds `snapshot.bin` from the room, `count.txt` with the decimal page count and
`page-1.bin` through `page-N.bin` with the raw bytes returned by the browser engine's
zero-based `page(index)`. Compare an unmodified document with no local folds. The tool uses
the PDF printer's paginator and compares the encoded drawing instructions byte for byte.
On mismatch it saves the native bytes and reports the page and first differing byte. This
checks layout before export-only cleaning and packaging. Compare the finished PDF separately.
