# 0044 — What is copied and pasted keeps its looks

Status: accepted, 2026-11-12. Source: the old editor (Tiptap reads and writes HTML on the clipboard): text copied from a contract, from Word or from a web page arrives with its bold words, titles, lists, tables and links. Here the clipboard carried words only, so every paste lost its looks — also from this editor into itself.

## Decisions

1. Copying puts two things on the clipboard: the words (`text/plain`, as before) and HTML
   (`text/html`). The HTML is written from what is picked read as prose (`Registry::prose_picked`:
   the picked part of ADR 0035's reading, each block cut to its picked stretch) by a crate that
   knows no plugin (`ed-html`): a paragraph a block, titles by their level, blocks with a label as
   items of a list, grids as tables, text in what its look differs by from its block's.
2. Pasting reads the clipboard's HTML in the shell, with the browser's own reader, into content:
   blocks of text with their looks, titles, items of lists, tables and pictures
   (`shell/clip.js`). Nothing in the HTML is run, fetched or shown; scripts and styles are left
   out, and a picture is taken by its address only where a picture may be had from it.
3. The content goes in by one command, `paste` (plugin `paste`), told in named values. It is
   checked as a user's own commands are — an address a link may not lead to, a size or a level
   that makes no sense, refuse the whole of it — and is one step to undo. The first block of
   text goes into the caret's block and gives it its kind if it was empty; each block after it
   is a block of its own; what stood after the caret ends the last. A table goes after the
   caret's block, by the table plugin's own command (`Tx::run`) — unless a table is all that is
   brought and the caret is in a table: then its cells are written into the cells there, from
   the caret's cell or the first of those picked, as a sheet of numbers takes them.
4. With the shift key (the command key, shift and V) the words alone go in. So do they wherever
   the HTML holds nothing to put in, or the command refuses it.
5. A finger's menu copies and pastes the same two ways where the browser allows it.

## Enforced by

| Decision | Enforcing artifact |
| --- | --- |
| 1 | `what_is_picked_is_copied_as_html_with_its_looks_titles_lists_and_tables` in `bindings/wasm/tests/session.rs` |
| 3 | `content_brought_from_elsewhere_goes_in_with_its_looks_and_kinds`, `a_table_brought_from_elsewhere_goes_in_after_the_carets_block`, `content_that_makes_no_sense_is_refused_and_nothing_goes_in` in `products/clm/tests/pages.rs` |
| 1–4 | five checks in `cargo xtask web-test`: HTML pasted, a picture in it, copied, copied and pasted again, and the words alone |
| 1, 3 | planted bugs: `tools/mutants/clip.py` |

## A field goes as itself

A field copied is a field where it is pasted. Its plugin writes it out for the clipboard as the
command that puts one in and what that command is told (`insert-field?type=s:text&name=s:…`,
each value saying its kind), without its name for the application; the HTML carries that on the
element that holds the words the field shows (`data-ed-object`), so another program still gets
the words. Pasting hands it to the paste command as `0.0.object`, and the paste plugin runs it —
only a command it knows to bring an object, never one the clipboard names freely, and with a
name of its own that the clipboard cannot say. What does not read so is refused with the rest.
Enforced by `a_field_brought_as_itself_is_a_field_again_with_a_name_of_its_own` in
`products/clm/tests/pages.rs`, the copy test in `bindings/wasm/tests/session.rs`, one check in
`web-test`, and planted bugs in `tools/mutants/clip.py`.

## A clause goes as itself

A clause copied whole is a clause where it is pasted. A plugin may say what a block is for a
clipboard (`Registrar::carries`, written with `ed_api::carried::write` like a field's); the HTML
carries it on the block's element (`data-ed-block`). The clause's plugin says of its title what
the clause is — numbered or not, whether it may be left, its group, wording, data and explanation
— and of its other blocks only whose they are. Pasting hands each to the paste command as
`0.block`; once the blocks are in, the clause's plugin makes clauses of them
(`clause::bring`): a title starts one with a name of its own, the blocks after it that were of
the same clause are its body. Blocks whose title was not copied stay plain, a title that lands
in a block with words of its own starts nothing, and what is pasted into a clause is that
clause's — there is no clause inside a clause. Whether the clause was left is not carried.
Enforced by `a_clause_brought_as_itself_is_a_clause_again_with_a_name_of_its_own` in
`products/clm/tests/pages.rs`, `a_clause_is_copied_with_what_makes_it_a_clause_again` in
`bindings/wasm/tests/session.rs`, one check in `web-test`, planted bugs in `tools/mutants/clip.py`.

## A table's cells and columns

Of a table, the cells that are picked are copied and no more: a table of the rows and columns
from the first picked cell to the last, an empty cell picked being a cell of it; words picked
inside one cell are words. A table that is one cell and no more, picked together with
something outside it — a block before or after, the end of a clause's title — is not a part
of a table but the table: it is copied as a table of one cell (`part` in
`crates/api/src/prose.rs` is told whether what is read reaches outside the grid). Picked from
inside alone — some of the cell's words, all of them, `pick-table` — it is words: nothing
tells that from words picked in a cell. The columns that say how wide they are say so in what is copied
(`<col style="width:…pt">`), and a table pasted — from here or from another program that writes
`<col>` widths — has columns as wide as they said (`0.width.<col>` of the paste command); the
columns that said nothing share the room as before. Enforced by
`the_columns_of_a_table_brought_are_as_wide_as_they_say` in `products/clm/tests/pages.rs`,
`of_a_table_the_cells_picked_are_copied_and_no_more` and
`a_table_of_one_cell_is_copied_as_a_table_and_words_picked_in_it_as_words` in
`bindings/wasm/tests/session.rs`, five checks in `web-test` (`one_cell_checks` four of them),
planted bugs in `tools/mutants/clip.py`.

## Looks said in a style sheet

HTML from Word and from Google Docs says much of its looks in a `<style>` of its own, by the
kind of an element or its class. The shell reads those rules as text (`rulesOf` in
`shell/clip.js`) and writes what each says before the `style` of the elements it is about, in
the document the browser parsed for reading — one that is shown nowhere, runs nothing and
fetches nothing — so that the reader finds it where it finds what an element says itself.
Read: rules about a kind of element, a class or both, several in one rule; of what they say,
only weight, slant, lines, colour, the colour behind, size, family, standing and side, and
nothing that names an address. What an element says itself stands over the sheet; of two
rules the later stands, whichever is the more exact. Passed over: whatever starts with `@`,
rules about a place or a state, `mso-` properties, `!important` (the word is dropped). A
sheet that cannot be read stops nothing. Enforced by four checks in `web-test`
(`sheet_checks`: Word's clipboard, Google Docs' HTML, a sheet that would hide the page and
fetch another, sheets that are no sheets).

## Not built yet

- A clause whose title is hidden copied as a clause (its blocks are pasted plain); a pasted picture kept by the application's `upload` (it keeps the address it came with).
- Widths a program says on its cells and not on its columns (`<td width>`).
- What Word puts on the clipboard beyond HTML (its own lists say their numbers as text).
