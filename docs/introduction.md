# Introduction

<div class="hero">
<span class="eyebrow"><b>Open source</b> · Rust and WebAssembly · MIT or Apache-2.0</span>
<h1>A document editor with <span class="accent">real pages</span>, in the browser</h1>
<p class="lead">It lays out pages itself, with margins, headers, footers and page numbers, so what you see on screen is what the PDF and Word files contain. Arabic and Latin in either direction, and several people writing at once.</p>
<div class="actions">
<a class="btn primary" href="getting-started.html">Get started</a>
<a class="btn" href="playground/index.html">Try the playground</a>
<a class="btn" href="https://github.com/Saad5400/editor">Source on GitHub</a>
</div>
</div>

<div class="demo">
<div class="demo-bar"><i></i><i></i><i></i><span>examples/toolbar-item.html</span></div>
<iframe src="examples/toolbar-item.html" title="A live editor" loading="lazy"></iframe>
</div>

<div class="features">
<div class="feature"><div class="icon">▤</div><h3>Pages as printed</h3><p>Page size, margins, sections, headers and footers, page numbers and columns, on screen exactly as in the file.</p></div>
<div class="feature"><div class="icon">ع</div><h3>Arabic first</h3><p>Arabic and Latin text in either direction, right-to-left pages, and spell checking for both.</p></div>
<div class="feature"><div class="icon">⇄</div><h3>Writing together</h3><p>One room per document on the server, live cursors, suggestions, comments and saved versions.</p></div>
<div class="feature"><div class="icon">⎙</div><h3>PDF and Word</h3><p>PDF with searchable text, links and an outline; Word (.docx) in and out, with tracked changes and comments.</p></div>
<div class="feature"><div class="icon">✎</div><h3>Fields and clauses</h3><p>Optional plugins for contracts: fields that parties fill and sign, numbered clauses, language columns.</p></div>
<div class="feature"><div class="icon">⚙</div><h3>Every feature a plugin</h3><p>The core names no node type. Choose what your editor offers, and add your own as a Rust plugin.</p></div>
</div>

It is open source under MIT OR Apache-2.0, and general purpose: any application can embed it,
choose which features it offers, and add its own.

## When to use it

Use it when the page matters: contracts, legal and official documents, letters, reports, forms
that people fill and sign. Typical hosts are a contract-management system, a legal research or
case-management tool, or any product that must produce the same document as PDF, Word and HTML.

It is probably not what you want for a chat box or a short comment field with no pages. It can do
that (see [profiles](customising.md#an-editor-that-offers-less)), but a plain `contenteditable`
editor is lighter.

## What it does

- **Writing**: bold, italic, underline, colour, highlight, fonts, sizes, links, code, headings
  with numbering, seven kinds of lists, checklists, tables with merged cells, images, quotes,
  horizontal rules, footnotes, a table of contents, undo and redo, Markdown-style shortcuts.
- **Pages**: page size and margins, sections with their own size and orientation, headers and
  footers (first-page and even-page variants), page numbers, columns, keep-with-next, widows and
  orphans, right-to-left pages, and a single-column reading layout for phones.
- **Together**: one shared room per document on a server, live cursors, reconnects by itself,
  suggestions accepted or rejected, comments with replies, saved versions and visual diffs.
- **Files**: PDF with searchable text, links and an outline; Word (`.docx`) in and out, with
  tracked changes and comments; HTML and plain text.
- **Forms and contracts** (optional plugins): fields that parties fill and sign, numbered
  clauses, side-by-side language columns.
- **UI**: a ready toolbar, menus (`/` menu, right-click, table grips), find and replace, a ruler,
  spell checking for Arabic and English, touch support. All optional, all themeable with CSS
  variables. Or build your own UI on the headless API.

## How it is put together

```
 your application (toolbar, panels, saving)        ← you write this, in any framework
        │  view.run('toggle-bold') · view.ask('fields') · events
 shell/   plain JavaScript modules, no build step   ← draws pages, handles keys, mouse, touch
        │  bytes
 engine   one WebAssembly file                      ← the document, layout, every rule
        │
 plugins  Rust crates, compiled in                  ← paragraphs, tables, fields, …
```

- The **engine** holds the document and decides everything: what a key does, where the caret
  goes, what each page draws. The text is not in the DOM.
- Every feature is a **plugin**. The core knows no node type by name; even paragraphs are a
  plugin. A **product** is the list of plugins one editor is built with.
- The **shell** (`shell/*.js`) draws what the engine says and forwards input. It has no
  dependencies and needs no bundler.
- The same engine runs on the **server** (shared rooms, PDF and Word files) and in a
  command-line program, [`editor-cli`](cli.md), so the browser, the server and your back end
  always agree on layout.

## Status

The engine, the plugins, the shell, the server and the CLI work and are covered by tests (unit,
property, browser tests in Chromium, Firefox and WebKit, and file checks with outside tools).
It has not reached 1.0: names may still change, and there is no npm or crates.io package yet.
Word files have been checked with LibreOffice, not yet with Microsoft Word itself.

Its first user is CLM, a contract-management product. That is why some plugins are about
contracts and why the default build lives in `products/clm`. Nothing in the core depends on it.

## Where to go next

<div class="paths">
<a href="getting-started.html"><b>Put the editor on a page</b><small>Getting started</small></a>
<a href="concepts.html"><b>Understand the model</b><small>Concepts</small></a>
<a href="customising.html"><b>Change the toolbar, words or colours</b><small>Customising, Theming</small></a>
<a href="plugins.html"><b>Add a node, a mark or a command</b><small>Writing a plugin</small></a>
<a href="api.html"><b>Look up a method</b><small>JavaScript API, Commands</small></a>
<a href="collaboration.html"><b>Share documents between users</b><small>Collaboration</small></a>
<a href="files.html"><b>Make PDF and Word files</b><small>Word and PDF, editor-cli</small></a>
<a href="development.html"><b>Work on the editor itself</b><small>Development, Maintenance</small></a>
<a href="glossary.html"><b>Decode a word in the code</b><small>Glossary</small></a>
</div>
