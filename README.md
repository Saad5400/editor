# Editor

A paged document editor for the browser, written in Rust and compiled to WebAssembly.

It lays out **real pages** itself (margins, headers and footers, page numbers, sections) and
draws them on canvases, so the screen, the PDF and the Word file show the same pages. It handles
**Arabic and Latin text** in either direction, **several people writing at once**, tracked
changes, comments and versions. Every feature is a plugin, and the core knows no node type by
name, so you choose what your editor offers and add your own.

**[Docs](https://saad5400.github.io/editor/)** ·
**[Playground](https://saad5400.github.io/editor/playground/)** ·
**[Examples](https://saad5400.github.io/editor/examples.html)**

## Quick start

```bash
cargo install wasm-bindgen-cli --version 0.2.130
cargo xtask web                       # builds the engine into shell/pkg
python3 -m http.server 8000           # then open http://localhost:8000/shell/demo.html
```

On your own page:

```html
<script type="module" src="/shell/element.js"></script>
<ed-editor toolbar menus lang="en" style="height: 100vh"
           fonts='[{"family": "Amiri", "url": "/fonts/Amiri-Regular.ttf"}]'></ed-editor>
<script type="module">
    document.querySelector('ed-editor').addEventListener('ready', ({ detail: { view } }) => {
        view.bring('<h1>Hello</h1><p>Start writing.</p>');
        view.onChange(({ docChanged }) => docChanged && save(view.snapshot()));
    });
</script>
```

No framework and no bundler: the browser side is plain ES modules. It works the same inside
Vue, React, Svelte or plain HTML. [Getting started](docs/getting-started.md) has the details.

## What you get

- Rich text, headings, lists, tables with merged cells, images, footnotes, a table of contents
- Pages: sizes, margins, sections, headers and footers, columns, a reading layout for phones
- Collaboration server with roles, live cursors, suggestions, comments and saved versions
- PDF and Word (`.docx`) files from the server or [`editor-cli`](docs/cli.md); Word files read in the browser
- Optional fields, clauses and side-by-side language columns for forms and contracts
- A ready toolbar, menus, find and replace, ruler and spell checking, all themeable; or your own
  UI on the headless API

## Make it yours

| Without Rust | With Rust |
| --- | --- |
| [toolbar and menu items](docs/customising.md), keys, words, [CSS variables](docs/theming.md), switching features off | [plugins](docs/plugins.md): new nodes, text properties, commands and questions, in your own build |

## Status

Working and well tested (unit and property tests, Chromium, Firefox and WebKit, PDF and Word
files checked with outside tools), but before 1.0: names may change and there is no npm or
crates.io package yet. Its first application is CLM, a contract-management product, which is why
`products/clm` exists and why some optional plugins are about contracts.

## Working on it

`cargo xtask ci` is the gate. See [Development](docs/development.md) for setup and tests,
[Maintenance](docs/maintenance.md) for releases and the docs site, [`docs/adr/`](docs/adr/) for
why things are as they are, and the [Glossary](docs/glossary.md) for the code's own vocabulary.
`AGENTS.md` is the short form for coding agents.

## Licence

MIT OR Apache-2.0, at your option ([LICENSE-MIT](LICENSE-MIT), [LICENSE-APACHE](LICENSE-APACHE)).
The spelling dictionaries and test fonts keep their own licences: [THIRD-PARTY.md](THIRD-PARTY.md).
Contributions are welcome ([CONTRIBUTING.md](CONTRIBUTING.md)); report vulnerabilities privately
([SECURITY.md](SECURITY.md)).
