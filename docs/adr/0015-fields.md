# 0015 — Fields

Status: accepted, 2026-11-12. Source: the design study (not published), file `07-current-editor-inventory.md` §2.1
(variables), `09-parity-to-plugins.md` L1 (field), ADR 0010 (objects in a line).

## Decisions

1. A field — a place of a contract that is filled in: a name, a date, a signature — is one character
   of its block's text, the object replacement character, as a picture is. It carries properties that
   typed text does not take over: a name of its own that the application knows it by, the name a
   reader sees, its kind, what it was filled with, who fills it, its box's width and height, and a
   word the application keeps for itself and the editor never reads (`field-data`).
2. The kinds are the nine the old editor has: `text`, `date`, `signature`, `initials`, `stamp`,
   `attachment`, `choice`, `single`, `multi`. A command refuses any other.
3. No two fields of a document share a name of their own: `insert-field` refuses a name that is taken.
   `set-field` and `remove-field` reach a field by that name wherever the caret is, so the application
   can fill a field without picking it; `set-field` without a name changes the one field that alone is
   picked.
4. A field is drawn as a box of one colour with one line of text in the middle of it, in the look of
   the text around it: what it was filled with, or its name while it is empty, each in a colour of its
   own. The inline layout knows boxes, not fields (`Shown::Boxed`): a box grows to hold its text with
   four points on each side as far as its line has room; text longer than that is cut short and ends
   with `…`. A box is never shorter than its text and reaches as far under the baseline as its text
   does, so a box no taller than its line reads on the line.
5. A signature, initials or a stamp that was filled with the address of a picture (ADR 0010, decision
   4) is drawn as that picture in the field's box. Filled with anything else it is a box with text.
6. What is stored without making sense still gives a box: a side out of range is brought into it, a
   side or name of the wrong type is as if not stored.
7. The import (ADR 0014) makes a field of every `variable` of the old editor. A variable without a
   name of its own, or with one another has, is given one (`field-N`) and that is counted. A kind
   nobody knows becomes `text`. Description, settings and reference go over untouched in `field-data`
   as JSON. Pixels become points. The places the old editor stored (`x`, `y`) are not kept: where a
   field stands is what layout says.

8. A field may float: it says how far its box stands across from the edge where its block's lines
   start and how far down from the block's top (`field-x`, `field-y`; both, or it is in its line). It
   is still a character of its block's text — erased, moved and undone with it — but takes no room in
   its line, and is drawn after everything else on the page, with the part of its block that has the
   block's first line. The inline layout knows objects that float, not fields (`Object::float`); the
   layout paints every fragment and then asks each for what lies over the page (`Payload::over`).
9. The import makes fields that float of the old editor's (`blockVariables`). The old editor kept
   where each stood from the corner of its pages and not which block it belonged to, so they float
   from the first block of the document, as far from its corner as they stood from the page's — which
   is where they stood while the document is one page, and near it otherwise. Left becomes the edge
   where the first block's lines start. In a contract that is PDF pages they stood on those pages,
   which have no like here: they are left out and counted.
10. A field of dates is filled with the date's year, month and day as digits (`2026-09-08`, and what
   follows a `T` is not shown), in whichever calendar the application keeps for it. Shown, the parts
   stand in the order `field-format` says (`dd/mm/yyyy` when it says nothing, `mm/dd/yyyy`,
   `yyyy-mm-dd`), month and day in two digits, and the other way round unless `field-dir` is `ltr` —
   as the old editor wrote them. What is not such a date is shown as it was filled. The import brings
   over `settings.dateFormat` and `settings.direction` of old date variables, and of no others.
11. A field may say words to show (`field-shown`) in place of what it was filled with: a field of files
    is filled with the file's address and shows the file's name. They are shown only once the field
    is filled, and saying them fills nothing. The import takes them from `settings.attachmentFileName`
    of old fields of files.
12. A field may say it must be filled (`field-required`); a signature, initials and a stamp must be,
    whatever they say — the old application's rule. `field::waiting` names, in reading order, the
    fields the document still waits for before it may be signed. The mark is nothing drawn.
13. The words in a field are in the look of its character, like any letter. The import writes there
    the look the old editor kept in the field's settings: colour, size, font, bold, italic, underline.
