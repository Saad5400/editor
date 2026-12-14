# Parity with the old editor

What this is: every line of the parity checklist at the end of the study's inventory of the old
(Tiptap) editor — from the design study written before the code (not published), "Parity checklist" — held
against this repository. Checked on 2026-11-13 against commit `9ffb884`, by reading the code, the
tests' names and the docs; nothing was built or run. Where a doc said something that was cheap to
check, the code was checked (the command is registered, the function is in the shell, a test of
that name exists). The rows about block ids, the block gutter, live templates, the scroll to the
caret, read-only editors and editors without a room, and points 4, 5, 8 and 10 of the closing
list, were brought up to date the same day, after ADR 0062 was built. Two more audits by readers
who had not written the code followed that day (the second and the third, named in the rows);
the rows they judged are as they left them at commit `c54b2bb`, with what was built on their
lists since said in the evidence.

How to read the verdicts:

- `met` — the capability is here, as the old one was.
- `met differently` — the user or the application gets the same outcome by another mechanism.
- `replaced by design` — the owner decided not to reproduce it (own document model, own plugin
  API, own server, a one-time move of the data). The pointer says what stands in its place; the
  last column says what the replacement does not give.
- `partly` — some of it; the last column says which part is missing.
- `not met` — nothing here does it.
- `application side` — it can only live in CLM; the pointer names the hook that serves it.

Nothing in CLM itself uses this editor yet (`integrations/clm/README.md`). Every `met` below means
"the editor can do it", not "CLM does it".

## Document model and compatibility

| Item | Verdict | Evidence | Missing |
| --- | --- | --- | --- |
| Load every node with its attributes, tolerating missing and unknown ones | `replaced by design` | `products/clm/import/src/lib.rs` reads every node kind of Part 1.2; 32 tests in `import/tests/import.rs`; 244 local documents | Unknown attributes are dropped, not kept. An unknown node is counted in `Report::left_out` and only its inner blocks are kept. `codeBlock.language` is lost. Only a field's `description/settings/reference_id` and a clause's `variants/explanation/contentHash/variantCount/isDefaultVariant` ride along untouched (`field-data`, clause `data`) |
| Load every mark; `link` and `textStyle` attributes as free-form strings | `replaced by design` | `Writer::look` in the import | A link keeps `href` only, and only `http(s):`/`mailto:`; `target`, `rel`, `class`, `title` are dropped. Style values are parsed into colours, lengths and one family, not kept as strings. `lineHeight` becomes the block's (the tallest said) |
| Global attributes `id`, `textAlign`, `dir`, `dirLocked`, `indent`, `anchorId` | `replaced by design` | import: `id` → the block's `ref`; `textAlign`, `dir`, `indent` read | `anchorId` is lost. `dirLocked` is not read: a stored `ltr`/`rtl` comes over as a set direction. `ychange` has no like and needs none |
| Document attributes `pageLayout`, `floatingImages`, `blockVariables`, `dir`; change signal | `replaced by design` | import tests `the_sheet_the_old_document_said_comes_over`, `fields_that_floated_over_the_page_float_from_the_first_block`, `pictures_kept_in_the_document…`; `set-page`; `view.onChange`; the server's POST to the application (ADR 0033) | Cover fields (`surface: 'cover'`) are left out and counted |
| Two document kinds: text and imported PDF | `met differently` | `profile: 'pages'` (`shell/mount.js` `PROFILES`); import test `a_contract_that_is_pdf_pages_is_a_block_a_page_with_its_fields_on_them` | The profile is kept by the browser only; the server does not refuse what it forbids |
| Seven base profiles, host derivations, replace-by-name merging | `met differently` | `PROFILES` `full/text/plain/pages` and `without: [...]` (ADR 0054); `engine.keep_quiet` | Four profiles, not seven. Plugins are quieted, never replaced by a host's own. Not enforced on the server |
| Legacy shapes accepted or migrated | `met` | base64 `src` (`picture_bytes`), `choice`, real `colspan/rowspan/colwidth`, cells without attrs, `rm*` merges and continuation rows (`joined_rows`), `settings.relativeXPct…` all read; a block image floats where it said or stands in a paragraph set as it says; a `variable` that said `display: 'block'` with a place floats there | `reversed_y` is not read |
| Deterministic JSON serialisation for change detection and hashes | `replaced by design` | state hash and visible hash (`crates/model`), `seq` in `GET /v1/docs/<doc>` | CLM's own JSON hashes have nothing to hash; it must use `seq` |
| JSON shape unchanged for the 45 PHP consumers | `replaced by design` | `POST …/ask`, `…/run`, `GET …/text`, `…/html`; `integrations/clm/php/EditorServer.php` | There is no way back to the old JSON. Every PHP consumer has to be rewritten against the server's calls. This is the largest piece of CLM work |
| Stable unique block ids, `data-id`, regenerated on paste | `met differently` | `ref` on text blocks (`set-ref`), and every block's own `id` told by `ask('blocks')` and taken wherever a `ref` is (`a_block_nobody_named_is_known_by_its_own_id`); fields and clauses have names of their own, made new on paste | Table parts, pictures and line breaks have no name. No DOM, so no `data-id` |
| HTML clipboard parity (`span[data-type="variable"]`, …) | `replaced by design` | `shell/clip.js` carries objects and blocks as `data-ed-object` / `data-ed-block`; tests `a_field_brought_as_itself…`, `a_clause_brought_as_itself…` | HTML copied from the old editor is not read as fields or clauses (no `data-type` reader in `clip.js`) |
| Empty-document constant; headless JSON → HTML and → text | `met differently` | `Engine.blank()`; `view.html()`, `view.text()`; server `/html`, `/text` (`a_contract_is_handed_over_as_its_words_and_as_html`) | Works on a stored document, not on JSON handed in |

