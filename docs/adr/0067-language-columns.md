# 0067 — A contract in two or three languages, side by side

Status: proposed, 2026-11-20. Source: CLM `origin/main` PR #1075 ("bilingual split", Tiptap
`parallelRow > parallelCell{lang}`, `app/Modules/Editor/resources/js/extensions/bilingual/*`,
`EditorBilingualTool.vue`, `BilingualTranslationService`), which the owner asked the new editor
to support in full. ADR 0055 (columns of a page), ADR 0064 (a clause folded in one view).

## What the old editor does

A part of a contract, or all of it, is set in two or three columns, one language each (any of
the server's ten, or a "custom" column of free text that is never translated). Each row holds
one passage in every language. The rows stay level with each other across page breaks, and the
clause numbers count a row once. A row may show one of its languages alone (the others are kept,
hidden: their fields are not asked for and are not in the PDF) or all of them stacked. Options:
a line between the columns, even widths or one column a third of the line, a small or large gap.
Enter splits a row and every other language gets an empty counterpart; Backspace and Delete at
a cell's edge join rows; Up and Down stay in the language; a delete never breaks a row. Empty
cells show a prompt in their language and an "AI suggest" button. Translation fills empty cells
row by row from the first written cell (formatting and fields carried as tags; a field is copied
with its own id and its name translated). Digests on a cell tell whether a translation still
follows its source.

## Decisions

1. **The carrier is a table.** A table that says `table-languages` (the BCP 47 codes of its
   columns, in order from the side its page starts at, space-separated; `x-c1`… for custom
   columns) is a table of languages. Every row of it is one passage. What tables already do —
   cells side by side, rows that break across pages and stay level, lines between columns, column
   shares, cells that hold any block (a clause, a list, a table) — is what a row of languages
   needs, so no new kind of node is added. The importer already brings old rows over as a table
   without lines (`products/clm/import`, "parallelRow").
2. **What a table of languages says.** On the table: `table-languages`, `table-part` (the old
   `section`: rows of one part, with the same languages, are one table), `table-gap` (`sm` or
   `lg`: the room at the inner edge of each cell); widths are cells' `cell-width` shares, as for
   any table (narrow column = a third); the line between columns is `table-lines = between`.
   On each cell: `cell-lang` (kept even if a column is moved), and translation state
   `cell-from` (the language it was filled from), `cell-source-digest`, `cell-own-digest`
   (strings; they only matter to the host). On a row's first cell: `row-show` (absent = side by
   side, a language code = that one alone, `all` = stacked).
3. **Layout** (`plugins/table/src/layout.rs`). A row that shows one language lays that cell over
   the whole row and gives the others no room (like a fold, ADR 0064: they are passed over by
   the caret, find and the count of words, and are not drawn, printed or written to the PDF). A
   row of `all` lays its cells one under the other, each over the whole row. A block of text in a
   cell that states no direction and has no letter to read one from reads in its cell's
   language (`cell-lang`; the importer states it today).
4. **Numbers.** A table of languages is transparent to labels: the titles in each of its cells
   are counted on from the count before the table, each cell of a row from the same count, and
   the count after a row is the largest any of its cells reached. Core: `Layouts::labels_under`
   learns grids that a plugin says are "counted through" (`Registrar::counted_through(fn(&Node) -> bool)`);
   the clause plugin's labeller is then handed, for the parent, a list where such a table stands
   for its row-wise maxima. The cache (`LabelsKept`) must count a change of a title inside such a
   table as a change of the parent.
5. **Commands** (table plugin, CLM product):
   - `split-languages {languages, from?, to?, part?, lines?, widths?, gap?}`: every block from
     `from` to `to` (the whole document where none) becomes a row. The block goes to the column
     whose language its letters are written in (else the first), and the other columns get an
     empty paragraph that reads as their language. A clause stays one block of a row: its title
     and body move together into the cell.
   - `unsplit-languages {table, keep}`: the rows' cells of language `keep` become the blocks of
     the document where the table stood; the others go.
   - `set-languages {table, languages}`: add (empty cells), drop (the column goes), or reorder.
   - `set-language-look {table, lines?, widths?, gap?}`, `set-row-show {cell, show}`.
   - `fill-cell {cell, html}`: a translation arrives. The cell's blocks are replaced by what the
     html says (marks, fields, kept through the paste plugin's reading of html); undo skips it
     where the host says `quiet`.
   - Keys: in a table of languages, `split-block` at the end of a cell's last block adds a row
     after it (every other cell an empty paragraph of its language), and at the start of its
     first block adds one before it. `delete-backward` at a cell's start joins the row into the
     one above, cell by cell (and `delete-forward` at the end does the same with the row below).
     A delete that spans cells empties each cell's share and never joins rows (as the old
     `breaksRows` guard). Up and Down go to the same column of the next row.
6. **Questions.** `ask('languages')`: each table of languages with its `id`, `languages`,
   `part`, look, and its rows: each row with its cells (`id`, `lang`, `empty`, `text`, `html`,
   the digests, `from`) and `show`. The host builds translation requests from it and sends a
   cell's `id` as the segment's id. `ask('fields')` records say `hidden: true` for a field in a
   cell its row does not show.
