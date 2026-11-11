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
   guessed at; the blocks inside such a node are kept. Today that is the contract editor's own nodes
   (variables, clauses), merged cells, the page layout, and marks this editor does not have.
4. Left and right in the old editor are edges of the page; here a line has a start and an end. An
   alignment is turned by the direction the block says, or else by its first letter that has one.
5. What is made is checked before it is trusted: it keeps the model's own rules and the rules of the
   product's plugins, and it lays out.

## Enforced by

| Decision | Enforcing artifact |
| --- | --- |
| 1, 5 | every test goes through `made`, which checks the document and lays it out; `what_is_no_document_is_refused_and_an_empty_one_has_a_block_to_write_in` |
| 2, 4 | `paragraphs_and_titles_come_over_with_their_text_and_looks`, `lists_come_over_as_blocks_that_say_their_list_and_depth`, `tables_and_pictures_come_over` |
| 3 | `what_has_no_like_here_is_left_out_and_counted_and_its_text_is_kept` |

All in `products/clm/import/tests/import.rs`. The samples are written by hand from the old editor's
extensions; no stored contract has been run through it yet.

## Not built yet

Variables and clauses (they need plugins of their own first), pictures that stand beside the text,
merged cells, column widths, the page layout, the old editor's stored suggestions and versions, a run
over every stored contract with a report of what was left out, and the way back for a contract that
does not come over whole.