## Text and formatting

| Item | Verdict | Evidence | Missing |
| --- | --- | --- | --- |
| Bold, italic, underline, strike, code, link, colour, font, size, line height | `met` | `plugins/marks` (12 commands), `set-line-height`; autolink and paste-over-selection in `docs/usage.md` and `shell/editor.js`; `shell/toolbar.js` | Fonts are the families the application loads; unknown families fall back in order, there is no snapping to a list of 27 or to 14 sizes |
| Paragraph, headings 1–6, blockquote, code block, rule, hard break | `met differently` | `plugins/heading`, `quote`, `rule`, `insert-line-break`; ADR 0048 | Code is a look of text, not a block with a language |
| Alignment on paragraphs and headings | `met` | `set-align` (`start/center/end/justify`) | — |
| Indent 0–7 at 2 rem | `met differently` | `set-indent` in lengths; Tab at a block's start | No eight fixed levels |
| Bullet and ordered lists, `start`, `type`, Tab nesting, list keys | `met` | `plugins/list`; `keys_in_a_list_end_it_take_the_label_away_and_carry_it_on` | The old `orderedList.type` is not read by the import (the old UI never set it) |
| Per-block direction with detection, lock, defaults | `met differently` | `set-direction`; a block that says none goes by its letters (`latin_starts_at_the_left_edge_and_arabic_at_the_right`); sheet side from the page | The old defect is not reproduced; stored `dir` values that carry it come over as set |
| Markdown-style input rules, on Enter too; stock paste rules | `met differently` | ADR 0037; `a_marker_and_a_space_typed…`, `signs_typed_around_words_give_them_a_look`, `three_dashes…`; `[ ]` and `[x]` start a task; lines pasted as words that each start as an item does are a list (`listed` in `shell/editor.js`, a browser check); the same rules at the key that ends a paragraph, `+` for a dot, spaces before a marker, `__`/`_`; several pasted lines get their links and looks | No code fence and no `![]()` picture rule: there is no block of code here (code is a look of text). A rule is made by three dashes at once, and by three stars or low lines with a space or the key that ends a paragraph after them. Pasted words with a tab, two spaces together or an empty line between lines go in as they were written, without looks or links. Looks and links are made of words pasted as words alone, not of HTML that is pasted; `>` starts a quote in an empty paragraph only |
| Trailing empty block; emptied block reset to default | `met differently` | `a_table_that_ends_the_document_has_a_paragraph_after_it_to_write_on_in`; `the_erase_key_makes_a_title_a_paragraph…` | — |
| CSS rendering contract (App. B §5) | `partly` | ADR 0049, ADR 0051; `blocks_stand_and_are_set_as_the_old_style_sheet_had_them`; `import/examples/drift.rs`, run again on 2026-11-13; run again on 2026-11-13 from measurements taken anew (kept outside the repository, with the command that takes them): 1,140 of 1,317 blocks on their old page | Of 1,317 measured blocks 1,140 stand on their old page once the families the contracts name are set as the measuring browser set them and the document's pages end loosely, as the old pages did (`page-ends: loose`, which every document that comes over says; without it 1,044). The rest: three of the twenty contracts measured are one long document, whose pages shift by a line here and there where words break otherwise (the measuring browser rounded letter widths to whole pixels); one document has a table whose row of one cell the old page drew as narrow as its first column; three have a table Word fixed to the page, which stands in the text here |

