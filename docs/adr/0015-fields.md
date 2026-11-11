# 0015 — Fields

Status: accepted, 2026-11-12. Source: `editor-study/study/07-current-editor-inventory.md` §2.1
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

## Enforced by

| Decision | Enforcing artifact |
| --- | --- |
| 1, 4 | `a_field_is_a_box_in_its_line_that_shows_its_name_until_it_is_filled`; four checks in `cargo xtask web-test` |
| 2, 3 | `commands_about_fields_refuse_what_makes_no_sense` |
| 4, 5 | `a_field_too_long_for_its_line_is_cut_short_and_a_signature_is_a_picture` |
| 6 | `a_field_with_nothing_sensible_stored_still_has_a_box` |
| 7 | `fields_come_over_with_what_they_are_and_each_has_a_name_of_its_own` in `products/clm/import/tests/import.rs` |

## Not built yet

Fields that float over the page and fields on the cover (the old `blockVariables`; the import counts
them as left out), a field's own way of showing its kind (a date in its calendar and format, the
choices of `single` and `multi`), who may fill which field when signing, values shown from the
application's own records without writing them into the document, where each field stands on its
page told to the application, the look of the toolbar copied into a field, a border and a mark for
fields that must be filled, copying a field (a copy would share the name).
