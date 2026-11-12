# 0019 — Blocks at the head and the foot of every page

Status: accepted, 2026-11-12. Source: the run of the import over stored contracts (ADR 0014, decision 10): 58 of 244 documents came from Word with a head and a foot for every page — paragraphs, a table
without lines, a logo and coloured bars. ADR 0011 (lines on every page) drew one line of text only.

## Decisions

1. The blocks at the head of every page, and those at its foot, are a child of the document that holds
   blocks (`page-head`, `page-foot`, of the document plugin) and says that it is not shown (ADR 0018,
   decision 3). So they are in the model like any blocks — written by operations, merged between
   people, undone — but no part of the document's flow or of its text: a flow leaves a child out that
   says it is not shown (the layout is told the attribute's name, not what it is for), and no caret
   goes in.
2. They are laid out when a page is drawn, as wide as the page's text, by the same layouts as any
   block (`Sheet::lay`), and drawn from a set distance from the sheet's top or bottom (`edge` on the
   holder, thirty-six points if it says nothing), after the page's own content.
3. Their text may ask for the page's number and the number of pages (`{page}`, `{pages}`): text laid
   out for one page is handed the two numbers (`PageNumbers`, a thing layouts read, as fonts are). In
   the document's own text the same words are words.
4. The text of a page starts no higher than six points under the head and ends no lower than six
   points above the foot: what stands on every page says how much room it needs (`Registrar::room`),
   and the sheet the pages are made on has margins at least that large, as long as that leaves the
   text a third of the sheet.
5. A picture may float, as a field may (ADR 0015, decision 8): `image-x`, `image-y`. A picture may be
   carried in the document itself (`data:`, of a kind that is only a picture: PNG, JPEG, GIF, WebP; no
   drawing, which can hold more than a picture), and a picture that is one colour is written as that
   colour (`fill:` and eight digits) and drawn as a box, with nothing to fetch.
6. What a fragment draws from the edge where lines start — the lines and colours of a table — is
   turned round in the fragment's box on a sheet that starts at the right, as its children are
   (`Payload::laid_from_start`). Before this, a table with columns of different widths had its lines
   on the wrong side there.
7. A line break, a tab and a mark that only steers the text draw nothing, whatever glyph a font has
   for them. Before this, a block holding only a line break drew the font's empty box.
8. The import (ADR 0014) makes these of Word's head and foot (`wordPageHeader`, `wordPageFooter`):
   the old blocks, the distance, `{{PAGE}}` and `{{NUMPAGES}}` written the way this editor asks, a
   table whose every cell says it has no lines as a table without lines, and each picture floating
   from the paragraph Word tied it to. A drawing of one box of one colour, as Word's lines and bars
   arrive, becomes that colour; any other drawing is left out and counted.

Added 2026-11-12 — written in where they stand. The blocks at the head and the foot are no longer
only drawn on every page: they stand there as parts of the document (`Registrar::stands`,
`Page::stood`), so their text is clicked, written in, picked and undone like any other.

- A click inside the head or the foot puts the caret there; a click anywhere else is in the page's
  text, however near the head it falls. A caret going up and down, to the start and to the end,
  stays within the part it is in, and so does what is picked.
- The caret is shown on the page the user clicked, not on the first: what stands on every page has
  a place on each. That page is made before the caret is looked for.
- When the head or the foot changes and the flow does not, they are laid again on the pages that are
  kept; a head that grew takes more room and the text gives way.

- Added 2026-11-12. The blocks at the head, and those at the foot, say whether the first page
  shows them (`skip-first`; `set-page-head`, `set-page-foot`, which also set how far they stand from
  the sheet's edge). A first page that does not show them keeps their room, so that no page's text
  moves; the Word file makes that page a title's page. Enforced by
  `the_head_of_pages_is_left_off_the_first_page_where_it_says_so` in `products/clm/tests/pages.rs`
  and `what_stands_at_the_ends_of_pages_is_in_parts_of_its_own` in `crates/docx/tests/file.rs`.

## Enforced by

| Decision | Enforcing artifact |
| --- | --- |
| 1, 2 | `blocks_at_the_head_and_the_foot_of_every_page_are_no_part_of_the_text`, `the_blocks_at_the_head_of_pages_are_taken_away_and_say_they_are_not_shown` |
| 3, 4 | `the_text_of_a_page_starts_under_a_tall_head_and_the_foot_says_the_page_s_number` |
| 5 | `a_picture_may_float_and_may_be_one_colour`, `a_picture_is_fetched_only_from_where_one_can_be_and_has_a_size_that_makes_sense` |
| 6 | `on_a_sheet_that_starts_at_the_right_a_table_s_lines_stand_where_its_cells_do` |
| 7 | `an_empty_paragraph_has_one_line_and_a_final_line_break_adds_one` |
| 8 | `what_word_set_at_the_head_and_foot_of_pages_comes_over_outside_the_text` in `products/clm/import/tests/import.rs`; a stored contract written as a PDF and looked at (`--example run -- <file> <line> <out.pdf>`) |

All in `products/clm/tests/pages.rs` unless said.
| written in place | `the_head_of_the_pages_is_written_in_where_it_stands` in `bindings/wasm/tests/session.rs`; one check in `cargo xtask web-test` |

## Not built yet

Other heads on even pages, sections with heads of their own (Word's `wordSections`; the stored
contracts have one section each), the room a head needs worked out once and kept rather than on
every change.

Since 2026-11-12 the first page may have a head and a foot of its own (`first-only` on a second
holder of blocks at that end; `add-page-head`, `set-page-head`, `remove-page-head` and the foot's
three with `first: true`): they stand there in place of the others, a click on them writes in
them, and the Word file says them as its first page's. Every page keeps one room for its text —
that of the larger of the two heads — because the pages are laid out on one sheet; enforced by
`the_first_page_has_a_head_of_its_own_where_the_document_gives_it_one` in
`products/clm/tests/pages.rs` and `what_stands_at_the_ends_of_pages_is_in_parts_of_its_own` in `crates/docx/tests/file.rs`.