## Variables

| Item | Verdict | Evidence | Missing |
| --- | --- | --- | --- |
| Nine types with per-type settings, sizes, resize, auto-size | `met differently` | `field::KINDS` has the nine; `set-field`; `field::usual` gives each kind its size where none is said; the shell's corner follows the old rules (a date no taller, a stamp and initials in their shape, at most 600 by 450 points) | No auto-size written back: an empty box grows to hold its name as it is drawn — but a signature's, initials' or a stamp's name is fitted to its box instead, no larger than 12 points —, and a filled one flows (ADR 0063). The limits are the gesture's, not the command's |
| Inline atom: chip when empty, wrapping text when filled | `met` | `a_field_is_a_box_in_its_line…`, `a_field_its_writer_filled_is_words_in_its_line_that_go_on_over_lines_with_it` (ADR 0063) | A field a party fills stays a box when filled, as the old assigned chip did |
| Block (floating) and cover variables | `met differently` | `field-x`/`field-y`; `a_field_that_floats_takes_no_room…`; what floated over the old pages lands on the page and at the place it stood (`fields_that_floated_over_the_page_float_from_the_first_block`: a field far down, one with the page the old editor wrote for it, blocks from the right) | A thing that floats belongs to a block, as in Word, and goes with it: the old place from the page's corner is read once, when the document comes over. Fields of the cover are the application's, with its cover (ADR 0032): the old editor's own overlay drew them outside the editor too; they are counted as left out and had with `ed_clm_import::cover_fields`, and an overlay over the cover is placed by `view.top(-1)` |
| The ten variable commands | `met differently` | `insert-field`, `set-field` (`x`,`y` to float, none to stand in line), `remove-field`, `settle-fields`; copy and paste of a field | No cover command. No untracked or history-skipping update (none is needed: places are not stored) |
| Palette drag and drop with intent ghost and modifiers | `met differently` | `DRAGGED`, `view.putAt`, `droppable`, Shift turns inline into floating (`shell/editor.js`) | A caret shows the target, not a ghost of the intent. No Ctrl modifier. Table-cell-aware placement: not determined |
| Writing style from toolbar to variable | `met differently` | A field is a character and carries looks like any text; the import carries the old `settings` looks | — |
| Modes edit / sign / export / review; `fillableIds`; fill in a read-only editor | `met differently` | Seats `party:<name>`, `reader` (ADR 0022); `a_party_seated_to_sign_fills_its_own_fields_and_nothing_else`; `"clean": true` for export | — |
| Dates Gregorian and Hijri; choice join and "other" | `met` | `a_field_of_dates_shows_its_date…`, `a_date_of_the_hijri_calendar_and_a_choice_of_the_filler_s_own_words_are_taken`, `a_field_of_choices_is_filled_only_with_what_may_be_chosen` | A Hijri date is checked to 12 months of 30 days, not against the calendar |
| Signature, stamp, initials with sign dialog and composed images | `application side` | `view.onField` / the element's `field` event; `set-field` with the picture's address; `POST …/pdf` with `pictures` | The dialog, the composing and the files are CLM's. Aspect lock for stamp and initials: not determined |
| Measured positions written back; block variables anchored without drift | `met differently` | Places come from layout and are never stored; `a_field_that_floats_keeps_its_place_by_its_block_through_changes` | — |
| Page-relative geometry at send time | `met differently` | `ask('fields')` in the browser and over HTTP: `page`, `x`, `y`, `width`, `height` in 1/64 point; `the_layout_says_where_each_object_of_the_text_stands` | Pages are counted from 0 and no fractions are given; CLM computes them |

## Clauses

