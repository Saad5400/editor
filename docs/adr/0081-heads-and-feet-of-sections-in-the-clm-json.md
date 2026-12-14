# 0081 — Heads and feet of sections, first and even pages, in CLM's JSON

Status: accepted, 2026-12-15. Source: the plan for page layout (section ١); ADR 0077 left the old
JSON bridge carrying only the document's own head and foot for every page.

## Decisions

1. `wordPageHeader` and `wordPageFooter` stay as they were, the document's own blocks for every
   page, so the old editor reads what it read. Every other set of blocks at an end of pages goes
   in `edPageEnds` among the document's attributes, in the order the document has them: each
   written as those two are (`content`, `distance`, `images`) and saying its `end` (`head`,
   `foot`), its `pages` (`every`, `first`, `even`) and, for a section's own, its `section`: which
   of the blocks that say `edSection` it starts at, counted from nought.
2. `edEvenPages: true` says even pages have their own; `edSkipFirst: true` on any of them says the
   first page leaves it out.
3. Reading, a set of blocks for a section no block starts, or for every page of the document's own
   section (that is `wordPageHeader`'s), is left out. A document with none of them writes none of
   these attributes.

## Enforced by

| Decision | Enforcing artifact |
| --- | --- |
| 1–3 | `the_heads_and_feet_of_sections_first_and_even_pages_are_written_and_read_again` in `products/clm/export/tests/export.rs` |

## Not built yet

- No CLM screen shows or sets them: a contract keeps them through saving and opening, and the old
  editor, which does not know them, leaves them out when it saves. To be made in CLM: a page
  settings panel to add, edit and remove the head or the foot of a section, of the first page and
  of even pages (`add-page-head`/`-foot` with `section`, `first`, `even`), a switch for
  `even-pages`, and a sign in the page view of which section's head a page shows.
- Pictures that float in them from a paragraph, rather than from the sheet's corner, are left out
  of all of them, as of `wordPageHeader`.
