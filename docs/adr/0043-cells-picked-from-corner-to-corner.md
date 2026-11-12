# 0043 — Cells of a table are picked from corner to corner

Status: accepted, 2026-11-12. Source: the old editor's cell selection (`prosemirror-tables`): dragging from one cell to another picks the cells between them as a rectangle, and commands, the erase key and copying act on those cells. Here what is picked was always everything between two places in reading order, so a column could not be picked at all, and from a cell to the one under it took the cells between with it.

## Decisions

1. What is picked stays two places in the text (ADR 0005). What lies between them is, as before,
   everything in reading order — unless a plugin says otherwise for the two blocks the places
   stand in (`Registrar::picks`, `Registry::picked`): then it is the blocks that plugin names,
   each whole.
2. The table's plugin says so where the two blocks stand in different cells of one table: the
   cells from the one's to the other's as corners, widened until no merged cell lies half inside.
   Inside one cell, and from outside a table into it, nothing changes.
3. Everything that reads what is picked follows: a transaction's `spans` and `blocks` (so the
   commands about cells, the looks of text, the erase key and typing), the text copied
   (`picked_text`, a block a line), and the pages, where the cells themselves are covered whole,
   also for the others in the room.
4. `pick-column` picks the caret's column, as `pick-row` and `pick-table` pick the row and the
   table: from the first cell's start to the last cell's end.

## Enforced by

| Decision | Enforcing artifact |
| --- | --- |
| 1, 2, 4 | `what_is_picked_across_cells_is_the_cells_from_corner_to_corner` and `what_is_picked_goes_wherever_it_reaches_and_whole_blocks_between_go_with_it` in `products/clm/tests/pages.rs` |
| 3 | `cells_picked_from_corner_to_corner_are_covered_whole_and_copied_cell_by_cell` in `bindings/wasm/tests/session.rs` |
| 1–4 | planted bugs: `tools/mutants/cells.py` |

## Not built yet

- What is copied from cells put back as cells (it is pasted as lines of text).
- The server judging a seat by the cells picked (it judges by the changes made, as before).
- A handle on a table's edge to pick a column or a row with the mouse (the commands exist; a
  drag from cell to cell picks the cells).