| Item | Verdict | Evidence | Missing |
| --- | --- | --- | --- |
| `clause > clauseTitle + clauseBody` with 13 attributes, variants and explanation kept | `replaced by design` | A title block and blocks that name their clause (ADR 0016); import `clauses_come_over_as_a_title_and_blocks_that_say_their_clause` | Variants and the explanation document are kept as opaque `data` for the application; the editor itself knows the explanation as plain words only |
| Global numbering in `order`, skipping unordered and rejected | `met differently` | Counted by `labels`, never stored; `a_clause_is_a_numbered_title_and_the_blocks_that_say_they_belong_to_it` | Nothing stores `order` for PHP to read |
| Variant switch/add/reorder, optional, hidden title, library insert, unwrap, five modes | `met differently` | `set-clause`, `set-clause-wording`, `view.putClauseWording`, `insert-clause`, `unwrap-clause`; `a_clause_is_shown_without_its_title…`; `ask('clauses')` tells the clause's `data` — the wordings the old editor kept, each with `html` — and `view.clauseHtml(id)` reads the body with its looks (a browser check) | Adding and reordering variants and the library panel are CLM's (they were in its Contracts module). Modes are seats and profiles, not five clause modes |
| A clause that may be left and is not decided yet shown as its title alone, faint, until a viewer opens it; per viewer, never stored | `met differently` | `view.fold(id, true \| false)`, `view.folded()`, `folded` in `ask('clauses')`, `foldsChanged` in `onChange` (ADR 0064); `a_clause_folded_in_a_view_is_its_title_there_and_whole_in_the_document`, `what_the_user_does_to_a_folded_clause_opens_it_first`; `a_table_among_the_blocks_of_a_folded_clause_is_folded_with_them`; twelve browser checks (`fold_checks`) | Which clauses start folded, and the control beside the title, are CLM's (three lines, `docs/usage.md`). Folds are not kept over a reload |
| A table or a clause inside a clause's body is the clause's: left out of the signed file with it, removed, folded, read and put back with its wording | `met differently` | Tables say their clause, `clause::body` (ADR 0016, added 2026-11-14); `the_file_to_sign_is_without_the_tables_and_the_clauses_inside_a_clause_that_was_left`, `a_table_made_in_a_clause_is_the_clause_s_in_all_that_is_done_with_the_clause`; `clause_table_checks` in the browser | No box around the clause: a table made right after a clause's last block, with the caret in that block, is the clause's (as it was in the old body). Documents moved earlier: a table that stood last in a body says no clause until moved again |
| Enter in title → body; Backspace in empty title | `met` | ADR 0016; `the_erase_key_makes_a_title_a_paragraph_and_takes_an_empty_clause_s_title` | — |
| Decision on nested clauses and stray titles | `met` | Import: a clause inside another is a clause of its own; a stray title is a paragraph; a second title is counted as left out | — |

## Images

| Item | Verdict | Evidence | Missing |
| --- | --- | --- | --- |
| Inline image: sizing, locked-aspect resize, lock, crop and re-upload, authenticated loading, export | `met` | `set-image-size`, `set-image-lock`, `view.cropPicture` → `upload`, `resolve` option, `POST …/pdf` with `pictures`; `a_picture_that_is_kept_as_it_is…` | — |
| Floating images: coordinates, clamping, drag, lock, conversion, z-order and wrap | `met differently` | `set-image-place`, `set-image-wrap` (ADR 0058), dragged by the mouse | Floats from its block, not the container. Per-page clamping and an explicit z-order: not found |
| Upload on pick, paste, drop; re-upload of external images; drop → floating | `met` | `view.insertPicture`, `upload`, `dropFloats`; pictures of pasted HTML handed to `upload` (`keepPasted`, `keeps`) | A picture another site will not let the page fetch stays at its address |

## Tables

| Item | Verdict | Evidence | Missing |
| --- | --- | --- | --- |
| Insert, add/delete/duplicate/move rows and columns, header toggles, clear, delete | `met` | 26 commands in `plugins/table`; `a_row_and_a_column_are_made_once_more_and_moved_a_place`; `set-table-titles` (`row`, `column`) | — |
| Percentage widths, interactive resize, RTL, `locked` | `met differently` | `set-column-width` in lengths, a column's edge dragged, `set-table-side`, `set-table-lock` | — |
| Merge and unmerge; both encodings readable | `met` | `merge-cells`, `split-cell`; import `cells_merged_the_old_editor_s_own_way…`, `cells_that_lay_over_others…` | — |
| Cell and header background, border colour, vertical align, row align, direction | `met` | `set-cell-fill`, `set-table-lines` (`color`), `set-cell-align`, `set-align`, `set-table-side` | — |
| Cell selection, Tab with row append, arrows, right-click | `met` | ADR 0043; `the_tab_key_goes_from_cell_to_cell_and_makes_a_row_after_the_last`, `what_is_picked_across_cells…` | Right-click keeping what is picked: not checked |
| Row unbreakable; cells taller than a page; repeated headers | `met differently` | Rows split cell by cell; `set-rows-whole` (set by the import); `the_rows_at_a_table_s_head_are_shown_again…`; old continuation rows rejoined | — |
| Row/column handle UI geometry from layout | `met differently` | `ask('cells')` with boxes; column edge and row line dragged; rows and columns made, moved, made once more and taken away from the right-click menu | No handles of their own on the pages: the list at the mouse does it, as in Word |

## Pages

