# Concepts

Seven ideas explain almost everything the editor does. Each links to the decision record (ADR)
that settled it, for when you need the detail.

## 1. The document

A document is a tree: a root, blocks under it (paragraphs, headings, tables, …), and text with
inline objects (images, fields) inside blocks.

- **Every element has an id that never changes**, characters included: `(actor, counter)`, where
  the actor is whoever wrote it. That is what lets comments, suggestions and other people's
  edits keep pointing at the right words while the text moves around ([ADR 0001](adr/0001-architecture.md)).
- **Attributes** belong to blocks (`align`, `level`, `list`), **properties** belong to stretches
  of text (`bold`, `size`, `link`). The editor's code calls them `attrs` and `props`; the UI calls
  properties "looks".
- **Ranges** sit over text without changing it: comments and anchors are ranges.
- A block can carry a **ref**, a name your application gives it (`set-ref`), so you can find it
  again: `view.ask('blocks', { ref: 'terms' })`. Every block also has an `id` of its own.

Units: lengths are whole numbers of **1/64 point** (12 pt is `12 * 64`). Colours are
`0xRRGGBBAA`. Offsets in text are UTF-16 code units, as in JavaScript strings.

## 2. Snapshot

`view.snapshot()` gives the whole document as bytes (a `Uint8Array`). It is the document's file
format: store it in your database, pass it back with `mount(host, { snapshot })`, hand it to the
server or to [`editor-cli`](cli.md). It keeps everything: text, ids, comments, open
suggestions, history needed to compare versions.

HTML (`view.html()`) and plain text (`view.text()`) are **exports**. They lose ids, comments
and suggestions. Keep the snapshot as the truth.

## 3. Commands and questions

You never edit the tree directly. You **run commands** and **ask questions**, by name:

```js
view.run('set-heading', { level: 2 });            // → true if it did something
view.can('merge-cells');                          // → would it do anything here, for this user?
view.ask('fields', { waiting: true });            // → [{ id, name, page, x, y, … }, …]
```

- A command acts on the caret or selection unless it names a target (`id`, `ref`).
- A command is all-or-nothing and one undo step. `view.together(() => { … })` makes several
  commands one step.
- Arguments are strings, integers, booleans or `null` (remove a setting). No floats: the result
  must be identical in every browser and on the server.
- Records that describe a place in the document carry `page`, `x`, `y`, `width`, `height`
  (1/64 pt from the page's top-left corner), so a side panel can line up with what it describes.

The same names work over HTTP (`POST /v1/docs/<doc>/run`) and in `editor-cli run`. The full list
is in [Commands](commands.md).

## 4. Plugins and products

Every feature is a **plugin**: a Rust crate that registers node kinds, attributes, properties,
commands, questions, layout and drawing rules through one `Registrar`. Paragraphs, headings,
lists, tables, marks, fields, comments: all plugins. The core knows none of them by name
([ADR 0002](adr/0002-plugin-layer.md)).

A **product** is a list of plugins plus a blank document and an access policy. The browser build,
the server and the CLI are each built from one product. Plugins are compiled in, never loaded at
run time, on purpose: every browser, the server and the CLI must apply exactly the same rules or
their copies of a document would drift apart.

So there are two levels of customisation:

| Without Rust (JavaScript and CSS) | With Rust (your own build) |
| --- | --- |
| toolbar and menu items, keys, words, colours, your own UI on `run`/`ask`/`look` | new node kinds, attributes, text properties, commands, questions, how they look on the page |
| switch features off: `profile`, `without` | a different set of plugins |

See [Customising](customising.md) and [Writing a plugin](plugins.md).

## 5. Layout and pages

The engine lays out real pages: it shapes text (with `harfrust`, a Rust port of HarfBuzz, and the Unicode bidirectional algorithm),
breaks lines, chooses page breaks (keep-with-next, widows and orphans, table header rows
repeated), places headers, footers and footnotes, and produces a **display list** per page: a
list of glyphs, lines, images and boxes. The shell paints each display list on a canvas; the PDF
writer turns the same list into a PDF page ([ADR 0003](adr/0003-layout-and-pages.md),
[ADR 0012](adr/0012-pdf.md)). That is why screen and PDF match.

- **Sheet**: page size and margins, set with `set-page`, or per **section** with
  `view.pageSetup(…)` ([ADR 0068](adr/0068-sections-pages-of-other-sizes.md)).
- **Furniture**: what is drawn on every page outside the text flow: headers, footers, page
  numbers ([ADR 0019](adr/0019-heads-and-feet-of-pages.md)).
- **Reading layout**: on a phone, `reading: 'auto'` shows one column as wide as the screen, with
  no margins, headers or footers. The document and files are unchanged
  ([ADR 0042](adr/0042-a-layout-for-reading-on-a-small-screen.md)).

Long documents are laid out in steps, so the first pages show quickly. `await view.whenComplete()` waits for all of
them before you read positions.

## 6. Users, roles and suggestions

Each user in a shared document holds a **seat** (a role): `owner`, `editor`, `suggester`,
`commenter`, `reader`, or `party:<name>` (fills only the fields of that party). The engine refuses
any change the seat does not allow, in the browser and again on the server
([ADR 0022](adr/0022-parties-fill-their-own-fields.md), [ADR 0030](adr/0030-documents-made-and-taken-away.md)).

**Suggestions** are tracked changes: in suggesting mode, insertions and deletions are recorded
with their author and wait for `accept-suggestion` or `reject-suggestion`
([ADR 0038](adr/0038-suggestions-on-the-pages.md)). **Comments** are ranges with a thread
([ADR 0039](adr/0039-comments.md)).

## 7. Sync

With a server, each document is a **room**. Browsers send transactions; the server's
**sequencer** puts everyone's transactions in one order, checks each against the sender's seat,
stores them, and sends them back out. Each browser applies its own edits at once and replays
them on top of what the server confirmed, so typing never waits for the network. A page that
loses its connection keeps working and sends its edits when it comes back
([ADR 0013](adr/0013-server.md), [ADR 0024](adr/0024-coming-back-after-being-cut-off.md)).

There is no CRDT library: ids make edits independent of position, and one ordering point keeps
everyone identical. Each confirmed state carries a hash, so a drifted copy is detected, not
silently kept.

Access is by **pass**: a short-lived token your application signs with a secret it shares with
the server. See [Collaboration](collaboration.md).
