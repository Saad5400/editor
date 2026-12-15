# Pages and layout

The engine lays out real pages. This page covers the commands that shape them: page size and
margins, sections, headers and footers, page numbers, columns, footnotes and the table of
contents. Lengths are 1/64 point.

## Size, margins and sections

```js
const A4 = { 'page-width': 595 * 64, 'page-height': 842 * 64 };
view.pageSetup(A4);                                                    // every page
view.pageSetup({ 'margin-top': 36 * 64 }, { apply: 'from' });          // from the caret's page on
view.pageSetup({ 'page-width': 842 * 64, 'page-height': 595 * 64 }, { apply: 'page', page: 1 }); // page 2 only
view.run('insert-section');                                            // new page and section at the caret
view.run('remove-section', { id });                                    // merge it back
```

Settings: `page-width`, `page-height`, `margin-top`, `margin-bottom`, `margin-start`,
`margin-end`, `page-dir` (`rtl` pages start at the right). Common sizes in points: A4 595×842,
Letter 612×792, Legal 612×1008, A3 842×1191, A5 420×595. Landscape is wider than tall.

`apply` is `document` (default), `section` (the section `page` is in), `from` (`page` and after)
or `page` (that page alone). Like Word's sections, a section starts on a new page and says only
what it changes ([ADR 0068](adr/0068-sections-pages-of-other-sizes.md)). `pageSetup` runs
`set-section`, which you can also run yourself.

`view.ask('pages')` tells each page's size, margins, direction, section and page number;
`view.ask('sections')` each section with the settings it sets itself.

## Page numbers

```js
view.pageSetup({ 'page-numbers': 'foot-center', 'page-number-start': 1, 'page-number-digits': 'roman' }, { apply: 'section' });
view.pageSetup({ 'page-number-text': 'Page {page} of {pages}' });
```

Places: `head-start`, `head-center`, `head-end`, `foot-start`, `foot-center`, `foot-end`,
`none`. Digits: `latin`, `arabic` (١٢٣), `roman`, `roman-upper`.

## Headers and footers

Headers and footers are blocks you can write in, with formatting, tables and images
([ADR 0019](adr/0019-heads-and-feet-of-pages.md), [ADR 0077](adr/0077-heads-and-feet-of-sections-and-even-pages.md)).

```js
view.run('add-page-head', { text: 'Every page' });                 // the document's header
view.run('add-page-head', { text: 'Cover', first: true });         // the first page's own
view.run('set-page', { 'even-pages': true });                      // even pages have their own…
view.run('add-page-foot', { text: 'Even {page}', even: true });    // …this footer
view.run('add-page-head', { section: id, text: 'Part two' });      // a section's own
view.run('remove-page-head', { section: id });                     // back to the previous section's
view.run('set-page-head', { section: id, 'skip-first': true });    // none on its first page
```

Without `section`, a command is about the document's own. Each section shows the previous
section's header and footer until it has its own. `ask('ends')` lists them. Word files keep all of
this in both directions.

## Columns

```js
view.run('set-page', { 'page-columns': 2, 'page-column-gap': 18 * 64 }); // up to 4; 1 for one column
```

## Breaks and keeping together

- `set-keep` with `page-break-before`, and the toolbar's `page-break` (Ctrl/⌘+Enter), start a
  block on a new page.
- Headings keep with the next paragraph; two lines of a paragraph stay together at the top and
  bottom of a page (widows and orphans). `set-page` `{ 'page-ends': 'loose' }` turns that off for
  documents that must keep the pagination they had elsewhere.
- Table header rows (`set-table-header`) repeat at the top of every page the table runs onto.

## Footnotes

```js
view.run('insert-note', { text: 'Signed in two copies.' }); // a number at the caret, the words at the end
view.run('set-notes-place', { value: 'foot' });               // at the foot of each page instead
view.ask('notes');                                            // id, number, text, place
```

Word footnotes and endnotes come in as notes.

## Table of contents and outline

`view.contents()` inserts (or refreshes) a table of contents at the caret: one line per heading
with dot leaders and page numbers. `view.ask('titles')` gives the outline (level, text, number,
page, place) for a side panel.

## Cover and letterhead

`mount(host, { cover, backdrop })` shows an image as a page before the first and an image behind
every page, on screen only. The PDF request takes the same as `cover` and `backdrop`
([Word and PDF](files.md)). A Word letterhead comes in as images behind the text in the header.

## On screen

`view.setZoom(z)`, `view.fitWidth()`, `view.fitPage()`, `view.setGaps({ top, between, side })`,
`view.thumbnail(page, canvas, width)` for a page strip, and `view.setReading(true)` for the
one-column reading layout on phones. Switching it, or turning the phone, keeps the picked text and
the paragraph at the top of the window. In the reading layout a floating picture or field stands after
the words of its paragraph; pressed or held, it shows a small picture of its printed page with it marked
(`view.printedPlace`). None of these change the document or its files.
