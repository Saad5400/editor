# 0041 — The rows at a table's head are shown again on every page

Status: accepted, 2026-11-12. Source: Word's "repeat header rows"; the old editor's paginated tables had none. A contract's long tables (schedules, price lists) are unreadable from their second page without them.

## Decisions

1. A table says how many rows at its head are shown again (`table-header`, `set-table-header`):
   one to five.
2. A part of the table on a later page shows those rows first, then goes on with its own. Not
   where the part itself starts inside those rows, where a cell of theirs reaches past them, or
   where they would take more than a third of a page.
3. What is shown again is seen, never clicked, found or counted: a fragment's payload hands such
   fragments to the painter (`Payload::echoes`) and to nobody else. The text of a head row is on
   the page the table starts on; a click on its echo goes to the page's own text.
4. Read as prose the table says the same number, and the Word file marks those rows as rows Word
   shows again.

## Enforced by

| Decision | Enforcing artifact |
| --- | --- |
| 1–4 | `the_rows_at_a_table_s_head_are_shown_again_on_every_page_it_goes_on_to` in `products/clm/tests/pages.rs` (with `settle`: every page equal to a layout from nothing) |
| 4 | `a_table_is_written_with_its_columns_and_its_merged_cells` in `crates/docx/tests/file.rs` |

## Not built yet

- A click on a row shown again leading to the head row itself.
- Rows at a table's foot.
