# 0051 — Looks the gathered contracts use

Status: accepted, 2026-11-12. Source: the 69 contracts gathered to try the editor on (ADR 0046). Counted by what their Word files say: paragraph borders in 25, paragraph shading in 23, capitals in 23, text raised or lowered in 12, shaded cells in 31, levelled numbers in 26, page breaks in 32. None of it was read, and the first two and the fourth could not be shown at all.

## Decisions

1. A block of text may have a colour behind it (`block-fill`, `set-block-fill`) and lines along
   its edges — above, below, at the side its lines start at, at the side they end at, in one
   colour (`block-edges`, `edge-color`, `set-block-edges`). The core knows a colour behind a
   block and lines along its edges (`BlockStyle::fill`, `edges`), as it knows a line across one;
   the paragraph plugin says them for any block of text. The line above is drawn where the
   block starts and the line below where it ends, when a page ends inside it.
2. Text may be set small above its line or below it (`raise`: `super`, `sub`; `set-raise`;
   Ctrl/⌘+. and Ctrl/⌘+,): two thirds as large, a third of its size up or a sixth down
   (`TextStyle::rise`). Word is told its own raised and lowered text, at the size the text had
   before; HTML the same.
3. Capitals are written: text Word only *shows* in capitals comes over in capitals. There is
   no look that shows small letters as large ones.
4. A Word file's tables say the colour behind each cell and where what it holds stands, how
   wide their columns are, the least their rows are tall, and the rows at their head; its page
   breaks start pages; its levelled numbers (`1.2.3`) are numbers of every level. The paste
   command takes all of it (`0.<row>.<col>.fill`, `.stand`, `0.height.<row>`, `0.header`, and a
   paragraph's settings under their own names), so that what is copied here and pasted here
   says the same.

## Enforced by

| Decision | Enforcing artifact |
| --- | --- |
| 1 | `a_block_has_a_colour_behind_it_and_lines_along_its_edges` in `products/clm/tests/pages.rs`; the paragraph test in `crates/docx/tests/file.rs` |
| 2 | `text_is_set_small_above_or_below_its_line` in `products/clm/tests/pages.rs`; `text_above_or_below_its_line_is_words_own_raised_and_lowered_text` in `crates/docx/tests/file.rs` |
| 4 | `a_table_brought_says_its_cells_colours_its_rows_heights_and_its_head` in `products/clm/tests/pages.rs`; two checks in `web-test` on a Word file made by hand |

## Not built yet

- Lines of other kinds and widths along a block's edges, each edge its own colour, room
  between the lines and the text; one box around blocks that follow one another.
- Small capitals; text shown in capitals without being written so.
- Footnotes (8 of the 69 files), text in more than one column (3), text boxes (5), sections
  that turn the page on its side (3).
