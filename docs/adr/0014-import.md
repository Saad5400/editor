# 0014 — Documents of the old editor

Status: accepted, 2026-11-12. Source: the methodology's one move of all documents, once.

## Decisions

1. `ed-clm-import` makes a document of this editor from the JSON the old editor stored a document as.
   It writes plain operations as one actor, the founder, so the same old document always gives the same
   new one, id for id.
2. What this editor has a like of comes over: paragraphs and titles with their alignment, direction and
   indent; bold, italic, underline, strike, colour, size, font, highlight and links; lists, as blocks
   that say their list and depth; tables; pictures; line breaks; quotes as indented blocks.
3. What it has no like of is left out and counted by kind in a report (`Report::left_out`), never
   guessed at; the blocks inside such a node are kept. Today that is tables inside cells, which are written
   as the blocks of their cells, and marks
   this editor does not have.
4. Left and right in the old editor are edges of the page; here a line has a start and an end. An
   alignment is turned by the direction the block says, or else by its first letter that has one.
5. What is made is checked before it is trusted: it keeps the model's own rules and the rules of the
   product's plugins, and it lays out.
6. The sheet the old document said (`pageLayout`: sides and margins in pixels; `dir`) becomes the
   document's sheet (ADR 0011). Left and right margins become the margin where lines start and the one
   where they end, by the side the sheet starts at. A margin may be nothing; a side may not.
7. What an old block said for all its text — a size, a font — is the look of each stretch of its text
   that says no other; the height of its lines, a multiple of what the font asks for, becomes a
   percent of that. The name an old block was known by (`id`), which the application's notes, tasks and
   search index point at, goes over as the block's name (`ref`, of the paragraph plugin: one block's
   only, staying with the first half of a split block, found with `paragraph::find`).
8. No letter is lost to a document that is not built as the old editor's own rules say — and stored
   contracts are not: text stands where blocks should, paragraphs where rows should, rows outside
   tables, tables inside cells. Text that stands loose becomes a paragraph; what stands where a row or
   a cell should becomes a row of one cell or a cell; a row outside a table becomes a table of one
   row; a table inside a cell, which a cell here may not hold, is written as the blocks of its cells
   and counted.
9. A contract that is a PDF (`pdfPage` nodes and nothing else) becomes a block a page: each starts
   a page and holds the page's picture, floating over a whole A4 sheet without margins and named by
   the page's number (`/pdf-page/3`); the program that hosts the editor says where that picture is
   had from (the shell's `resolve`). Its fields float on the page each stood on, at the shares of the
   page the old editor kept, after the picture so that they are drawn over it. A field whose page is
   not there, or that kept no shares, is left out and counted.
10. `cargo run --release -p ed-clm-import --example run -- <file>` runs the import over a file of
   stored documents, one a line, and says for each whether it came over, is sound, keeps the plugins'
   rules, lays out and has every letter it had; and for all of them what was left out and how often.

## Enforced by

| Decision | Enforcing artifact |
| --- | --- |
| 1, 5 | every test goes through `made`, which checks the document and lays it out; `what_is_no_document_is_refused_and_an_empty_one_has_a_block_to_write_in` |
| 2, 4 | `paragraphs_and_titles_come_over_with_their_text_and_looks`, `lists_come_over_as_blocks_that_say_their_list_and_depth`, `tables_and_pictures_come_over` |
| 3 | `what_has_no_like_here_is_left_out_and_counted_and_its_text_is_kept` |
| 6 | `the_sheet_the_old_document_said_comes_over` |
| 7 | `what_a_block_says_for_all_its_text_and_the_name_it_is_known_by_come_over`; `the_name_a_block_is_known_by_stays_with_its_first_half` in `products/clm/tests/pages.rs` |
| 8 | `a_table_that_is_not_built_as_one_keeps_all_its_text` |
| 9 | `a_contract_that_is_pdf_pages_is_a_block_a_page_with_its_fields_on_them` |
| 10 | run by hand; the 244 contract documents of a local CLM database on 2026-11-12: all came over, none unsound, none with a letter missing |

All in `products/clm/import/tests/import.rs`. The samples are written by hand from the old editor's
extensions and from the shapes the run over stored documents turned up.

## Not built yet

Pictures that stand beside the text, the lines and padding of single cells, PDF pages of another
size than A4, the old editor's stored suggestions and versions, the run over the contracts of production, and the way back for a contract that does not
come over whole.