| Item | Verdict | Evidence | Missing |
| --- | --- | --- | --- |
| A4 portrait/landscape, margins 38–200 px with presets, live re-pagination, brand default | `met differently` | `set-page`; `shell/ruler.js`; `the_document_says_what_sheet_it_is_written_on` | The 38–200 clamp, the presets and the brand default are CLM's to apply |
| Page model; identical breaks in editor and export | `met` | One layout engine for screen and PDF; the gap is the view's only (`view.gap`) | — |
| Line-level breaks; whole-unit moves | `met differently` | `crates/layout`; widows, orphans and keep-with-next are added | Breaks therefore differ from the old ones on purpose |
| Page count, page and gap rects, "settled" promise, repagination notice | `met` | `view.state.pages`, `view.top(page)`, `pageWidth/pageHeight`, `view.spot`, `view.state.complete`, `await view.whenComplete()` | Listeners are told when the layout going on by itself adds pages or ends (a browser check); the promise is resolved when every page is made |
| Letterhead, cover, backdrops, pages panel with thumbnails and outline | `met` | `backdrop`, `cover` (ADR 0032), `view.thumbnail`, `view.revealPage`, `ask('titles')` (clause titles are titles: `plugins/clause` `r.title`) | The panel itself is CLM's |
| Zoom steps, fit-width, pinch/wheel, persisted | `met` | `view.setZoom`, `view.fitWidth`, wheel, pinch, keys | Remembering the preference is CLM's |
| Imported-PDF mode: page aspect, rotation, lazy raster, overlays | `met differently` | `profile: 'pages'`; fields at their shares of the page; a sheet of the file's own size (`pdfSheet`); a page of another size or turned a quarter (`pdfSheets`, a page each) is shown whole in its own shape, fitted to the sheet, its fields at their shares of it | On the screen the document has one sheet, and a page of another size or turned a quarter is shown whole, fitted to it; in the file made of the document every page is as large as the file's own page was (`page-sheets`; `a_contract_that_is_a_pdf_comes_out_a_page_for_a_page_as_large_as_its_own`). The application rasters the pages, when it likes. The pictures of pages drawn on the screen are all kept while the document is open |

## Editing surface and UI hooks

| Item | Verdict | Evidence | Missing |
| --- | --- | --- | --- |
| Slash palette, shared tree for `+` and right-click, per-profile exclusions | `met` | `shell/menus.js` (`SLASH`, `CONTEXT`, `ENTRIES`); `menu_checks` in `tools/web/test.py` | Field entries are added by CLM |
| Text and image bubble menus | `met` | `PICKED`, `PICTURE` in `menus.js` | — |
| Block gutter: hover, add and options menus, drag, move, delete | `met` | Grip and `+` (`showGrip`, `onPlus`), a press on the grip lists what can be done with the block (`onGrip`, `BLOCK`), `move-block-up/down`, `move-block`, `remove-block` by `ref` or `id` | — |
| Toolbar commands with `isActive`, `getAttributes`, `can()` | `met` | `view.look()`, `view.can()`, `shell/toolbar.js` | — |
| Placeholders on empty blocks; `is-empty` classes | `met differently` | `placeholder`, `hint` (drawn on the page) | Words only; no HTML or component, no classes |
| Live-template sessions | `met differently` | `view.stops([{ ref, from, to }])`: Tab and Shift+Tab through the places, later places moved along by what is typed (`app_checks` in `tools/web/test.py`) | The places are given by the application as block and offsets; nothing in the document marks them |
| Caret scroll margin; suppressible scroll-into-view | `met` | `reveal()` keeps 24 px; `view.run(name, args, { still: true })` does not scroll | — |
| Keyboard shortcuts | `met` | "Keyboard" in `docs/api.md`; `keyDown` in `shell/editor.js` | Not checked key by key. Mod-Shift-V is "paste words alone" here |
| Drop cursor, gap cursor, node selection | `met differently` | `showDrop`; a picture or a field picked by a click | A gap cursor is not needed: every place is text |
| Read-only editors that accept programmatic transactions; `setEditable` | `met` | `view.setEditable`; `view.run(name, args, { force: true })` writes while it is off | — |

## Plugin and extension API

