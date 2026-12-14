# 0035 — The document as a Word file

Status: accepted, 2026-11-12. Source: the old editor handed a contract over as a Word file (`.docx`) for whoever goes on writing it outside the application; study 06 §8 lists it beside PDF. ADR 0012 writes pages; a Word file holds no pages, only what the document says.

## Decisions

1. A document is read as prose (`Registry::prose`, the types in `ed-inline`): its blocks of text and
   its tables in reading order, each with the look the plugins give it — the same functions that
   set its lines decide its font, size, colours, alignment, indents, spacing and what keeps it on a
   page — its labels (the numbers of lists and clauses) as the pages show them, the sheet, and what
   stands at the head and the foot of pages. Nothing about lines or pages: Word sets its own.
2. The walk names no node type. A kind laid out in lines of text is a block of text; a kind that
   lays its children one under another is walked through; a plugin whose node is a table says its
   columns, rows and cells (`Registrar::grid`), and one that puts something at the ends of pages says
   what (`Registrar::page_ends`). What says it is not shown is left out.
3. `ed-docx` writes prose as a `.docx` file and knows nothing of documents or plugins: paragraphs,
   runs, tables with merged cells, pictures (PNG, JPEG, GIF and WebP converted to PNG) in their line or
   anchored where they float, a field as its value on its colour, a floating field as a box over
   the page, `{page}` and `{pages}` at the ends of pages as numbers Word counts. The same document
   gives the same bytes.
4. Text is cut into runs where its direction turns, so that Word sets Arabic and Latin words each
   in their own direction and with their own look. The direction is read over the whole block, not
   look by look: letters as they are; digits as the letters before them; signs, spaces and objects
   as what stands on both their sides where the two agree, and as the block where they do not. A
   field in its line counts as the first letter of what it says. The line at the head or the foot
   of pages reads as its own words do and stands at the side of the sheet it was put at.
7. A plugin says which of its nodes are titles and of what level (`Registrar::title`), and where
   text with its properties leads (`Registrar::leads`). A title is written as one of Word's own
   titles of that level — in Word's outline and navigation — still in its own look; text that leads
   somewhere is a link Word follows.
8. What is under review goes over as Word shows it. Prose says, for each stretch, what an open
   suggestion did to it and who suggested it, and where the notes about the text start and end
   (a plugin says its notes with `Registrar::notes`; the comment plugin does). The Word file writes
   what was suggested as tracked changes — its reader accepts or rejects them there — and the
   notes as comments, each line of a note a paragraph, answers as comments on the same words. The
   file asked for as `clean`, the one that is signed, reads as the text reads now, without notes.
6. A row has a cell for every column — a place no cell stands at is an empty one — and a table
   left with no rows or no columns is not written: Word refuses a file that says otherwise.
5. The server hands the application the file where it hands it the PDF (ADR 0029):
   `GET|POST /v1/docs/<doc>/docx`, with `?version=`, pictures sent along and `"clean": true` meaning
   what they mean there. Text that names no font family is said to be in the server's first.

## Enforced by

| Decision | Enforcing artifact |
| --- | --- |
| 1, 2, 7 | `the_document_is_read_as_prose_for_a_file_of_text` in `products/clm/tests/pages.rs` |
| 3, 4, 6, 7, 8 | `crates/docx/tests/file.rs` (12 tests: the zip read back, each part's words) |
| 8 | `prose_says_what_suggestions_did_and_where_comments_stand` in `bindings/wasm/tests/session.rs`; read back once by LibreOffice: a tracked insertion, a tracked deletion, two annotations with their authors |
| 3, 4 | `cargo xtask docx-test`: the contract example's file read with Python's zip and XML readers, then opened and printed by LibreOffice |
| 5 | `a_contract_is_made_into_a_word_file` in `products/clm/server/tests/print.rs`; two checks in `cargo xtask sync-test` |

## Matching page output

The server picks the default complex-script family from the same ordered fonts that
cover Arabic on the page. Word gets fixed line spacing for uniform text of at least
150% leading, including fields emitted as text. Taller runs, pictures, raised text
and tighter lines ordinarily retain a minimum height so the reader can accommodate them.

When the server supplies completed single-column pages, the projection uses the
space before the next explicit break to decide which opening paragraphs can stay
together. An opening picture or rule can stay with the following text without
becoming a host for page artwork. Very short endings can retain the measured
leading of uniform text. Where less than a tenth of the last page is free,
a wrapped paragraph with an enlarged first line can use its measured average
line height if that leaves at least four thirds of the largest run size. On
a full final page, a table cell merged across both axes can otherwise have
its padding counted twice in the minimum row height. These adjustments affect
only the Word projection. They leave manual breaks, the source document and
the PDF unchanged. A different reader or font can still change line breaks.

An inline value can have a different text direction from its paragraph. A
run's direction alone does not keep adjacent Arabic words from exchanging
sides with the value. For a flowing field containing a strong character in
the opposite direction, the writer surrounds the editable value with
first-strong isolate and pop directional isolate (U+2068 and U+2069).
Each formatting mark occupies a separate run. Extractors that concatenate
all Word text nodes will see the marks. Layout and Word share the character
filter that prevents controls inside a value from closing the isolate.
Floating fields already have their own paragraph.

The table plugin supplies its default rule colour, spacing and rule inset with
the grid. The Word writer accounts for the rule inside the cell padding and places
the table's outer gaps on adjacent paragraphs. Only explicit colours travel as
overrides on the clipboard.

## Not built yet

- A levelled number (`2.1.3`) below the top whose levels above Word has not counted in the same
  list is written out as text. Items of every kind are Word's own lists (`Passage::list`,
  `Registrar::lists`), levelled ones since 2026-12-15 (`%1.%2.%3`): Word counts them, a list counts
  on over what stands between its items and starts again where the document's does.
- A suggestion's changes of look, settings and joined blocks as tracked changes (what it wrote and
  would take out are); answers shown under the comment they answer; when each was made.
- A rule's exact place in its line, the gap between two adjacent tables.
- Opened in Word itself: checked here with LibreOffice only.
- Reading a Word file in: see ADR 0046.