14. A field's box is taken hold of by the mouse: one that floats is moved, and any field is made
    larger or smaller by its lower corner. While it is held a box of broken lines shows where it
    would stand; let go, it is one command (`set-field`), so one step to undo and one change for
    everyone. Let go where it was taken, it was a click. The plugin tells how far `across` and
    `down` a floating field is said to stand, which is what moving changes.

15. A field that is chosen from (`choice`, `single`, `multi`) says what may be chosen
    (`field-choices`, the choices with `|` between them) and is then filled only with one of them — a
    `multi` with any of them, each once, shown as a list. Changing its kind, its choices or its value
    is refused where the three would no longer agree. A field that says no choices takes any value.

16. An empty field the document waits for — one that is required, and every signature, initials and
    stamp — stands in a colour of its own among the empty ones, until it is filled. The file to
    sign leaves that colour out with the others.

17. A field that floats keeps its place by its block through every change: text written in its
    block, before or after its anchor, does not move it; blocks written above move it down by
    exactly as much as its block; undone, stored and opened again, it is where it was. Nothing
    about its place is worked out from the page: it is two lengths from its block's corner, kept in
    the document. (The old editor's floating inputs drifted on reload because their place was
    measured from the page.)

18. A party's filled fields are settled once it has signed (`settle-fields`, the application's to
    run then): what a settled field was filled with stands. The party's own seat can no longer fill,
    empty or unsettle it; `set-field` changes its value only when the same command says it is
    settled no longer, which is for whoever writes the contract. `ask('fields')` tells which are.

## Enforced by

| Decision | Enforcing artifact |
| --- | --- |
| 18 | `a_party_s_fields_are_settled_once_it_has_signed` in `products/clm/tests/pages.rs` |
| 17 | `a_field_that_floats_keeps_its_place_by_its_block_through_changes` in `products/clm/tests/pages.rs` |
| 16 | `an_empty_field_the_document_waits_for_stands_out` in `products/clm/tests/pages.rs` |
| 15 | `a_field_of_choices_is_filled_only_with_what_may_be_chosen` in `products/clm/tests/pages.rs` |
| 1, 4 | `a_field_is_a_box_in_its_line_that_shows_its_name_until_it_is_filled`; four checks in `cargo xtask web-test` |
| 2, 3 | `commands_about_fields_refuse_what_makes_no_sense` |
| 4, 5 | `a_field_too_long_for_its_line_is_cut_short_and_a_signature_is_a_picture` |
| 6 | `a_field_with_nothing_sensible_stored_still_has_a_box` |
| 7 | `fields_come_over_with_what_they_are_and_each_has_a_name_of_its_own` in `products/clm/import/tests/import.rs` |
| 8 | `a_field_that_floats_takes_no_room_and_is_drawn_over_the_page_from_its_block_s_corner`, `a_field_floats_once_from_a_block_on_two_pages_and_stored_by_hand_stays_near`; two checks in `cargo xtask web-test` |
| 9 | `fields_that_floated_over_the_page_float_from_the_first_block` in `products/clm/import/tests/import.rs`; the run over 244 stored documents: 57 fields that float come over |
| 10 | `a_field_of_dates_shows_its_date_in_the_order_and_from_the_side_it_says`; `a_field_of_dates_comes_over_with_the_way_it_writes_its_date` in `products/clm/import/tests/import.rs`; `tools/mutants/dates.py` |
| 11, 12 | `a_field_says_what_it_shows_and_whether_the_document_waits_for_it` |
| 11, 12, 13 | `a_field_comes_over_with_its_look_its_file_s_name_and_whether_it_must_be_filled` in `products/clm/import/tests/import.rs`; `tools/mutants/dates.py` |
| 14 | two checks in `cargo xtask web-test`; a third for the click |

## Not built yet

A field moved from its line to float and back by the mouse, a field held by the keyboard, fields on the cover, a
field's own way of showing its kind (a date turned from one calendar to another, the choices of
`single` and `multi`), who may fill which field when signing, values shown from the application's own records
without writing them into the document, where each field stands on its page told to the application,
a border and a mark drawn on fields that must be filled, the list of fields waited for told to the
application through the bindings, copying a field (a copy would share the name),
the block a floating field of an old document really belonged to (the old editor can say, while it
runs), text that makes way for what floats, pictures that float.
