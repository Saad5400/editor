# 0055 — Text set in columns

Status: accepted, 2026-11-12. Source: Saad's list of what the new editor must have beside what the old one had (columns, 2026-11-11); `docs/archive/remaining.md`.

## Decisions

1. A document says how many columns the text of its pages is set in — two to four — and the room
   between two (`page-columns`, `page-column-gap`; `set-page` says both; a quarter of an inch
   where no room is said). One column is a document that says nothing.
2. The core lays a page out as its columns one after another, each going on where the one before
   stopped, and sets them side by side from the side the text starts at
   (`Paginator::page`). A page of columns is its root's parts side by side: nothing else in the
   layout learned a new kind of thing, and what is drawn, clicked and found on a page is found
   as before. A column is never narrower than an inch: where the sheet has no room for as many
   as asked, the page has as many as fit.
3. How many there are is not the sheet's (`Geometry`) but a say of its own (`Layouts::columns`,
   `Registrar::columns`), so that nothing that builds a sheet had to change.
4. The caret goes down a column and on to the top of the next, as far into the line as it set
   out; up from the top of a column it goes to the foot of the one before; a page is entered
   at its first column and left by its last (`line_step`, `line_edge`).
5. Read on a small screen there is one column. What stands at the head and the foot of a page
   has the whole width.
6. Word is told (`w:cols`) and read (`sheet['page-columns']` where a file is opened as a new
   document); the PDF is the pages as they are.

## Not done

Columns for a part of a document (a section); columns of unlike widths; a line between
columns; the last page's columns made as long as each other; a block that goes across all
columns (a title over two columns).