7. **Files.** PDF: the pages as laid out (hidden cells are not there, and neither are their
   fields). Word: a table without lines (hidden cells left out). HTML: a `<table data-ed-languages>`
   whose cells say `lang` and `dir`. The CLM export (`products/clm/export`) writes a table of
   languages back as `parallelRow{divider, widths, gap, show, section} > parallelCell{lang,
   translatedFrom, sourceDigest, ownDigest}`, so the server's readers (`TipTapVariableWalker`
   `shownOnly`, `TipTapToAgentBlocks::unwrapRows`, `ContractPdfFormFieldService`) and the old
   page keep working. The importer reads `show`, `gap`, `section` and the digests back.
8. **Sync.** Everything above is attributes and ordinary structural ops, so the rooms need nothing
   new. Two writers who split the same blocks at once each make a table; the second one finds
   its blocks already in a table of languages and does nothing.
9. **Fonts.** Letters of the scripts the bundled fonts lack (Bengali, Devanagari, Ethiopic,
   Malayalam; CLM `resources/fonts/notosans*.ttf`) are set in fallback families that the shell
   fetches the first time a text needs them, not at start: a font may say the scripts it is for
   (`{ family, url, fallback: true, scripts: ['Beng'] }`), and the shell fetches it when
   `ask('fonts')` (or a new `ask('scripts')`) shows a letter of that script.
10. **The host's part (CLM).** Main's `EditorBilingualTool.vue`, `BilingualSettingsDialog.vue`,
    `BilingualEndDialog.vue` and `languages.ts` are used as they are, behind an adapter like
    `toolbar-editor.ts`: a `BilingualEditor` interface (`state()`, `split()`, `unsplit()`,
    `setLanguages()`, `setLook()`, `setShow()`, `rows()`, `fill()`), with one implementation over
    Tiptap (main's extension) and one over the engine (`resources/js/lib/edBilingual.ts`). The
    translator (`useContractBilingualTranslator`) and main's segment format (`<tN>`, `<xN/>`)
    are reused: the engine adapter turns a cell's html into segments and back.

## Status

Pushed to main (2547114) and deployed to CLM's local stack on 2026-11-20 (image
`adalah-it/editor-server`, `clm-editor` recreated, `public/editor/shell/pkg` replaced).

Done:
- The importer splits rows of other widths, parts or column counts into tables of their own,
  shares a narrow column's room (a third), and makes a block with no letters read as its cell's
  language.
- 2 — `plugins/languages` says the attributes; the importer reads them all; the CLM export writes
  a table of languages back as `parallelRow`s (divider, widths, gap, section, show; cells' lang
  and translation digests). This stopped the loss: before it, opening an old two-language
  contract on CLM's new page saved it back as an ordinary table. Checked by CLM
  `tests/Feature/EditorDocumentsTest.php` ("keeps a contract in two languages…") and live: a
  contract opened and saved on `?next=1` shows its rows, shared numbers and its one-language row
  on the old page (`?next=0`).
- 4 — `Registrar::label_through` (core `Layouts::label_through`): a table that says its
  languages is counted through; each cell of a row starts from the same number and the row goes
  as far as its furthest cell. A holder with such a table is not kept between versions; its
  labels are worked out again.

Seen live and still to do, in this order:
1. 3 — `row-show` and `all` in `plugins/table/src/layout.rs`. Today a row that shows one
   language shows all of them on the new page. Build on `tables`' grid work: a row keeps pushing
   `rule()`, and a hidden cell's vertical line is left out of that row's `edges`.
2. The outline (`ask('blocks')` titles / CLM `useEditorOutline`) lists a clause once per
   language. List it once per row, by the first language that has it, as main's `PagesPanel`
   does.
3. 5 and 6 — commands, keys, `ask('languages')`; `ask('fields')` says `hidden`.
4. 7 — HTML and Word files (the PDF already follows the layout).
5. 9 — script fonts loaded when a text needs them.
6. 10 — CLM: main's `EditorBilingualTool.vue`, `BilingualSettingsDialog.vue`,
   `BilingualEndDialog.vue`, `languages.ts` and `useContractBilingualTranslator` behind a
   `BilingualEditor` adapter (Tiptap implementation plus engine implementation in
   `resources/js/lib/edBilingual.ts`), shown through `ToolsMenuGroup` on EditNext. Verify live,
   the PDF included.

Pending with `tables-2` (their branch, look V5: rows of at least 30pt, cells centred): a language
table must keep top-aligned cells and no least row height, as the old rows did; asked them on
2026-11-20 whether the table plugin or the importer and `split-languages` see to it.

Test data: `/home/saad/code/editor/target/bg/main-sync/make.php` (tinker) makes a two-language
contract for QA user 2 and prints a session cookie; `shot.py` screenshots `?next=1` and `?next=0`.

## Native editing and presentation

The languages plugin now depends on paragraph and clause so that a split can resolve stable
paragraph references and move the whole clause containing an endpoint. The model and layout
crates remain unaware of CLM. The table plugin provides column names, gutter size and per-row
display, shared by screen layout and the prose used for document export.

The previous design for unsplitting would discard the other languages. The shipping CLM behavior
retains them. Both unsplitting and switching back to side-by-side editing change row attributes.
A single-language row shows its first populated cell if the preferred translation is blank.
Stacked rows use one full-width line per column and retain their original row number. Hidden
cells are excluded from navigation and field placement. Import sets the same visibility as the
table normalizer. JSON export retains every column.

Split, show and reconfigure operations run as editor transactions. Reordering moves the existing
blocks and their field ids, and copies translation metadata. Dropping a column through language
settings is a separate user-confirmed operation. Each operation can be undone.