| Item | Verdict | Evidence | Missing |
| --- | --- | --- | --- |
| Extension authoring surface | `replaced by design` | `Registrar` (`crates/api`, `docs/plugins.md`, ADR 0002) | Plugins are Rust, built into the engine. CLM cannot add one from JavaScript |
| Plugin hooks; runtime register/unregister | `replaced by design` | `before`, `filter`, `normaliser`, `state`; in the shell `view.onKey`, `onLink`, `onField`, `droppable`, `upload` | No hook for the application on paste, drop or click of text; only `keep_quiet` at mount, nothing at runtime |
| Decorations: inline, node, widget | `replaced by design` | `view.mark(group, [{ ref, from, to, color }])` (ADR 0027), `lays_over`, `furniture` | Colour over text only. No widget, no hidden range with a replacement, no decoration of a whole node |
| Vue node views | `replaced by design` | Pages are canvases; CLM overlays its own elements from the boxes `ask()` gives | No component inside the document |
| Transactions, steps, mapping, `setNodeMarkup`, selection types | `replaced by design` | `Tx` in Rust; from JavaScript only commands | No replace/insert/delete by position from the application |
| Commands with chaining and `can()`; the 102 commands | `replaced by design` | `view.run`, `view.can`, `view.together`; 110 commands in `docs/commands.md` | No one-to-one table from the 102 old names; every call site is rewritten |
| Editor members and events; storage; custom events | `replaced by design` | `view.onChange`, `onFocus`, `onPeople`; the element's events (`shell/element.js`) | — |
| Geometry API | `met` | `view.spot`, `view.state.caret`, `fieldAt`, boxes in every `ask()` answer, `ask('blocks', { ref, offset })` for a place inside a block | — |
| NodePos-style queries | `replaced by design` | `ask('blocks' / 'cells' / 'fields' / 'clauses' / 'titles' / 'images' / 'comments')` | — |
| Text extraction with separator and leaf callback | `met differently` | `view.text({ between })`, `/text`; `ask('blocks')` for each block's own words | A field is its shown words; no callback per leaf. The old review anchors' exact strings are not reproduced |

## Review and AI

| Item | Verdict | Evidence | Missing |
| --- | --- | --- | --- |
| Note anchoring with fuzzy re-resolution; highlight tiers; click-to-pick | `met differently` | Comments are ranges on characters (`plugins/comment`, ADR 0039); `view.mark` with `view.onMark` for a press on a mark; `view.find` + `pickFound`; `add-comment` with `ref` and `quote` (with `before`, `after`, `near`) finds a note kept by its words again in its block, or wherever in the document they went — also over HTTP, with no caret; an anchor (`add-anchor`, ADR 0076) carries only the application's thread, is told detached with its kept words once they are gone and is never put on other words, looking elsewhere only to bring notes over and only where one block alone holds them; each comment tells where its words stand, a press on them is told (`view.onComment`), and one is shown stronger (`view.showComment`); a quote that read over a field is found over it, lines of several blocks from wherever they start, words around that are only like those said | A note is a range on characters and stays on them by itself; finding kept quotes again is for the move, which CLM runs. Colours of the application's own are laid with `showComment`, not three fixed tiers; a quote that was kept cut short says its `length` |
| Constrained reviewer editing; before/after rows for the PHP splice | `replaced by design` | Seats `suggester` and `commenter`; suggestions as records (ADR 0038) | Frozen structure, forced plain paste and the undo floor are not reproduced. CLM's review-edit rows and PHP splice have no counterpart: that workflow is rebuilt on suggestions |
| Creator preview and track modes; gutter marks | `met differently` | Suggestions drawn in their maker's colour, removals struck; `mount({ snapshot, against })`; `view.asIfAnswered(true \| false)` for a look at the document with every suggestion taken or left | The look is a second, read-only editor the application mounts. No gutter marks |
| Field suggestion → variable; review versions | `application side` | `insert-field`; `mount({ snapshot, seat: 'reader' })` | — |
| AI block operations, agent blocks, analysis marks, chat highlight, batch, lock, scroll pinning | `met differently` | `write-block`, `add-block`, `remove-block` by `ref` (also over HTTP), `view.bring(html, { after, ref })` and `paste` with `after` for titles, lists and tables added after a named block, `view.mark`, `view.together`, `setEditable` | Changes are made in the browser, as the old editor made them; over HTTP content of other kinds is `paste`'s named values, not HTML. No undo payload: `htmlOf` before and `replaceWith` after stand in for it. The gutter and turning agent blocks into content are CLM's |

## Collaboration and persistence

