# 0005 — Real text on pages, the first real plugins, the display list

Status: accepted, 2026-11-11. Source: the design study (not published), file `02-layout-and-pagination.md` §3.2 and §3.11,
`06-rust-architecture.md` §3.1–3.2.

## Decisions

1. Laying text out in lines is a framework model, `ed-inline::TextBlock`, not a plugin. A plugin asks for
   it per kind of node (`Registrar::text_layout`) with the look that kind starts from. It names no node
   and no property.
2. What a property or attribute means for the look is said by the plugin that owns it
   (`Registrar::text_style`, `block_style`, `node_text_style`): a function that changes the fields of a
   `TextStyle` or `BlockStyle`. The functions run in the order of registration; a later one has the last
   word. The set of fields is closed and owned by the framework.
3. A layout is total. Whatever is stored in an attribute or a property, the plugin that reads it gives a
   sane value (lengths between nothing and 4,000 points, sizes between 1 and 1,000 points), and
   `TextBlock` keeps 36 points of every line inside the box however large the indents. Commands refuse
   values outside these ranges; layout never does.
4. Fonts reach layout as a resource (`Paginator::set_resources`, `Cx::resources`), not through the
   document or the registry. `Fonts` maps a family name to font files and holds an ordered list of
   fallback families. A new set of resources drops everything laid out before.
5. `prepare` shapes the node's visible text and breaks all its lines at the width (`Para`); `fragment`
   picks the lines for a page by their real heights, with the policy's widows and orphans. The same
   `Para` is shared by every piece of the node, so a line is shaped and placed once.
6. A line's box: its fonts' ascent and descent; a line height in hundredths or an exact one adds or takes
   room, half above the text and half below. A line no font gives a height to is as tall as its text size.
7. A block's own direction decides the edge its lines start at; white space at the end of a line hangs
   past the box on the other side. Blocks on the sheet are placed from the sheet's start edge
   (`Geometry::rtl`), mirrored in one place, `ed_layout::paint`.
8. What a page shows is a display list (`ed-display`): glyph runs (font digest, size, colour, origin on
   the baseline, glyph numbers with offsets) and filled boxes, in sheet coordinates. A fragment's payload
   adds its own items (`Payload::paint`). The list has a digest and a byte form of 32-bit little-endian
   words (`encode`, `decode`).
9. Real plugins live in `plugins/*` and depend on `ed-api` only, which re-exports what they may use of
   the base, model, layout, inline and display crates. The set of plugins is named in one place,
   `products/clm`. The lengths (`Au`, `Size`) moved to `ed-base` so that the text and display crates
   need not depend on layout.
10. `plugins/paragraph` owns the settings of any block of text (group `text-block`): alignment,
    direction, four indents, space before and after, line height, keep with next, keep lines, page break
    before. `plugins/marks` owns bold, italic, underline, strike, font, size and colour as inheriting
    text properties. `plugins/document` owns the root.

11. Finding text on a page is asked of the fragments, like drawing: `Payload::hit` (the place nearest a
    point), `Payload::caret` (the box of a place) and `Payload::cover` (boxes over a stretch). A place is
    a node, an offset in UTF-16 units and a side (`Hit`); the side says which of two lines an offset
    between them belongs to. A click takes the text at its height, then the nearest sideways.
    `Paginator::pages_of` finds the pages of a node from how far each page looked, not by going through
    them.
12. `plugins/editing` owns writing: typing, a line break, erasing in both directions, a new block. It
    works on any block of text whatever its kind. Erasing backwards takes the last mark of a letter
    alone and a sign joined from several characters whole; erasing forwards takes a whole sign. Text
    picked across blocks side by side in one holder goes in one transaction.
13. `ed-engine::View` is what a user looks at and points into: an editor and its pages together. A
    click puts the caret; keys move it (`Motion`); `overlay` gives the marks of caret and picked text
    for a page, to draw behind and in front of its content. Moves inside a node's text are asked of the
    node (`Payload::step`): to the right is onwards in text that reads from the left and back in text
    that reads from the right, by whole signs; word keys go to the start of words; the line keys to the
    two ends of the caret's line. Up and down go by the lines the fragments report (`Payload::lines`),
    to a line the caret is over before one beside it, and keep to where the run of moves set out. The
    side of the caret is kept in the selection's anchors, not beside them.
14. Two more looks, said by the marks plugin like the others: a colour behind text, drawn before the
    letters of its line and as tall as the line; and a link, an address on the text that makes it blue
    and underlined unless the text has a colour of its own. A link leads only to an address that starts
    with `http://`, `https://` or `mailto:`, has no white space and is not overlong; the command
    refuses anything else, and anything else that is stored all the same has no look and is followed
    by nothing. The shell follows a link on a click with the command key.
15. A block can be justified: every line that ends because the text went on is filled from edge to edge
    by widening the spaces between its words, in whole units, the first spaces taking the units left
    over. White space at the end of a line is not counted and not widened; a line that the text or the
    block ends, a line with no space, and what stands before a tab are left as they are. Letters are
    not stretched and no joins are lengthened.

