# Fields, clauses and languages

Three optional plugins turn the editor into a tool for templates, forms and contracts. Leave them
out with `without: ['field', 'clause']` (or a [profile](customising.md#an-editor-that-offers-less))
if your documents do not need them.

## Fields

A field is a box in the text that someone fills: a name, a date, a choice, a signature.

```js
view.run('insert-field', { id: 'buyer', name: 'Buyer', type: 'text', party: 'buyer', width: 150 * 64, height: 18 * 64 });
view.run('set-field', { id: 'buyer', value: 'Acme Ltd' });
view.ask('fields');                    // every field: id, name, type, value, party, filled, …
view.ask('fields', { waiting: true }); // those still to be filled before signing
```

- **Kinds** (`type`): `text`, `date`, `signature`, `initials`, `stamp`, `attachment`, `choice`,
  `single`, `multi`. Signatures, initials and stamps are filled with an image address; dates
  with `YYYY-MM-DD`; choice fields with one of their `choices` (`|`-separated).
- **`party`** says who fills it. A user whose seat is `party:<name>` can fill that party's fields
  and nothing else, in the browser and on the server ([ADR 0022](adr/0022-parties-fill-their-own-fields.md)).
- **`data`** is yours: the editor stores it and never reads it.
- **Floating**: a field with `x` and `y` floats over the page instead of standing in a line,
  like a signature box in a margin. Users drag fields in and out of lines; the corners resize.
- **Looks**: `tint` and `ink` colour a field (`0xRRGGBBAA`), `set-field-looks` sets its text's
  formatting. A `clean` PDF leaves the colours out ([Word and PDF](files.md)).
- **Settling**: `settle-fields` (by `party`) freezes what a party signed; their seat can no
  longer change it.

In the browser, `view.onField = (field) => …` is called when a field is clicked: open your own
dialog to fill it. `view.onFieldOver`, `view.holdField(id)` and `view.boxOf(field)` let you
place UI beside it. Fields dragged in from a side list are on [Customising](customising.md#things-dragged-in-from-your-ui).

To fill fields for one file only, without changing the document, pass `values` to the PDF
request or to `editor-cli print` ([Word and PDF](files.md#making-a-pdf-or-word-file)).

## Clauses

A clause is a numbered section with a title and a body, optionally taken from a clause
library and optionally something the reader may accept or leave out.

```js
view.run('insert-clause', { id: 'term', numbered: true, optional: true, group: 'termination', variant: 'short' });
view.run('set-clause', { id: 'term', accepted: false });     // left out: struck through
view.ask('clauses');                                         // id, title, text, group, variant, …
view.run('set-clause-wording', { id: 'term', text: 'Either party may end this agreement…' });
view.putClauseWording(html, { id: 'term', variant: 'long' }); // another wording, with formatting
view.clauseHtml('term');                                      // the body as it stands now
```

- Clauses are numbered with the document's headings and lists; `numbered: false` leaves one out.
- A clause that was left out is struck through on the pages and removed from the `clean` file.
- `explanation` holds words for the reader that are not part of the text.
- `view.fold(id)` collapses a clause to its title in this user's view only; `view.fold(id, false)`
  opens it, `view.folded()` lists them, `onChange` hears `foldsChanged`. Files and other users
  always see it whole ([ADR 0064](adr/0064-a-clause-folded-in-one-view.md)). To start optional
  clauses that are not decided yet folded:

  ```js
  for (const clause of view.ask('clauses')) {
      if (clause.optional && clause.accepted === undefined) view.fold(clause.id);
  }
  ```
- `unwrap-clause` makes it plain blocks again; `remove-clause` deletes it with its content.

## Side-by-side languages

The `languages` plugin sets two or three languages in parallel columns, one row per paragraph,
as bilingual contracts are written ([ADR 0067](adr/0067-language-columns.md)).

```js
view.run('split-languages', { languages: 'ar en', divider: true }); // the whole document
view.run('split-languages', { languages: 'ar en', from: 'p1', to: 'p9', pair: true });
const { table } = view.ask('languages')[0]; // one record per cell: table, cell, lang, text, …
view.run('set-row-show', { table, show: 'ar' });   // one language, 'all' stacked, null side by side
view.run('set-languages', { table, languages: 'ar en fr', gap: 'lg', widths: 'even' });
```

`set-row-show` with a `cell` changes one row only.

`pair: true` pairs consecutive runs of different languages and keeps short foreign names with the
main language. Removing a language from `set-languages` deletes its column's text: confirm with
the user first if it is not empty.

## Templates and blanks

- `view.stops([{ ref, from, to }, …])` walks the user through places to fill with Tab, like the
  blanks of a template.
- A block's `ref` (`set-ref`) names it for your application: `view.ask('blocks', { ref })`,
  `view.replaceWith(html, ref)`, `view.revealBlock(ref)`.
- `PUT /v1/docs/<doc>` `{"copy_of": "<template>"}` makes a new document from a template on the
  server.
