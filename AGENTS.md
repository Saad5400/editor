# AGENTS.md

A document editor engine in Rust: a small core that names no node type, with every feature as a
compiled-in plugin crate. General purpose; its first application is CLM, where it replaces a Tiptap editor.

For people: `README.md`, then `docs/getting-started.md` and `docs/api.md` (an application's developer), `docs/plugins.md` (adding a
feature), `docs/development.md` (working on the engine). Keep them true when what they describe changes;
`docs/commands.md` is written by `cargo run -q -p ed-product-clm --example commands`.

## Where the decisions are

- `docs/adr/` — one file per architecture decision. Read `0001` first; `0002` is the plugin layer, `0005` the
  first real plugins and how text reaches a page.
- Evidence behind the decisions: a design study written before the code (not published). File 10 is the core
  specification; file 06 is the crate layout, plugin surface and CI gates.

## Rules

- Run `cargo xtask ci` before every commit. It must pass. Check its own exit code: piping it through `grep` or
  `head` and chaining `&& git commit` commits on a red gate.
- No `unwrap`, `expect`, `panic`, unchecked indexing or unchecked arithmetic outside tests. Lints enforce this.
- No `HashMap`, `HashSet`, clock, thread or float intrinsic in core crates: native and wasm must agree bit for bit.
- A new crate or dependency must be added to `LAYERS` in `tools/xtask/src/main.rs` in the same commit, with an ADR
  if it changes a layer rule.
- Never weaken a gate (lint level, allow-list, snapshot) in the commit that needs it weakened.
- Every invariant needs a test that fails when the invariant is broken. Check it by breaking the code once.
- Core crates are tested against a schema with random names, never against real node names.
- Background runs on copies of the tree must build on the real disk (`CARGO_TARGET_DIR` under `target/bg/`):
  `/tmp` is small.

## Layout

