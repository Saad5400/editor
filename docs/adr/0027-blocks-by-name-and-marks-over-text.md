# 0027 — The application reads and rewrites blocks by name and lays marks over their text

Status: accepted, 2026-11-12. Source: the old application's assistant and review notes: it kept, outside the document, notes about blocks it knew by an `id`, showed them as colours over sentences that were never stored (`AiAnalysisMark`, `AiChatSelectionHighlight`: decorations, not marks), and scrolled to a block by its `id`. Blocks keep those names here (`ref`, ADR 0014 decision on names).

## Decisions

1. The paragraph plugin answers `blocks` (ADR 0021): every block of text in reading order with its
   `text` and, where it has one, its name (`ref`); asked with `ref`, that block alone. Each record is
   about the start of its block.
2. A record about a place in the text is told with the `kind` of the block it is in — the binding
   knows the names of kinds, a plugin only its own — and with where it stands: an object's box, or
   for what is no object the box of a caret at that place. So `fields` says each field's block kind
   too, and `blocks` says where each block starts.
3. The application lays colours over stretches of text (`Session::mark`, `view.mark` in the shell):
   by the block's name and where the stretch starts and ends in it. They are held by ids, like a
   selection: they stay on their text while everyone edits, text typed at their edge is not taken in,
   and when their text is erased they are seen no longer. They come in groups the application
   names; showing a group again takes the place of what it showed.
4. Such marks are no part of the document: not stored, not sent, not seen by anyone else, not in
   the PDF. What must be kept — a comment, a lock — is a range of the document, another thing.
5. They lie lowest on the page: under the others' carets and what they picked, and under the user's
   own.
6. `view.revealBlock(ref)` scrolls to a block by its name.
7. The application changes a block by its name (`write-block`): the block's text becomes the text
   said, and no more is written anew than differs. What the two have in common at the start and at
   the end stays as it is — its look, its fields and pictures, the carets of those writing there —
   and the middle is written in the look of what it replaces. So an assistant that hands back a
   whole paragraph with one word changed changes one word: a field in the paragraph is still that
   field, and someone typing at its end is not thrown out. The text may hold an object only where
   the old text keeps it: objects are made by their own commands.
8. `add-block` puts a paragraph after a named block — in the same cell, clause or list as that block
   stands — with words and a name of its own if they are said; `remove-block` takes a named block
   away. Each is one step to undo, and each goes through the seat's policy like any writing.

## Enforced by

| Decision | Enforcing artifact |
| --- | --- |
| 1, 2 | `the_application_reads_the_blocks_by_their_names_and_where_they_stand` in `bindings/wasm/tests/session.rs` |
| 3–5 | `the_application_lays_colours_over_text_that_are_no_part_of_the_document` in the same file |
| 1–3, 6 | four checks in `cargo xtask web-test` |
| 7, 8 | `the_application_rewrites_adds_and_removes_blocks_by_their_names` in `products/clm/tests/pages.rs`; `tools/mutants/rewrite.py` |
| 1–6 | `tools/mutants/marks.py` |

## Not built yet

Blocks of other kinds added by name (a title, a list item, a clause, a table), a look said for the
text written, a block moved, a mark that is told
when it is clicked, marks of other shapes than a colour behind the text (a line under it, a sign in
the margin), going to a block on a page that is not made yet, the names of blocks kept apart when
a block is copied.
