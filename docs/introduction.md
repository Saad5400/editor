# Introduction

**Editor** is a paged document editor for the browser, written in Rust and compiled to
WebAssembly. It lays out real pages itself (margins, page breaks, headers and footers, page
numbers) and draws them on canvases, so what you see on screen is what the PDF and Word files
contain. It handles Arabic and Latin text in either direction, several people writing at once,
suggestions (tracked changes), comments and saved versions.

It is open source under MIT OR Apache-2.0, and general purpose: any application can embed it,
choose which features it offers, and add its own.

[Try the playground](playground/index.html) · [Examples](examples.md) · [Source on GitHub](https://github.com/Saad5400/editor)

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

| You want to | Read |
| --- | --- |
| put the editor on a page | [Getting started](getting-started.md) |
| understand the model | [Concepts](concepts.md) |
| change the toolbar, menus, words or colours | [Customising](customising.md), [Theming](theming.md) |
| add a node, a mark or a command | [Writing a plugin](plugins.md) |
| look up a method | [JavaScript API](api.md), [Commands](commands.md) |
| share documents between users | [Collaboration](collaboration.md) |
| make PDF and Word files | [Word and PDF](files.md), [editor-cli](cli.md) |
| work on the editor itself | [Development](development.md), [Maintenance](maintenance.md) |
| decode a word in the code | [Glossary](glossary.md) |
