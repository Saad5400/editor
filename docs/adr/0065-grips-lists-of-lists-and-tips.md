# 0065 — Grips at a table, lists of lists, and tips

Status: accepted, 2026-11-20. Source: a reading of the old editor of CLM against the shell's
menus (its `EditorContextMenu`, `TableHandles`, `TableHandleMenu`, `TableColorPicker`,
`ImageBubbleMenu`, `BlockMenu`): there a table has grips for a row, a column, a cell and the
table, signs that add a row and a column at the end, a colour behind cells and where their text
stands; the list at the other button groups what is done to a table, holds the application's
own entries with pictures and keys, and pastes words alone; buttons have tips of the
application's look. ADR 0053 (menus on the pages), ADR 0043 (cells picked from corner to corner).

## Decisions

1. An entry of a list may hold a list (`items`) of any depth. It is opened beside its entry,
   by the mouse resting on it or by the arrow toward the side lines end at, and closed by the
   other arrow or Escape. A list none of whose entries can be done is left out where the list
   leaves out what cannot be done. The table's entries at the other button are one such list,
   `table-menu`: the list at the mouse is short again.
2. An application's entry may carry a picture as the text of an SVG. It is parsed as SVG and
   kept without scripts, handlers, links or anything fetched: the application's text is
   trusted to be a picture, not to run.
3. A table's grips are the shell's, over `view.pages`, made from what `ask('cells')` tells; they
   run the table's commands as the bar and the list do, after picking with `pick-row`,
   `pick-column` or `pick-table`. A cell's colour and where its text stands were already the
   table's (`set-cell-fill`, `set-cell-align`), drawn, written as PDF, Word and HTML and read
   back; only the way to reach them was missing. The bar of ADR 0053 stays, and keeps room for
   the grips.
4. A row, a column or a table picked whose last cell is empty has that cell among those picked:
   what is picked that ends at the start of an empty cell reaches into it. Before, the colour
   chosen for a row left its last cell out.
5. The bar at the table never stands on a line of text: over the table where the room above it
   is free, under it where the room there is, else upright in the page's margin at the side the
   table ends at. Only where the window shows no such margin does it stand over the table.
6. A tip is shown by whoever `view.tooltips` names: the editor's own box, the browser (`false`),
   or the application (a function). One switch for every bar, list and grip of the shell, so
   that an application that draws its own tips draws them all.
7. Everything the shell draws takes its colours, corners, shadows and letters from CSS
   variables, all listed in `docs/usage.md` (The look).

## Not done

A grip for a cell that is not the caret's; dragging a row or a column by its grip; the colour of
a table's lines from a grip.
