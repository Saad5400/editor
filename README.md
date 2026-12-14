# Editor

A paged document editor for the browser, written in Rust: pages laid out by the engine itself and
drawn on canvases, several people writing one document at a time, Arabic and Latin text in either
direction, and a server that keeps the documents and hands them out as PDF and Word files. It is
open source (MIT OR Apache-2.0) and general purpose: any application can embed it and pick its own
set of plugins. Its first application is CLM, a contract-management product, which is why the
built-in plugins include contract features (fields, clauses) and why `products/clm` exists.

The core names no kind of node. Every feature — paragraphs, titles, lists, tables, pictures,
fields, clauses, suggestions, comments — is a plugin crate compiled in.

> **Where it stands.** The engine, the plugins, the browser shell and the server work and are
> covered by tests. The editor is not finished and nothing in CLM uses it yet.
> [`docs/archive/remaining.md`](docs/archive/remaining.md) is the list of what is not built;
> [`docs/archive/status.md`](docs/archive/status.md) says what is built and which test proves it.
> The Word file has been opened with LibreOffice only, never with Word itself, and touch has been
> tried in a browser's emulation only, never on a telephone.

## Try it

You need Rust (the version in `rust-toolchain.toml` installs itself with `rustup`), the
`wasm32-unknown-unknown` target, and `wasm-bindgen` 0.2.130 (`cargo install wasm-bindgen-cli --version 0.2.130`).

```bash
cargo xtask web                 # builds the editor for the browser into shell/pkg
python3 -m http.server 8000     # from the repository's root
```

Open <http://localhost:8000/shell/demo.html>: the editor as a user meets it — its bar, its menus,
its ruler, looking for words, spelling, suggesting — on a new document.
<http://localhost:8000/shell/index.html> is a page of plain buttons over a document of its own.
`shell/plain.html` is the editor alone, as an application would embed it.

To share a document between browser windows, run the server and point the page at it:

```bash
mkdir -p /tmp/documents
cargo run -p ed-clm-server -- 127.0.0.1:8090 /tmp/documents --open 127.0.0.1:8091 fixtures/fonts
```

then open <http://localhost:8000/shell/index.html?server=ws://127.0.0.1:8090&doc=trial> in two
windows. `--open` lets everyone in without a pass: for trying it only. The second address is where
an application asks and writes over HTTP, for example the document as a file:

```bash
curl -o trial.pdf http://127.0.0.1:8091/v1/docs/trial/pdf
curl -o trial.docx http://127.0.0.1:8091/v1/docs/trial/docx
```

## What is in it

- **Writing**: text with looks (bold, italic, underline, colour, highlight, font, size, code, links),
  titles numbered by their levels, lists of seven kinds, tables with merged cells whose cells are
  picked from corner to corner, pictures with words that say what they show, rules, quotes, page breaks,
  undo and redo, text composed by an input method, typing shortcuts (`1.`, `-`, `#`, `>` and a
  space) and keys for titles, lists and links.
- **Copy and paste**: with looks, titles, lists, tables, links and pictures — from this editor,
  from Word, from a web page — or the words alone. A Word file (`.docx`) dropped on a page is
  read in the same way.
- **Pages**: real pages with margins, heads and feet written in where they stand, page numbers,
  keep-with-next, widows and orphans, a sheet of any size, right-to-left sheets; an outline of the
  titles for a panel beside them.
- **Contracts**: fields (text, dates, signatures, choices) that parties fill, clauses with numbers,
  an explanation, a title that can be hidden, and a body struck out when a clause is left; seats
  that say who may do what (`owner`, `editor`, `suggester`, `commenter`, `reader`,
  `party:<name>`).
- **Together**: one room per document on the server, everyone's carets by name, reconnecting by
  itself, suggestions shown in each maker's colour and accepted or rejected, comments with
  answers, saved versions and what differs from one shown on the pages.
- **Files**: PDF with text that can be searched, links, an outline, a title and an author; Word
  (`.docx`) with tracked changes and comments; the old editor's stored JSON read in.
- **Touch**: tap, hold to pick a word, handles to pick more, a menu to copy and paste, pinch to
  zoom, and on a narrow screen the document laid out to be read.

## The documentation

| If you want to | Read |
| --- | --- |
| put the editor on a page of your application and talk to its server | [`docs/usage.md`](docs/usage.md), then [`docs/hosting.md`](docs/hosting.md) |
| make the bars, lists, grips and tips look like your application: every CSS variable | [`docs/usage.md#the-look`](docs/usage.md#the-look) |
| know every command and question | [`docs/commands.md`](docs/commands.md) |
| add a feature, or build an editor for something other than contracts | [`docs/plugins.md`](docs/plugins.md) |
| work on the engine itself: build, test, the rules of the repository | [`docs/development.md`](docs/development.md) |
| put it into CLM | [`integrations/clm/`](integrations/clm/README.md) |
| know why something is the way it is | [`docs/adr/`](docs/adr/), one decision a file |
| know what is missing | [`docs/archive/remaining.md`](docs/archive/remaining.md) |

`AGENTS.md` is the short form of the repository's rules, written for coding agents.

## The parts

```
crates/     the engine: model, layout, text, the plugin API, sync, PDF and Word writers
plugins/    one crate a feature; each depends on the plugin API only
products/   clm: the one place the set of plugins is named, with its server, its
            browser build and the import of the old editor's documents
bindings/   the engine as the browser holds it (wasm) and as the server holds it (rooms)
shell/      the browser side, plain JavaScript modules: no framework, no build step;
            `element.js` is the editor as an `<ed-editor>` element for any framework
tools/      the repository's own tasks (cargo xtask …) and the checks that run from outside
docs/       decisions, status, guides
```

## Checks

```bash
cargo xtask ci          # format, lints, every test, the wasm build, the dependency rules
cargo xtask web-test    # the editor driven in a real Chromium
cargo xtask webkit-test # the same, as far as it goes, in WebKit — Safari's engine
cargo xtask firefox-test # and in Firefox
cargo xtask sync-test   # the server and two browser pages writing one document
cargo xtask pdf-test    # the PDF read back with qpdf and poppler
cargo xtask docx-test   # the Word file read back, and opened with LibreOffice
```

`docs/development.md` says what each needs.

## Licence

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT license](LICENSE-MIT)
at your option. The spelling dictionaries and test fonts are other people's work under their own
licences: see [`THIRD-PARTY.md`](THIRD-PARTY.md).

Contributions are welcome: [`CONTRIBUTING.md`](CONTRIBUTING.md). Report a vulnerability privately:
[`SECURITY.md`](SECURITY.md).
