# 0011 — The lines at the head and foot of every page

Status: accepted, 2026-11-11. Source: the design study (not published), file `02-layout-and-pagination.md` §3.8–3.9.

## Decisions

1. What stands on every page besides the document's content is drawn by plugins, after the content,
   when a page is shown (`Registrar::furniture`, `Paginator::show`): a function is handed the page with
   its number and the number of pages made so far, and adds to the page's list. It is not part of the
   page that layout keeps, so the number of pages can change without any page being laid out again.
2. The document plugin keeps one line for the head of every page and one for the foot, as text on the
   root node, with where each stands across the page (start, middle, end). In the text `{page}` stands
   for the page's number and `{pages}` for how many pages there are. Each line is set in ten points, in
   the middle of the margin it stands in, placed from the edge where the sheet's lines start.
3. The bridge shows pages through `Paginator::show`, so these lines are part of a page's bytes and of
   its digest; a page whose foot says how many pages there are is drawn again when that number changes.

## Enforced by

| Decision | Enforcing artifact |
| --- | --- |
| 1, 2 | `every_page_has_its_line_at_the_head_and_the_foot_with_its_number` (`products/clm/tests/pages.rs`) |
| 3 | `the_sheet_a_document_asks_for_is_the_sheet_it_is_shown_on` (`bindings/wasm/tests/session.rs`); two checks in `cargo xtask web-test` |

## Not built yet

Heads and feet that are documents of their own (several lines, looks, pictures, tables), written in
place on the page; a different first page, and left and right pages; room taken from the page when a
head is taller than its margin; digits other than Western ones; a line's own look; sections.
