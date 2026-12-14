# 0009 — Tables

Status: accepted, 2026-11-11. Source: the design study (not published), file `02-layout-and-pagination.md` §3.10 and the
core's grids (study 10 §3.1).

## Decisions

1. A table is the core's grid: rows and columns with ids of their own, a cell where a row crosses a
   column. The table plugin brings two kinds, `table` and `table-cell`; a cell holds blocks of text and,
   for now, no table.
2. Its layout is the plugin's own (`TableLayout`): columns of equal width, a row as tall as its tallest
   cell, five points of room at a cell's sides and three above and below. A row that does not fit on a
   page is split, every cell going on by itself; the part of a table on a page carries its own lines
   (`Ruled`): one above each row, one below the last, one at each side of each column.
3. A table is made with one block of text after it when it would otherwise be the last thing in its
   holder, so that there is somewhere to write on.
4. Taking away a row or a column deletes the line, not the cells: they are not shown and come back with
   the line on undo. The last row or column takes the table with it, and deleting a table deletes the
   table node alone.
5. The tab key is two commands of the editing plugin, `tab` and `back-tab`, which by themselves write a
   tab and do nothing. Plugins take a first chance at them: in a list an item moves a level, in a table
   the caret goes to the next or the last cell, and past the last cell a row is made. The shell runs the
   command and knows nothing of either.
6. Picked text is erased wherever it reaches (the editing plugin, which knows no table). Whole blocks
   between the two ends go with it when they lie side by side with the blocks that hold the ends: a
   table between two paragraphs goes, by itself, and comes back whole on undo; the cells of a table the
   selection only reaches into are emptied and stay. The two end blocks become one when they are side
   by side themselves.

## Restoring an imported document

A document imported from another editor can end with a table. Writing commands
that put a table last include a following paragraph in the same undo step.
That paragraph is a place for the user to type. The server must accept an
existing table at the end of an imported version, including after undo and
version restore. Commit repair still checks cell visibility and merges.

The server regression in `products/clm/server/tests/print.rs` imports a
two-cell table, appends a paragraph, restores the first version twice and
then reopens the second. The first restore must match the imported blocks
and the second request for the same version must produce no new commit.

## Enforced by

| Decision | Enforcing artifact |
| --- | --- |
| 1, 3 | `a_table_is_made_where_it_makes_sense_and_goes_whole` |
| 2 | `a_table_puts_its_cells_in_columns_of_equal_width_between_its_lines`, `a_table_goes_over_pages_row_by_row_and_a_tall_row_cell_by_cell`; tables are made, grown, shrunk and deleted at random in `real_pages_after_edits_equal_pages_from_nothing` |
| 4 | `rows_and_columns_are_added_beside_the_caret_s_and_taken_away` |
| 5 | `the_tab_key_goes_from_cell_to_cell_and_makes_a_row_after_the_last` |
| 6 | `what_is_picked_goes_wherever_it_reaches_and_whole_blocks_between_go_with_it`; the random test erases across tables |

All in `products/clm/tests/pages.rs`; two checks in `cargo xtask web-test`.

## Not built yet

Column widths and merged cells came with ADR 0018. Still not built: header rows repeated on each page,
a whole row or column picked, a table wider than the page, a table made inside a cell by a command
(one that is there, as from the import, is written in like any).