| Item | Verdict | Evidence | Missing |
| --- | --- | --- | --- |
| Read stored Yjs state | `replaced by design` | The move reads the JSON only (`ed-clm-migrate`, ADR 0020) | Yjs state and its `users` / `brandPage` roots are not carried at all |
| Seed from JSON when state is missing | `replaced by design` | `ed-clm-migrate`: once, never over a stored document | — |
| Stored JSON authoritative over Yjs | `met` | Same: JSON is the only source | — |
| Transport, or a replacement for all clients at once | `replaced by design` | `bindings/server`, `shell/sync.js`, passes (ADR 0013, 0023) | — |
| Awareness, remote carets, presence | `met` | `view.people()`, `onPeople`, carets by name (ADR 0025); `where_each_one_is_goes_round_the_room_and_is_not_kept` | — |
| Collaborative and plain undo | `met differently` | Undo by id per user (`Session`); typed letters are one step | A depth of 100 and the 500 ms window: not determined |
| Persist JSON and binary per save; autosave, beacon, status machine, offline read-only | `replaced by design` | Every commit is stored before it is answered; `link.onState`; the application is told of changes (ADR 0033) | CLM holds no copy of the content. A cut-off page keeps writing and sends later, it does not go read-only |
| Conflict protocol; permission loss | `replaced by design` | The sequencer; `POST …/seats`, `onSeat` (ADR 0045) | — |
| Version list, compare, restore | `met differently` | `link.versions/saveVersion/version`, `view.compare`, `view.differences` (what was written says whose writing it is and what was taken out who took it out: `actor`, read against `writers` of `GET /v1/docs/<doc>`), `view.restoreTo`, `POST …/restore` | Versions saved here are compared by what was written and taken out (who did each is told). Versions the old editor stored come over as documents of their own, and two documents that share no history are read against each other by their words: what went is put in again as it was — its kind, its settings, its looks, its fields — where it stood; a block that reads the same is told where its kind, its settings or its looks are others — its name and the room before it are no difference — (`two_documents_that_share_no_history_are_read_against_each_other_by_their_words`). A removed table row is shown under its table, not as a row in it |
| Non-collaborative embeds with JSON-only state | `met differently` | `mount` without `server`, starting from `snapshot`; `view.snapshot()` takes the document out as bytes | Bytes of this editor, not JSON |

## Import, export, signing

| Item | Verdict | Evidence | Missing |
| --- | --- | --- | --- |
| Accept the Word importer's output | `met` | The import reads `lineHeight`, data-URI block images, `textAlign: null`, doc `dir`, `colspan/colwidth/dir`; `PUT /v1/docs/<doc>` with `{"import": …}` makes a document of it | `anchorId` is lost. `view.bringWord` reads a `.docx` in the browser besides |
| Accept the PDF importer's output | `met` | `a_contract_that_is_pdf_pages_is_a_block_a_page_with_its_fields_on_them`, `…_of_another_size_is_set_on_a_sheet_of_that_size`; `PUT … {"import": …}` | The application adds `pdfSheet` to the JSON: the old JSON never held the pages' size. One size for all pages |
| Headless PDF render with cover, letterhead, values, appendix, readiness | `met differently` | `GET/POST /v1/docs/<doc>/pdf` (`cover`, `backdrop`, `pictures`, `clean`, `values` for one file, `appendix` pages after the last); no browser, so no readiness signal is needed | The appendix pages are pictures the application makes; the server writes no words of its own into them |
| Identical page breaks and boxes in editor and PDF | `met` | One engine; `shaping_of_a_fixed_text_has_not_changed` natively and in wasm | The server must hold the same font files |
| Field geometry in PDF points | `met differently` | `ask('fields')` in 1/64 point from the sheet's top left | CLM adds the cover offset and flips the origin. The PDF itself has no form fields |
| Fonts for every family; font usage per document | `met differently` | The server's fonts directory; `fonts` at mount; `ask('fonts')` tells the families the text says | CLM must supply all its families to both |

## Read surfaces

| Item | Verdict | Evidence | Missing |
| --- | --- | --- | --- |
| Signing page | `met differently` | `party:<name>` seat, `onField`, `ask('fields', { waiting: true })` in reading order | — |
| Review page, template preview, clause previews, admin editors | `application side` | Reader seats, `snapshot` mounts, `profile` | The Filament and clause editors need a room each (see non-collaborative embeds) |
| Email HTML for message documents | `met differently` | `GET …/html`: every look is written on its own element (`style="…"`), which is what an e-mail reader keeps | The page around it — widths, a footer — is the application's |
| Plain text and outline | `met` | `GET …/text`; `ask('titles')` | — |

## Tests to carry over