| Path | Crate | Holds |
| --- | --- | --- |
| `crates/base` | `ed-base` | ids, id-range sets, order keys, the content hash, whole-number lengths |
| `crates/model` | `ed-model` | persistent sequence and map, document tree with grids, element index, ranges, operations, transactions, undo records, suggestions, roles and locks, hashes, byte format, restore and redline between versions |
| `crates/display` | `ed-display` | the display list: what one page draws, its digest and its bytes for the shell |
| `crates/pdf` | `ed-pdf` | pages as a PDF file, from their display lists; the only crate that uses `krilla` |
| `plugins/suggest` | `ed-plugin-suggest` | the suggestions told (`ask('suggestions')`, answered ones with `all`), answered (`accept-suggestion`, `reject-suggestion`) and opened again (`reopen-suggestion`); ADR 0038 |
| `plugins/comment` | `ed-plugin-comment` | comments as ranges over text: written, answered, changed, taken away, told (`ask('comments')`), their words coloured on the pages; ADR 0039. Anchors that carry only an application's thread (`add-anchor`, `ask('anchors')`); ADR 0076 |
| `crates/docx` | `ed-docx` | a document's prose (`Registry::prose`) as a Word file; knows no node type; the only crate that uses `flate2` (ADR 0035) |
| `crates/layout` | `ed-layout` | the layout a plugin provides (prepare, fragment), tokens and fragments, the flow that chooses where a page ends, the paginator that keeps pages right after edits, resources (fonts and the like), painting a page into a display list |
| `crates/text` | `ed-text` | fonts by digest, shaping a paragraph into clusters, line breaking, the order a line is seen in, caret place and click, glyph outlines |
| `crates/inline` | `ed-inline` | a node of text laid out in lines: looks and settings as plugins say them, fonts by family, lines on pages, their drawing |
| `crates/api` | `ed-api` | what a plugin sees: names and handles, schema rules, registrar and registry, transaction builder, commands, normalisers, filters, plugin state, commit repair |
| `crates/sync` | `ed-sync` | sequencer: orders transactions into a log, records refusals, attaches state hashes, repairs commits; durable store, checkpoints, saved versions; `Host`, the sequencer of a term an application granted (ADR 0082) |
| `crates/engine` | `ed-engine` | replica: confirmed state, pending transactions, view, echo rule, reset; session: ids, undo and redo, suggestion mode; editor: runs plugin commands; view: an editor with its pages, clicks, caret moves, marks of caret and picked text, what this one view folded away (ADR 0064) |
| `bindings/wasm` | `ed-bind-wasm` | the editor as the browser holds it: a session taking requests as bytes and giving replies, pages, marks, glyph shapes and an outbox as bytes; `export!` wraps it for a product |
| `bindings/cli` | `ed-bind-cli` | `editor-cli`, the program an application runs once a request (ADR 0075): `import|read|print|outsider|run|replace-blocks|save` over snapshots, places on pages, PDF and Word files, the copy handed to outsiders; `--profile` adds an application's own (`clm` with the feature `clm`) |
| `bindings/server` | `ed-bind-server` | the server's rooms: one per document, ordering, storing and handing out everyone's changes; `serve` puts them on WebSocket connections |
| `plugins/paragraph`, `plugins/document`, `plugins/field`, `plugins/clause`, `plugins/rule`, `plugins/quote`, `plugins/heading`, `plugins/image`, `plugins/list`, `plugins/table`, `plugins/marks`, `plugins/editing`, `plugins/languages`, `plugins/note`, `plugins/paste` | `ed-plugin-*` | the real plugins; each depends on `ed-api` only, and on the paragraph plugin where it uses its names |
| `products/clm` | `ed-product-clm` | the one place the set of plugins is named; its tests run the real plugins with real fonts |
| `products/clm/wasm-editor` | `ed-clm-wasm` | the contract editor built for the browser: one line, the only crate that may use `wasm-bindgen` |
| `products/clm/import` | `ed-clm-import` | documents of the old editor (its stored JSON) made into documents of this one, with a report of what was left out |
| `products/clm/export` | `ed-clm-export` | documents of this editor written out in the old editor's JSON, for what of CLM still reads contracts so: the import the other way round |
| `products/clm/migrate` | `ed-clm-migrate` | the program that moves old documents under the server: `ed-clm-migrate <file> <directory>` |
| `products/clm/cli` | `ed-clm-cli` | the contracts' profile of `editor-cli` (`--profile clm`, ADR 0075): the old editor's JSON read and written, fields filled as CLM fills them |
| `products/clm/server` | `ed-clm-server` | the server program for contracts: `ed-clm-server <address> <directory> <secret file | --open> [application's address [fonts [address to tell]]]`; only who shows a pass signed with the secret comes in (ADR 0023); on the second address the application asks and runs commands over HTTP (ADR 0028) and, with a directory of fonts, is handed a contract as a PDF file (ADR 0029) or a Word file (ADR 0035), and is told when contracts change (ADR 0033) |
| `shell` | — | the browser side, plain JavaScript modules: `wire.js` (requests, replies, lists), `editor.js` (pages on canvases, keys, mouse, clipboard), `sync.js` (the link to the server), `peers.js` (writing together with no server: pages talk to each other, one holding the lease the application grants — ADR 0082), `mount.js` (the editor on a page in one call — what an application imports; see `docs/collaboration.md`), `plain.html` (the editor alone), `index.html` (a page to try it on; with `?server=ws://…&doc=name` it shares the document); `shell/pkg` is build output |
| `tools/testkit` | `ed-testkit` | toy plugins whose every name comes from a seed |
| `tools/xtask` | `xtask` | `arch-check`, `ci`, `wasm-test` (every test again inside 32-bit wasm under Node; `tools/wasi/run.mjs`), `web` (build the editor for the browser into `shell/pkg`), `web-test` (drive it in a real browser; `tools/web/test.py`, needs `uv` and the Chromium that the named release of Playwright downloaded: `uv run --with playwright==1.63.0 playwright install chromium`), `pdf-test` (write the contract example as a PDF and read it back with `qpdf`, `pdftotext`, `pdftoppm`; `tools/pdf/test.py`), `docx-test` (write it as a Word file, read it back as zip and XML, open and print it with LibreOffice where that is at hand; `tools/docx/test.py`), `sync-test` (the server and two pages of a real browser writing one document; `tools/web/sync.py`), `peers-test` (pages writing with no server, `shell/peers.js` among faked ones, none speaking or writing as another; `tools/web/peers.mjs`) |
| `integrations/clm` | — | what goes into the CLM repository, ready to copy: PHP for passes and the server's HTTP side (`php/check.php` tries it against a running server), a Vue component over `shell/element.js`, the steps |
| `fixtures/fonts` | — | two openly licensed fonts the text tests and their digest are tied to |
| `site` | — | the docs site: `book.toml` (mdBook over `docs/ar/`, Arabic, at the root), `book-en.toml` (over `docs/`, English, under `en/`), `theme/` (their look), `playground/`, `examples/`; `cargo xtask site` builds it all into `target/site`, `.github/workflows/pages.yml` publishes it |

## Status

`docs/archive/status.md` is the old work log: what was built and which test proves it (no longer updated).
