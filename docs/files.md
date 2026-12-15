# Word and PDF

The browser reads Word files and writes HTML and text. PDF and Word **output** is made by the
same engine on the server or by [`editor-cli`](cli.md), from the document's own layout, so the
files show the pages exactly as the editor does.

| | In the browser | Server (HTTP) | `editor-cli` |
| --- | --- | --- | --- |
| Word in | `view.bringWord(file)` | | |
| Word out | | `GET/POST …/docx` | `print docx` |
| PDF out | | `GET/POST …/pdf` | `print pdf` |
| HTML, text out | `view.html()`, `view.text()` | `…/html`, `…/text` | `read --want html,text` |
| snapshot | `view.snapshot()` | `…/snapshot` | input and output of every verb |

## Reading a Word file

```js
const ok = await view.bringWord(input.files[0]);              // insert at the caret
const left = [];
await view.bringWord(file, { sheet: true, left });            // open as a new document
console.log(left);                                            // what the file had that did not come in
```

A `.docx` dropped on a page is read the same way. The file is read in the browser; nothing is
uploaded. It brings text with formatting, headings, lists, tables, links, images, and footnotes
and endnotes (as notes). Tracked changes come in accepted; Word comments are not read yet. With `sheet: true` on an empty document it
also takes the page size and margins, sections, and the headers and footers of each section
(first-page and even-page ones included). A letterhead, watermark or page colour becomes images
behind the text in the header and footer; Word's table of contents becomes the editor's own.
Text is kerned only where the file asks for it, as Word does.
What is not read is listed in [ADR 0046](adr/0046-a-word-file-read-in.md) and
[ADR 0074](adr/0074-word-letterheads-and-contents.md).

Pasting from Word or Google Docs keeps the same things, including styles declared in a
`<style>` sheet.

## Making a PDF or Word file

From your back end, with a stored document on the server:

```bash
curl -H "Authorization: Bearer $PASS" -o doc.pdf  https://editor.internal:8091/v1/docs/contract-7/pdf
curl -H "Authorization: Bearer $PASS" -o doc.docx https://editor.internal:8091/v1/docs/contract-7/docx
```

Or without a server, from a snapshot you keep:

```bash
echo "{\"snapshot\": \"$(base64 -w0 doc.snapshot)\", \"title\": \"Lease\"}" \
  | editor-cli print pdf --fonts ./fonts > doc.pdf
```

Both take the same JSON body (`POST` on the server):

| Field | Meaning |
| --- | --- |
| `pictures` | `{ "<address>": "<base64>" }`: images your app keeps (uploads, signatures), drawn where the document names those addresses. `ask('images')` and `ask('fields')` say which |
| `clean` | the file to sign and keep: no field highlight colours, clauses that were left out removed, open suggestions not applied |
| `as_before` | as the document read before its open suggestions (also for HTML and text) |
| `values` | `{ "<field id>": "<value>" }`: fill fields for this file only; the document is not changed |
| `appendix` | image addresses (sent in `pictures`) added as pages after the last |
| `title`, `author` | the file's metadata; a PDF without a title takes its first heading |
| `cover`, `backdrop` | image addresses: a cover page before the first page, and an image behind every page (a letterhead) |
| `?version=<seq>` | (server) a saved version instead of the current text |

## What the files contain

- **PDF**: text you can select and search (fonts embedded and subset), links, an outline from
  the headings, the title and author, each page at its own size. Every page is drawn from the
  same display list the browser paints ([ADR 0012](adr/0012-pdf.md),
  [ADR 0040](adr/0040-links-and-an-outline-in-the-pdf.md)); a word the font kerns apart is still
  read as one word ([ADR 0083](adr/0083-kerning-as-the-file-says.md)).
- **Word**: paragraphs, headings, lists, tables with merged cells, images, links, sections,
  headers and footers, footnotes, tracked changes (open suggestions) and comments
  ([ADR 0035](adr/0035-the-document-as-a-word-file.md)). Checked by reading it back and by
  opening it in LibreOffice; not yet checked in Microsoft Word. It asks for Word 2010's rules, which
  justify lines as the editor does, so Word opens it in compatibility mode
  ([ADR 0084](adr/0084-where-a-line-s-room-goes-and-the-height-word-is-given.md)).

  In Google Docs, the 45-page test booklet printed 47 pages to the editor's 46 (LibreOffice: 46).
  Mean bad score was 0.173 and ink F 0.835 (LibreOffice: 0.003 and 0.991). Up to page 38 ink F
  is 0.95; there, one justified Arabic line breaks a word earlier and later pages shift. Saved
  back from Google Docs and read again, the file printed 46 pages: bad 0.003, ink F 0.993, no
  words lost. Google drops tab leader dots and the section's right-to-left setting.
- **HTML**: formatting, headings, lists and tables, without a page around it: for e-mail,
  search indexes or a reader.
- **Text**: one block per line, table rows with tabs between cells, fields as their value.

## Same fonts everywhere

The browser, the server and `editor-cli` must be given the **same font files**, or lines break
differently and page breaks move. See [Getting started: fonts](getting-started.md#fonts) and
[Collaboration](collaboration.md#1-run-the-server).

## Where fields are on the pages

To place a signature box or a form field of another system over the PDF, ask where each field
stands, in points, page by page: `GET …/places` on the server or `editor-cli read --want places`.