## Enforced by

| Decision | Enforcing artifact |
| --- | --- |
| 1, 9 | `LAYERS` (`ed-plugin-*` may depend on `ed-api` only; `rejects_a_plugin_that_reaches_past_the_plugin_surface`); `the_set_of_plugins_builds` |
| 2 | `the_look_of_text_reaches_the_page`, `alignment_shares_out_the_room_a_line_leaves`, `indents_narrow_the_lines_and_move_them` |
| 3 | `values_no_command_would_store_still_give_sane_pages`, `commands_refuse_what_they_cannot_mean` |
| 4 | `without_fonts_text_still_takes_room_and_fonts_that_arrive_change_the_pages`, `fonts_are_tried_in_the_order_asked_then_the_fallbacks` |
| 5 | `a_paragraph_breaks_where_the_text_engine_breaks` (lines equal to the text engine asked directly), `a_paragraph_keeps_two_lines_on_each_side_of_a_page_end`, `lines_that_exactly_fill_a_page_stay_on_it`, `a_line_taller_than_the_page_goes_on_a_page_alone`, `a_change_of_look_lays_out_only_its_paragraph` |
| 5, 8 | `real_pages_after_edits_equal_pages_from_nothing`: random writing and setting with half-finished layouts between; pages and what is drawn equal a layout from nothing; every line on exactly one page |
| 6 | `line_height_and_spacing_move_what_follows`, `an_empty_paragraph_has_one_line_and_a_final_line_break_adds_one` |
| 7 | `latin_starts_at_the_left_edge_and_arabic_at_the_right`, `a_sheet_that_starts_at_the_right_is_drawn_from_the_right`, `a_sheet_that_starts_at_the_right_puts_the_start_of_every_box_at_the_right` (toy boxes) |
| 8 | `crates/display/tests/wire.rs`; `the_drawing_of_a_fixed_document_is_fixed` (a digest per page, the same natively and in 32-bit wasm); `underline_and_strike_are_rules_under_and_through_the_text` |

| 11 | `every_place_in_the_text_has_a_caret_and_a_click_there_finds_it`, `carets_stand_where_the_direction_of_the_text_puts_them`, `a_click_beside_the_text_goes_to_the_nearest_text`, `what_is_picked_is_covered_by_boxes_line_by_line`, `text_inside_a_table_is_found_by_its_place_and_by_a_click` (toy table); the random test compares the quick way to a caret with going through every page |
| 12 | `typing_puts_text_at_the_caret_or_in_place_of_what_is_picked`, `erasing_backwards_takes_a_mark_alone_but_a_joined_sign_whole`, `erasing_forwards_takes_a_whole_sign`, `blocks_are_split_and_joined_at_the_caret`, `what_is_picked_across_blocks_goes_in_one_step`; the random test writes with these commands |
| 13 | `arrows_move_one_sign_the_way_the_text_is_seen`, `word_keys_go_to_the_start_of_words`, `line_keys_go_to_the_two_ends_of_the_caret_s_line`, `up_and_down_go_line_by_line_and_keep_to_where_they_set_out`, `held_keys_and_clicks_pick_text_and_the_marks_follow`, `the_caret_is_always_somewhere` (random keys, clicks and edits), `moving_down_stays_in_the_column_under_the_caret` (toy table) |
| 14 | `a_colour_behind_text_fills_its_line_and_a_link_is_blue_and_underlined`, `a_link_leads_only_where_an_address_can`; three checks in the browser |
| 15 | `a_justified_block_fills_every_line_but_its_last_from_edge_to_edge` (Latin, Arabic and mixed), `a_line_that_ends_because_the_text_says_so_is_not_stretched`; justified blocks are among the random settings |

Tests without a path are in `products/clm/tests/pages.rs`. `tools/draw/draw.py` turns the bytes of a page
into a picture with the font files, for looking at; it is not a gate.

## Deviations from the study, recorded

- The study has one plugin per mark and a `text` plugin. Here one plugin holds the seven looks, and the
  settings of a block of text live in the paragraph plugin; both can be split without changing a document.
- The study's inline protocol (children of a text node adding items to a line) is not built: a text node
  holds text only.
- Underline and strike are placed by the text size (an eighth below the baseline, a quarter above),
  not by the font's own measures.
- Between two paragraphs that read in opposite directions, the right key at the end of the first and at
  the start of the second lead to each other: each paragraph moves the caret by its own direction.
  Browsers do the same.
- Going from a node to the text before or after it lists every text node of the document. Cheap next to
  a keystroke today; to be replaced by a walk from the node.
- A font's bold or italic that is not at hand is not imitated: the nearest font of the family is used.

## Not built yet

Sending the marks of caret and picked text only when they change, text picked across blocks that are not side by side (into or
out of a table), lengthened joins (kashida) in justified Arabic, tab stops from the paragraph, hyphenation, inline objects,
lists, headings, real tables, direction per container, a cache of what a page draws, drawing only what
changed. The bridge to the browser is in ADR 0006.
