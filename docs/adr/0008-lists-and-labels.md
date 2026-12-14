# 0008 — Lists, and labels that depend on other blocks

Status: accepted, 2026-11-11. Source: the design study (not published), file `02-layout-and-pagination.md` §3.4 point 6
("cross-node dependencies must be inputs") and open question 3 (a marker input that does not force the
body to be broken into lines again).

## Decisions

1. A list item is not a node and items are not nested. Any block of text carries the kind of list it is
   in (`list`), how deep (`list-level`, 0 to 8) and, when the count starts again there, the number to
   start from (`list-start`). This is how a word processor holds a contract's clauses, and it leaves
   nothing to repair when two people edit one list.
2. Numbers are stored nowhere. They are worked out from the shown children of one node in order: a
   numbered item counts on from the item before it at its level, wherever that is; a deeper level starts
   again under each new item above it; signs do not count. A block made an item right after a block that
   is none is given `list-start` 1 by the command, so that a new list starts at one and the user can say
   otherwise.
3. Layout knows nothing of lists. A plugin registers a function from the shown children of a node to a
   label for each (`Registrar::labels`); the paginator works the labels of the whole document out when it
   takes a new version (`Layouts::labels`) and hands them to layouts through `Cx::label`.
4. A label is not an input of `prepare`. It is read in the cheap step only, and it is part of the key a
   whole fragment is kept under. So when a number changes, nothing is shaped or broken into lines
   again.
5. When labels differ between two versions, every page from the first one that shows such a node is made
   again and no old page is taken over. Pages before it stay.
6. A text block draws its label itself, as one line in the look the block's text starts from: on the
   first line's baseline, ending six points before the edge that line's text starts from, on the side
   lines start. It takes no room: the list plugin moves an item's lines in by 24 points a level, and the
   label stands in that room.
7. A plugin can take a first chance at another plugin's command by its name (`Registrar::before`): it
   runs first and the command runs only if it had nothing to do. The list plugin uses it for two keys: a
   new block asked for in an empty item moves the item up a level or out of the list, and erasing
   backwards at the start of an item takes its label away.
8. An attribute can be said to stay with the first half when a block is split
   (`Registrar::stays_at_split`): the number a list starts again from, and a page break before a block.

- Added 2026-11-12. A seventh kind, `arabic-indic`: numbers in the digits Arabic is written with
  (١. ٢. ٣.); typing `١.` and a space starts one. Enforced by
  `a_marker_and_a_space_typed_at_the_start_of_a_paragraph_start_a_list_or_a_title`.

## Enforced by

| Decision | Enforcing artifact |
| --- | --- |
| 1, 2 | `items_are_numbered_after_the_items_before_them`, `numbers_are_written_in_the_way_of_their_list` |
| 3 | `LAYERS` (`ed-layout` depends on no plugin); `the_set_of_plugins_builds` |
| 4 | `only_the_first_part_of_an_item_has_its_label_and_a_new_number_costs_no_shaping` (one block prepared when every number changes) |
| 5 | `real_pages_after_edits_equal_pages_from_nothing`, which now makes, moves and renumbers items at random and compares every page and what it draws with a layout from nothing (run once over 1,500 documents) |
| 6 | `a_label_stands_before_the_first_line_of_its_item_on_the_side_lines_start` |
| 7 | `keys_in_a_list_end_it_take_the_label_away_and_carry_it_on` |
| 8 | the same test; `a_page_break_before_a_block_stays_with_its_first_half` |

All in `products/clm/tests/pages.rs`; six checks in `cargo xtask web-test`.

## Known costs

- The labels of the whole document are worked out again on every change when any plugin labels
  anything: one visit to every block. To be narrowed to the holders a change touched.
- A change of one number makes every page after it again (the cheap step only), also the pages whose
  numbers did not change.

## Not built yet

A label wider than the room before the text (it is drawn over the margin), Arabic-Indic digits and
other digit policies, list styles a user defines, numbered titles, a list typed by its first sign
("1." and a space), a number shown where a clause is referred
to.
