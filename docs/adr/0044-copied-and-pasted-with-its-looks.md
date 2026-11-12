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
   caret's block, by the table plugin's own command (`Tx::run`).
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

## Not built yet

- Fields and clauses copied from this editor and put back as what they were (a field is pasted
  as the words it shows); cells copied put into the cells under the caret (they are pasted as a
  table); a pasted picture kept by the application's `upload` (it keeps the address it came with).
- Kinds of list beyond dots and numbers, and the levels of a list written as lists inside lists
  (the HTML written here says one level; read, lists inside lists keep their depth).
- Merged cells of a pasted table; the widths of its columns.
- What Word puts on the clipboard beyond HTML (its own lists say their numbers as text).
