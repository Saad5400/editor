# 0003 — Layout and pages

Status: accepted, 2026-11-11. Source: the design study (not published), file `02-layout-and-pagination.md` Part 3 and
`06-rust-architecture.md` §3.2.

## Decisions

1. `ed-layout` names no node type. A kind of node is laid out by what its plugin registers
   (`Registrar::layout`): either `Model::Flow` — children one under another, done by the core — or
   `Model::Block` with the plugin's own `BlockLayout`. A kind nobody lays out gets a box of a fixed height.
2. Every length that decides anything is a whole number of 1/64 point (`Au`). No fractions, no tolerance.
3. A node's layout has two steps. `prepare` is the costly one; it sees the node and a width and never where
   on a page the node lands. `fragment` cuts one page's part out of what was prepared and is cheap.
4. What was prepared is kept per node under `(content hash, width)`, two widths at most. The content hash is
   the model's hash of what a reader sees of the node (`Node::content_hash`), so an edit elsewhere costs
   nothing. A node placed whole is the same fragment wherever it lands, so that fragment is kept too.
5. Where a node stopped on a page is a `Token`: plain data, never changed, naming nodes by id. A page is a
   function of the token it starts from and the content it looked at.
6. The end of a page is chosen in one place, `flow::run`. Between two children the appeal is `Perfect`, or
   `ViolatesKeep` after a child that keeps with the next; a child that breaks inside reports its own appeal.
   A flow takes the better of the two, the later among equals, and reports that appeal to its own parent,
   which weighs it the same way. So the best place on the whole page wins without anything being told
   downwards or run twice. There is no going back a page.
7. Progress is a rule: the first node on a page must place something, and the flow places it whole if it
   refuses. A broken layout cannot hang the editor: a page that starts where the last one did ends the run,
   and so does asking for more pages than the document has nodes and characters (`Paginator::gave_up`).
8. Space between blocks belongs to the flow, not the blocks: nothing above the first block of a page.
9. After an edit the model says which stretch of nodes differs (`Document::changed_since`, by walking the
   two versions from both ends and skipping the parts they share; exact, and as cheap as the change is
   small). Pages that looked no further than the nodes before it are kept. Layout
   restarts at the first page that looked into it and stops at the first page that starts on the same token
   as an old page lying wholly after the change; the old pages from there on are taken over.
10. Layout can stop after any page and carry on later (`Paginator::run(budget)`), also across further edits.

## Enforced by

| Decision | Enforcing artifact |
| --- | --- |
| 1 | `LAYERS` in `tools/xtask/src/main.rs`; `a_kind_without_a_layout_gets_a_box_of_its_own`; `a_layout_is_given_once_and_for_a_known_node` |
| 2 | `Au` has no conversion from a fraction; clippy denies plain arithmetic |
| 3, 4 | `a_small_edit_lays_out_one_page_again` (one node prepared); `a_new_sheet_or_policy_makes_every_page_again` |
| 5, 9, 10 | `pages_after_edits_equal_pages_from_nothing`: random edits with half-finished layouts between them, compared page by page with a layout from nothing; the same test checks `changed_since` against a full listing |
| 6 | `a_title_is_not_left_at_the_bottom_without_its_text`, `a_title_before_a_box_goes_with_the_box`, `a_title_first_on_a_page_keeps_one_line_of_its_text_rather_than_none`, `a_paragraph_that_would_leave_one_line_behind_starts_on_the_next_page`, `a_paragraph_carries_at_least_two_lines_over`, `a_paragraph_that_asks_to_stay_whole_moves_rather_than_splits`, `a_title_that_asks_for_a_new_page_starts_one` |
| 7 | `a_box_taller_than_a_page_is_placed_and_layout_ends`, `a_layout_that_ignores_the_room_it_has_is_moved_to_the_next_page`, `a_layout_that_never_finishes_cannot_keep_the_pages_going` |
| 8 | `a_title_that_asks_for_a_new_page_starts_one` |
| 9 | `an_edit_that_moves_everything_stops_where_the_old_pages_fit_again`, `pages_taken_over_after_an_edit_know_where_they_are_for_the_next_edit`, `a_change_to_a_box_itself_is_a_change_of_the_whole_box` |

All in `crates/engine/tests/layout.rs`, against the toy layouts in `tools/testkit/src/layout.rs`. Decision 10
also by `two_edits_with_an_unfinished_layout_between_them_still_take_over_what_they_can`,
`an_old_page_is_not_taken_over_when_a_later_edit_changed_what_it_shows` and
`an_edit_taken_back_before_layout_ends_costs_one_page`.

## Deviations from the study, recorded

- The study re-runs a container once with an "early break" when the best place to end the page lies inside
  an earlier child. Here nothing is run again: a flow cuts back to its own best place, or its parent does.
  The case this misses: the last block inside a container keeps with the block after the container. Then
  the page ends after the container although it should end before that last block.
- Tokens are compared after an edit without being mapped through it: they name nodes by id, and a page is
  only kept or taken over when everything it depends on is untouched.
- Taking over the old pages copies their records and shifts two counters each; it does not touch the
  fragments. The study asks for no work at all per page taken over.
- A change inside a table is reported as a change of the whole table: every page the table is on is cut
  again (step two only; cells keep what was prepared).
- The fragment cache key has no "remaining height class": a node that does not fit whole is always cut
  again, which is cheap by decision 3.

## Not built yet

Real text and the display list are in ADR 0004 and 0005. Still not built: footnotes, floats and wrap, page-number fields,
sections with their own sheets, headers and footers, columns, repeated table header rows and merged cells,
the stored pagination record, hit testing and caret geometry through pages, layout in idle slices driven
by the shell.
