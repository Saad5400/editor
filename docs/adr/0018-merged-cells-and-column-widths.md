# 0018 — Merged cells, column widths, and nodes that are not shown

Status: accepted, 2026-11-12. Source: the run of the import over stored contracts (ADR 0014, decision 10): 62 of 244 documents hold merged cells, and 2,725 cells say how wide their column is. The core's
regions (study 10 §3.1), which the table layout did not read (ADR 0009, "Not built yet").

## Decisions

1. A merged cell is a region of the core's grid: two corner rows and two corner columns, named by
   their ids. It lies over every shown row and column between its corners, so a row or column added
   between them is under it and one taken away is not, with nothing for the table plugin to keep in
   step — also when two people change the table at once. The core refuses a region over a place
   another live region lies over.
2. The cell of a merged cell is the one at its first shown row and column. The cells it lies over
   stay in the grid and say that they are not shown.
3. A node may say that it is there but not shown: the attribute `hidden`, which every set of plugins
   has (it belongs to the core, not to a plugin). Nothing inside such a node is walked as text
   (`text_nodes`), so no caret goes into it, it is not picked, copied or counted; the table layout does
   not place it. The table plugin's normaliser keeps the attribute true to the regions after every
   local change.
4. `merge-cells` makes one cell of everything from the cell at one end of what is picked to the cell
   at the other, across and down, widened until no merged cell lies half inside. What the other cells
   held is poured into the first, block by block with its look and settings, in reading order; merged
   cells that lay inside give way. `split-cell` deletes the caret's region: the cells it lay over are
   shown again, empty.
5. A column is as wide as the first of its cells that says a width (`cell-width`); `set-column-width`
   says it on every cell of the column, so the width stays whichever rows go. Columns that say none
   share what is left of the table's room, ten points each at least where the table has that much.
   Columns that say more than there is room for are made narrower together; when every column says a width and they leave room, the
   table is narrower than the text.
6. In the layout a cell is as wide as the columns it lies over. A row is as tall as the tallest cell
   that lies in it alone; a cell over several rows makes the last of them taller if they are not tall
   enough together. The lines of a table are drawn in stretches: a line across stops at a cell that
   comes down from the row above, a line down stands only where a cell starts.
7. Rows that a cell lies over stay on one page when a page holds them: a row that fits, with rows
   after it that a cell of it reaches into and that do not fit with it, starts the next page. Rows that
   no page holds together are set as they come, the first of them cell by cell, so that the cell over
   them goes on from page to page and nothing is set below a page's end.
8. A table says which of its lines are drawn (`table-lines` on the table): all of them when it says
   nothing, only the lines down between its columns, or none. Text set side by side — a contract in two
   languages — is a table without lines, or with the one line between its halves.
9. A cell may say a colour that is laid behind it (`cell-fill`), where its content stands in its room
   when the room is taller than the content (`cell-align`: the top, the middle or the bottom), and a
   height its row is not shorter than (`cell-height`, said by every cell of the row). The colour is
   behind the whole cell, or behind each part of a cell that goes over pages; a row that is split
   over pages is as tall as its parts, whatever height it says.
10. The import (ADR 0014) places old cells by what they lay over: the old editor wrote a merged cell
   once and nothing for the places under it. `colspan` and `rowspan` become a region, `colwidth` the
   widths of the columns under the cell. A cell is not let run into one that comes down from above, nor
   below the last row. The old editor's rows of text set side by side (`parallelRow`) that follow one
   another become one table without lines, or with the line between where a row asked for a divider.
    The colour behind an old cell (but not the white of the page), `verticalAlign` and the height of
    an old row come over too.

11. A table may stand in a cell of another table: a cell holds blocks of text and tables. Everything
    about a table — its layout over pages, the tab key, rows and columns, merging — is about the table
    the caret is in, the innermost. The stored contracts have such tables, and the import brings them
    over as they are.

Added 2026-11-12: the table plugin answers `cells` (ADR 0021) — every shown cell with its table,
row, column and said width, each told with the box it takes (`Told::of`, `Paginator::frame`). The
shell uses it to let the edge between two columns be dragged: the pointer changes over an edge, a
line of broken strokes shows where it would stand, and letting go is one `set-column-width` on the
column the edge ends — from the left, or from the right in a table that runs from the right.

## Enforced by

| Decision | Enforcing artifact |
| --- | --- |
| 1, 2, 4 | `cells_of_a_row_are_made_one_cell_and_cells_again`, `merging_reaches_whole_cells_and_refuses_what_is_no_row_of_cells`, `cells_are_merged_down_and_across_and_rows_under_one_cell_stay_on_one_page`, `a_cell_over_several_columns_keeps_its_place_when_columns_come_and_go` |
| 3 | the same tests (the tab key and the arrow keys pass over cells that are not shown); the core's own tests of regions in `crates/engine/tests/sim.rs` |
| 5 | `a_column_is_as_wide_as_it_says_and_the_others_share_what_is_left`, `widths_stored_by_hand_still_give_a_table_that_fits` |
| 6, 7 | `cells_are_merged_down_and_across_and_rows_under_one_cell_stay_on_one_page`, `rows_a_cell_lies_over_start_a_page_together`, `lines_down_stand_where_cells_start_and_cells_are_as_wide_as_their_columns`, `a_part_of_a_table_on_a_new_page_has_its_top_line_whole_and_a_split_row_keeps_cells_wide`; merging, splitting and widths are among the random edits of `real_pages_after_edits_equal_pages_from_nothing` |
| 8 | `a_table_is_drawn_with_all_its_lines_or_those_between_its_columns_or_none` |
| 9 | `a_cell_has_a_colour_behind_it_and_its_content_stands_where_it_says`, `what_cells_say_by_hand_still_gives_a_table_and_a_cell_over_pages_keeps_its_colour` |
| 11 | `a_table_in_a_cell_is_written_in_and_laid_out_like_any_table`; `a_table_that_is_not_built_as_one_keeps_all_its_text` in `products/clm/import/tests/import.rs` |
| 10 | `the_colour_behind_a_cell_where_its_content_stands_and_the_height_of_its_row_come_over`, `cells_that_lay_over_others_stand_where_they_stood_and_columns_keep_their_widths`, `tables_and_pictures_come_over`, `text_set_side_by_side_comes_over_as_a_table_without_lines` in `products/clm/import/tests/import.rs`; the run over 244 stored documents leaves no merged cell and no text set side by side out |

One check in `cargo xtask web-test`.

## What this gives up, recorded

- What a merged cell held goes with its first column or row when that is taken away; the cell then
  starts at the next one, empty.
- A cell over rows that no page holds together is set in its first row, which grows as tall as the
  cell; the rows under it follow with their own heights, so there is empty room in its column.
- A row in which no cell starts — every place of it under cells that come down from above — takes no
  more room than its page has left. The random test found a table that could not be laid out without
  this: a cell over two rows, taller than a page, in a table of one column.
- Text typed by someone else into a cell at the moment it is merged away is in a cell that is not
  shown, until the merged cell is split.
| cells and dragging | `the_cells_of_a_table_are_told_with_the_boxes_they_take` in `bindings/wasm/tests/session.rs`; two checks in `cargo xtask web-test` |

## Not built yet

Column widths changed by dragging, a table's own width and place across the page, the lines and the
padding of single cells (the stored contracts say them, all alike), header rows repeated on each page, whole rows and columns picked, blocks
that are not shown outside tables (a clause that was left, a hidden title).