| Item | Verdict | Evidence | Missing |
| --- | --- | --- | --- |
| PDF accuracy suite as acceptance tests in CI | `met differently` | `cargo xtask pdf-test` (27 checks) and `docx-test`, both steps of `.github/workflows/ci.yml`; `a_contract_that_is_a_pdf_comes_out_a_page_for_a_page_as_large_as_its_own` and `a_picture_behind_every_page_and_a_cover_before_the_first_are_in_the_file` in `products/clm/server/tests/print.rs` (the old suite's cases about pages: one for one, not made smaller, a cover before them, a picture behind them; a page whose picture was not sent is refused); `import/examples/drift.rs` | The workflow's PDF and Word steps ran and passed on GitHub on 2026-11-13. The drift measure is no part of CI: it needs the old editor's measurements, which are not in the repository. Rows to a page are checked between this editor's screen and its file (`a_long_table_has_the_same_rows_on_each_page_of_the_file_as_on_the_screen`), not against CLM's old counts |
| Server position math, version conflict, page layout, export injection, import | `application side` | Engine-side likes exist (`the_layout_says_where_each_object…`, `the_application_saves_versions…`, `import.rs`) | The PHP tests are CLM's to rewrite |
| Review edit and note suites | `met differently` | `the_old_editor_s_review_cases_hold_for_suggestions_and_comments` in `bindings/wasm/tests/session.rs`: the suites' cases that are about the document — a change keeps the looks and the fields around it, two reviewers on one paragraph, words only added or only taken out, a paragraph cut and joined again, a field taken out with its words, a note that stays on its words, a note over words a reviewer changes, a note across paragraphs | The old edits were a paragraph's text before and after; here they are the stretches written and taken out, so the cases are told in those terms. The cases about CLM's own side — who may answer, mail, versions sent, panels — are CLM's to keep when it moves Also `a_reviewer_s_changes_to_fields_lines_and_items_are_answered_and_taken_back`: a field's name suggested, taken, left, and the decision taken back; a new line in a paragraph; an item of a list cut in two. A field's kind and party suggested in one change, and changes in two cells of a row answered each by itself, are told there too. **A second audit (2026-11-13)** asked for these cases; they are told now, in this editor's own terms |
| New tests for uncovered areas | `met` | `crates/engine/tests/layout.rs`, `sim.rs` (`replicas_converge`), paste tests in `pages.rs` and `session.rs`, direction tests | Yjs decoding is not tested because it is not done |

## What stands between this editor and replacing the old one

Visible to a user, or blocking the move of CLM, most important first:

1. **CLM is not changed at all.** The 45 PHP consumers of the JSON, the panels, the dialogs, the
   seats and the move of production's contracts are all still to do; there is no way back to the
   old JSON, so they cannot be done one by one behind a compatibility layer.
2. **The review workflow has no counterpart.** Old notes are not moved; reviewer edits recorded as
   before/after rows, the PHP splice and the preview mode are replaced by suggestions and comments,
   and nothing ports the old rows or their tests.
3. **Old versions and Yjs state are not carried.** A moved contract starts with no history.
4. **A PDF contract has one sheet**: A4, or what the application says with `pdfSheet`; pages of
   other sizes are said with `pdfSheets` and fitted to it, whole,
   when it sends the old JSON (`PUT /v1/docs/<doc>` with `{"import": …}`, or `ed-clm-migrate`).
5. **Editors without a room save bytes, not JSON**: `view.snapshot()` and `mount({ snapshot })`.
   The Filament and clause editors keep those bytes where they kept JSON.
6. **The signed PDF has no form fields** to fill in a PDF reader. (Values are filled for one file
   with `values`, and the validity pages come after the last as pictures: `appendix`.)
7. **Fields of the cover** are the application's to draw on its cover (`view.top(-1)` is where
   the cover's sheet starts); the import hands them over.
8. Notes, AI findings and search rows are kept against a block's `id` (every block has one) or
   the name the application gave it; the rows CLM holds today name the old ids, which come over as
   `ref`.
9. **Pages do not all stand where they stood**: 1,140 of 1,317 measured blocks do, with the fonts the
   old page used; the application must give those fonts at the weights it showed them in.
10. **A PDF contract whose pages are not all one size** has them fitted to one sheet on the
    screen; the file made of it has each page at its own size.
11. Smaller things a user would meet: lost `anchorId` and link `title`.

Not visible to a user and not blocking:

- Profiles are four and are not enforced on the server.
- The drift measure is not part of any command that is run as a whole (`cargo xtask all` runs the rest).
- Unknown attributes of old nodes are dropped.

Not determined, and why: table-cell-aware drop of a field, aspect lock of stamps, right-click
keeping what is picked, undo depth, rotation and rastering of PDF pages — each needs the browser
run or a longer read of `shell/editor.js` than this pass gave it. Figures quoted from the docs
(244 documents; check counts) were not re-run by the first audit; the drift measure was run again
on 2026-11-13 and its figure in the table is that run's.

## Tally

103 items: `met` 33, `met differently` 43, `replaced by design` 22, `partly` 1, `not met` 0,
`application side` 4.
