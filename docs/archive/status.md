# Status

Updated 2026-11-14 (sixth pass; a clause folded in one view, a table of one cell kept through HTML and looks read from a pasted style sheet since). Stage numbers are those of the methodology.

## Stage 1 — core

| Part of study file 10 | State | Proved by |
| --- | --- | --- |
| §3.1 tree, text runs, tombstones in place, grids | built. Grids: rows and columns with ids, cells by (row, column) created on first write with derived ids, regions for merged cells. Missing: inline atoms, stories, parts, line attributes, `MoveLine`; grid totals are recomputed over all cells on each change inside the grid | `crates/model/tests/oracle.rs` and six table tests, 13 planted bugs caught |
| §3.2 ids, UUID form | built, with derived ids computed with BLAKE3; `ext_ids` and fork missing | `crates/base` property tests |
| §3.3 element index with order keys | built | `Document::check`, called after every operation in the tests |
| §3.4 anchors | `Elem` and `Start` anchors; `anchor_at` and `anchor_offset` convert to and from UTF-16 offsets in a text container; `position` gives any anchor a place in document order, across blocks and table cells. Missing: selection | oracle test, `positions_compare_in_reading_order`, 5 planted bugs caught |
| §3.6 operations | `InsertText`, `InsertNode`, `Delete`, `Restore`, `Split`, `Merge`, `Move`, `SetAttr`. `SetProps`, `SetPropsOn`, text properties with inheritance. `SetKind`. Grid, range and suggestion operations are listed in their own rows. Missing: `MoveLine`, parts, `Exec` | oracle test, 29 planted bugs caught |
| §3.7 split, merge, tombstoned blocks | built | oracle test, `undoing_a_merge_restores_the_same_block_in_its_slot` |
| §3.8 server commit | atomic commit, refusal records, idempotent resubmit, policy hook. State hash and visible hash, cached per node so an edit rehashes only the path it copied; the sequencer attaches the state hash to every Nth commit and a replica that disagrees reports `Diverged`. Missing: `Exec`, commit-time normalising, horizon check on submit, durable log | `crates/engine/tests/sim.rs`; hash tests in `oracle.rs` (equal content ⇔ equal hash, cached = recomputed), 14 planted bugs caught |
| §3.9–3.10 client replica, echo rule | built, with `reset` from a snapshot: queued work is replayed and what no longer applies is handed back. Missing: derived change set, offline queue on disk | `replicas_converge`, 8 planted bugs caught |
| §3.11 undo and redo by id | built in `ed-engine::Session` (moves to a history plugin once `ed-api` exists); letters typed one after another are one step (ADR 0006, decision 13). Missing: IME, undo floor, selection, purge fallback | `undo_everything_then_redo_everything` and targeted tests, 14 of 15 planted bugs caught (the survivor only skips a redundant write) |
| §3.13 anchored ranges | built: `PutRange`, `SetRangeData`, delete and restore by id, undo. Ends must be character anchors. Missing: the derived cache of resolved positions, per-kind policy for collapsed ranges | oracle test, `an_id_names_one_thing_only`, `two_changes_to_a_comment_undo_one_at_a_time`, 8 planted bugs caught |
| §3.14 purge of old deleted content | built: every deletion and merge is stamped with its commit number; `Purge { horizon }` is a log entry every replica applies. Ranges on purged text move to the nearest survivor and are marked detached. Missing: durable log and log truncation, undo of something already purged (it is skipped), region corners block purging of their lines | `purge_changes_nothing_a_reader_can_see`, three targeted tests, purges inside `replicas_converge`; 15 of 16 planted bugs caught (the survivor is a tie rule with no visible effect yet) |
| §3.12 suggestions | built, with a different representation from the study (see findings): `OpenSuggestion`, `Suggest`, `Resolve`, `Reopen`, `Retract`; suggestion mode, undo and redo in `Session`. Missing: the per-character index a renderer needs to mark suggested text, grouping, compare as a source of suggestions | `a_suggestion_resolves_to_the_edit_or_to_nothing`, `crates/model/tests/suggest.rs`, `everything_suggested_goes_when_rejected_and_stands_when_accepted`, suggestions inside `replicas_converge`; planted-bug count in the commit log |
| §3.16 permissions and locks | built: `touch` says what an operation would change; `Rules` gives each actor a role (owner, editor, suggest-only, reader) and treats one kind of range as a lock. Missing: node locks (a lock needs at least one character to anchor to), the open list of plugin capabilities, `comment_only`, `fill_only`, `text_only` | `an_editor_cannot_change_what_a_lock_covers` (400,000 cases), `crates/model/tests/locks.rs`, `a_suggest_only_user_cannot_change_the_original`; 27 planted bugs caught |
| Wire and snapshot format (not a section of the study) | built: operations, transactions, commits and whole documents as bytes (`Op::encode`, `Txn::encode`, `Commit::encode`, `Document::snapshot`). Order keys are not written; a document read back gets new ones and has the same state hash. Missing: a format for the principal table, compression, a versioned upgrade path | the reference-model test reloads from a snapshot every 16 steps and carries on; the simulation sends everything as bytes; `damaged_bytes_are_refused_cleanly` |
| Plugin layer (study 06 §3.2–3.4, 10 §3.5, §3.18; ADR 0002) | built: `ed-api` (names and hashed handles, schema rules, registrar and registry, `Tx` builder, commands, normalisers, filters, plugin state) and `ed-engine::Editor` (command pipeline, `can`, selection held by ids, suggestion mode). The server repairs commits with the same normalisers (`Sequencer::with_repair`). `tools/testkit` has six toy plugins whose names come from a seed. Missing: key bindings, input rules, codec registration, typed arguments, undo as a plugin, a generic `replace`, selections across several text nodes, the derived change set | `crates/engine/tests/plugins.rs` (16 tests, 60,000 random cases each for the two random ones), 47 planted bugs, 45 caught and the other 2 caught after adding a test |
| §3.14 durable log (the rest of it) | built in `ed-sync`: `Store` (memory and one directory of files), each commit stored before it is answered, checkpoints that replace the log, reopening from checkpoint plus tail, a torn or damaged tail cut off, `Stale` for a client behind the checkpoint. Missing: the horizon from connected clients, compression, a store on a database | `crates/sync/tests/store.rs` (random restarts, crashes mid-write and checkpoints; a flipped bit anywhere; a directory on disk), `a_client_behind_a_checkpoint_starts_again_and_keeps_its_work`; 15 planted bugs, all caught after two added tests |
| §3.15 history, redline, restore | built: saved versions beside the log (named ones kept, automatic ones skipped when nothing a reader sees changed, pruned by count); `Document::restore_ops` and `Session::restore` (one undo step); `Document::redline` by id. Missing: redline against an unrelated document (by content), redline as suggestion records, a derived read-only document | `restoring_a_version_brings_back_what_a_reader_saw` (content equal after any history, purges included; redline equal to an id-by-id comparison), `going_back_to_a_version_is_one_step_that_can_be_undone`; 17 planted bugs: 13 caught at 1,500 cases, 3 more at 60,000 (they guard rare histories), and one that changes nothing a reader sees (the order check when joining text back is repeated by the check on kept characters) |

## Stage 2 — layout

| Part of study file 02 | State | Proved by |
| --- | --- | --- |
| §3.1 whole-number units | built: `Au`, 1/64 point | no fraction anywhere in `ed-layout` |
| §3.2 the plugin protocol | built (ADR 0003): `Registrar::layout`, `Model::Flow` or a plugin's `BlockLayout` with `prepare` and `fragment`; tokens, fragments, appeal of a break. Missing: the inline protocol (items a text node's children add to a line), min/max content widths, caret and hit testing through pages. Painting is built (`Payload::paint`, `ed_layout::paint`), and so are resources handed to layouts (`Paginator::set_resources`) | `crates/engine/tests/layout.rs` against toy layouts (text by a made-up measure, a box that never splits, a table whose rows split cell by cell) |
| §3.3 tokens and carrying on | built: one call, one fragment; tokens are data and name nodes by id. Missing: repeated content (table header rows) | `pages_after_edits_equal_pages_from_nothing` |
| §3.4 caches | built: prepared results per node by content hash and width, the whole fragment of a node that fits. Missing: min/max cache, re-breaking only the lines an edit touched | `a_small_edit_lays_out_one_page_again` |
| §3.5 page driver, restart, taking over old pages | built: `Paginator::update` and `run(budget)`; the restart page comes from how far each page looked; old pages are taken over at the first equal token after the change. Missing: carry (footnotes, floats, sections), idle slices driven by the shell | the random test: edits with half-finished layouts between them, compared page by page with a layout from nothing |
| §3.6 where a page ends | built in one place (`flow::run`): keep with next, keep together, forced break, widows and orphans (in the toy text layout), no space above the first block. Missing: the one re-run with an early break inside a nested container | ten scripted tests |
| §3.7 termination | built as rules: the first node on a page is placed whatever it says; a node that does not fit and does not say so is moved on; a layout that asks for more pages than the document has nodes and characters is cut off (`Paginator::gave_up`) | `a_box_taller_than_a_page_is_placed_and_layout_ends`, `a_layout_that_ignores_the_room_it_has_is_moved_to_the_next_page`, `a_layout_that_never_finishes_cannot_keep_the_pages_going` |
| §3.8 page-number fields, §3.9 headers, columns, §3.10 real tables, notes, floats, §3.11 real lines | built since, each under its own decision: heads and feet with page numbers (ADR 0019), columns for the whole text (ADR 0055), tables (ADR 0014 and after), notes at the document's end (ADR 0056), what floats (ADR 0033), notes at the foot of their page (ADR 0060). Not built: sections with sheets of their own, a stored record of the pages, the policy kept in the document | the tests named under those decisions |

Planted bugs in layout (`tools/mutants/layout.py`, 32): 30 caught. Two cannot be caught today and are kept
in the list: a page records that it looked at a table's last cell rather than at the table (the same thing
while a change inside a table is reported as a change of the whole table), and the guard that keeps the
shared front and back of two versions from overlapping (a node is in a list once, so they cannot). The
first round caught 20 of 29; the nine that got through led to eleven new tests, to the exact comparison of
versions, to the page limit and to the removal of two checks that could not fail.

## Stage 2 — text

| Part of study file 03 | State | Proved by |
| --- | --- | --- |
| §3.2 the stack | pinned: `harfrust` 0.15.0, `unicode-bidi` 0.3.18, `icu_segmenter` 2.4.0. Outlines are read through the font reader `harfrust` brings (`Font::outline`), so `skrifa` is not needed. `krilla` 0.8.2 writes PDF files (ADR 0012). Not yet: `hypher` | a digest of a fixed text's glyphs and line ends |
| §3.3.1 paragraph preparation and the cluster table | built (ADR 0004): direction, script and font runs with fallback, shaping with context across cuts, clusters with break, space, unsafe-to-break and tatweel-safe marks. Objects in a line are built (ADR 0010). Missing: digit substitution, language tags, reshaping only the dirty part | `crates/text/tests/text.rs`, 40,000 random texts per property |
| §3.3.2 resumable line breaking | built: greedy, per-line room, hanging white space, forced breaks, fixed tab stops, cutting a long word. Missing: hyphenation, shrink, reshaping at a cut, tab stops from the paragraph | `lines_take_all_that_fits` |
| §3.3.3 justification and kashida | justification by widening spaces is built (ADR 0005, decision 15). Kashida is not; the shaper's tatweel-safe mark is kept per cluster | two tests in `products/clm/tests/pages.rs` |
| §3.3.4 caret, selection, hit testing | built: caret place and click, both sides of an offset, inside ligatures. Missing: movement by keys, selection rectangles | `a_click_and_a_caret_agree` |
| §3.4 determinism | whole-number measures by one rounding rule; fonts by digest; the same glyphs, places and line ends natively and in 32-bit wasm | `shaping_of_a_fixed_text_has_not_changed`, run both ways (`cargo xtask wasm-test`) |

Planted bugs in text (`tools/mutants/text.py`, 29): 27 caught. The two that got through change nothing
with these fonts or at all: taking the other of a font's two sets of line measures (equal in both test
fonts), and turning the levels of a line in the opposite order (the turns do not depend on their order).
The long random run (100,000 texts) found what the short one did not: a click on the right edge of a
cluster one unit wide.

## Stage 2 — real text on pages

| Part | State | Proved by |
| --- | --- | --- |
| Text nodes in real lines (study 02 §3.11; ADR 0005) | built: `ed-inline::TextBlock`. The node's visible text and its properties go to `ed-text`; lines are broken at the width with indents; pages take lines by their real heights with widows and orphans. Looks and settings are said by plugins (`Registrar::text_style`, `block_style`, `node_text_style`). Fonts by family with fallbacks, handed to layout as a resource. Missing: justification, tab stops, inline objects, re-breaking only the lines an edit touched | `products/clm/tests/pages.rs` (24 tests), the lines compared with the text engine asked directly |
| Display list (study 02 §3 painting, 06 §3.9) | built: `ed-display` (glyph runs and filled boxes in sheet coordinates, a digest, a byte form of 32-bit words) and `ed_layout::paint`. Missing: a cache per page, sending only what changed, images, borders, selection and caret | `crates/display/tests/wire.rs`; `the_drawing_of_a_fixed_document_is_fixed` |
| Finding text on pages (study 03 §3.3.4, 02 §3.2) | built: `ed_layout::hit`, `caret`, `cover` over a page through `Payload`; `Paginator::caret` and `pages_of`. | five tests in `products/clm/tests/pages.rs`, one against the toy table |
| The view (study 03 §3.3.4) | built: `ed-engine::View` joins an editor and its pages: clicks, caret moves by sign, word, line end, line up and down, document end, with or without picking; the marks of caret and picked text per page. Moves by a page, word and block picking by repeated clicks, a look carried by the caret and the look shown to a toolbar came with the bridge (ADR 0006) | six tests in `products/clm/tests/pages.rs`, one against the toy table |
| Titles (ADR 0007) | built: `plugins/heading`, six levels, kept with what follows; an empty block split off a title is a paragraph (`Registrar::followed_by`). Missing: numbered titles, an outline | five tests in `products/clm/tests/pages.rs`, one through the bridge, three checks in the browser |
| Lists (ADR 0008) | built: `plugins/list` (signs, numbers, Latin and Arabic letters, Roman numbers, numbers of every level as in 2.1.3; levels; a number to start again from) over labels in `ed-layout` (`Registrar::labels`, `Cx::label`), which cost no shaping when they change. Missing: digit policies, user-defined styles, numbered titles, typing a list by its first sign | nine tests in `products/clm/tests/pages.rs`, one in `crates/engine/tests/layout.rs`, the random test, seven checks in the browser |
| Tables (ADR 0009) | built: `plugins/table` over the core's grids: rows split over pages cell by cell, ruled; rows and columns added and taken away; the tab key from cell to cell (`tab`, `back-tab` in the editing plugin); cells merged across and down over the core's regions, with the cells under them not shown (`hidden`, an attribute of the core); columns as wide as they say; a table drawn with all its lines, those between its columns, or none; a colour behind a cell, its content at the top, middle or bottom, a least height for a row (ADR 0018). Missing: repeated header rows, lines and padding per cell, heights by dragging | nineteen tests in `products/clm/tests/pages.rs`, the random test, five checks in the browser |
| Pictures (ADR 0010) | built: `plugins/image`: a picture is one character with three properties; objects in the text engine (`Style::object`); `Item::Image` in the display list, fetched and drawn by the shell. the plugin answers `images` with each picture's box, and the shell resizes one by its corner. Missing: pictures beside the text, moving one that floats by the mouse, uploading | five tests in `products/clm/tests/pages.rs`, the random test, two checks in the browser |
| Fields (ADR 0015) | built: `plugins/field`: a field is one character with its name, kind, value, party and box; drawn as a box with a line of text in it (`Shown::Boxed` in the inline layout), or as a picture when a signature was filled with one; reached by name from anywhere; a field may float over the page from its block's corner, taking no room in its line. a date shown in its field's order and from its side, a file by its name, fields that must be filled, and the fields told to the application when it asks (ADR 0021). Missing: floats moved by the mouse, fields on the cover, choices, the server seating parties (ADR 0022 says who fills what) | ten tests in `products/clm/tests/pages.rs`, one through the bridge, nine checks in the browser |
| Clauses (ADR 0016) | built: `plugins/clause`: a clause is a title of its own kind and the blocks that carry the clause's name; the number before a title is counted, never stored; clauses that are not numbered or were left are not counted; a new line in a title starts the clause's body; unwrap and remove by name or at the caret. Missing: other wordings and the explanation, a hidden title, the body of a clause that was left, the library's panel | two tests in `products/clm/tests/pages.rs`, three checks in the browser |
| A clause folded in one view (ADR 0064) | built: a view folds a clause down to its title by the clause's name (`View::fold`, `Registrar::folds`, `Paginator::set_folded`): the body takes no room on that view's pages and the title is set fainter; the document, the others and every file see it whole; the caret passes over it; what the user does to a folded body opens it first, what the others write in it leaves it folded; a fold follows the blocks that come into its clause and go. `view.fold`, `view.folded()`, `folded` in `ask('clauses')`, `foldsChanged`. a table among the clause's blocks is folded with them, by the rule the old editor's file nests a body by. Missing: a ready control beside the title, folds kept over a reload | one test in `crates/engine/tests/layout.rs` for the pages and one for the view (names from a seed), seven in `products/clm/tests/pages.rs`, one in `bindings/wasm/tests/session.rs`, one in `products/clm/export/tests/export.rs`; twelve checks in `web-test` (also in Firefox and WebKit), one in `sync-test`; 32 planted bugs, all caught |
| The whole body of a clause (ADR 0016, added 2026-11-14) | built: tables say their clause (claimed when made in one, said by the import, written by the export); the body is the named blocks and what stands among them — tables, a clause inside; left, removed, unwrapped, folded, told, picked and written anew as one; the file to sign is without a left clause's tables and inner clauses. (a table of one cell is a table in a wording read back: `a_table_of_one_cell_is_copied_as_a_table_and_words_picked_in_it_as_words`, `one_cell_checks`). Missing: tables of documents moved earlier that stood last in a body | two tests in `products/clm/tests/pages.rs`, one each in the import, export and server tests; six checks in `web-test`; 22 planted bugs (`tools/mutants/clause_body.py`), all caught |
| Rules across the page (ADR 0017) | built: `plugins/rule`: an empty paragraph that says it is a rule, drawn with a line across it (`BlockStyle::ruled`); written into, it is a paragraph again. Missing: thickness, colour, style | one test in `products/clm/tests/pages.rs`, one check in the browser |
| Quotes (ADR 0047) | built: `plugins/quote`: a block of text that says it is a quote, set in with a line down the side its lines start at (`BlockStyle::barred`); made by `toggle-quote`, by `>` and a space, by Ctrl/⌘+Shift+B; a border in Word, one `<blockquote>` in what is copied, and read from what is pasted; the old documents' quotes come over. Missing: one unbroken line down a run of quotes, a quote read from a Word file | one test in `products/clm/tests/pages.rs`, one in `bindings/wasm/tests/session.rs`, one check in the browser |
| Heads and feet of pages (ADR 0019) | built: blocks at the head and the foot of every page, held in the document outside its flow and its text, laid out when a page is drawn; `{page}` and `{pages}` in their text; the text of a page starts under them; pictures that float, pictures carried in the document, pictures of one colour. written in where they stand, with the caret. Missing: another head for the first page or for even pages, sections | four tests in `products/clm/tests/pages.rs`; a stored contract looked at as a PDF |
| Lines on every page (ADR 0011) | built: one line at the head and one at the foot of every page, with the page's number and the number of pages, kept by the document plugin and drawn through `Registrar::furniture`. Missing: heads and feet that are documents of their own, a different first page | one test in `products/clm/tests/pages.rs`, one through the bridge, two checks in the browser |
| Suggestions on the pages (ADR 0038) | built: `plugins/suggest` tells the open suggestions with their words, maker and place and accepts or rejects them, one or all; a session suggests under a name, one suggestion a place; a suggester's page suggests from the start; each maker's colour behind what was written, fainter behind what would go, which is struck through; answered ones told with who answered and when (`all`), opened again (`reopen-suggestion`). Missing: answering in part, a note written with one | one test in `bindings/wasm/tests/session.rs`; two checks in `web-test`, two in `sync-test` |
| Comments (ADR 0039) | built: `plugins/comment` — a comment is a range over its words with who wrote it and what it answers; written about picked text, answered, changed, taken away with its answers, told with where it stands, its words coloured for everyone; a seat that only comments; settled threads kept; comments in the Word file. Anchors (ADR 0076): a range with only the application's thread, the words and seq it was put on, detached once its words are gone and never put on other words. Missing: anchors on a field, a picture or a cell as such | two tests in `bindings/wasm/tests/session.rs`; one check in `web-test`, two in `sync-test` |
| Table head rows (ADR 0041) | built: up to five rows at a table's head shown again at the top of every page the table goes on to, seen and not clicked; the Word file marks them | one test in `products/clm/tests/pages.rs` |
| Cells picked (ADR 0043) | built: between two cells of one table what is picked is the cells from corner to corner — for commands, the erase key, copying and what the pages cover; `pick-column` | one test in `products/clm/tests/pages.rs`, one in `bindings/wasm/tests/session.rs` |
| Copy and paste (ADR 0044) | built: what is picked is copied as words and as HTML with its looks, titles, lists, tables and links; HTML on the clipboard — from here, Word or a web page — is read in the shell and put in by one checked command, one step to undo; with the shift key the words alone; a field copied is pasted as a field and a clause as a clause, each with a name of its own; of a table the cells picked are copied, with how wide its columns say they are; a table of one cell picked with something outside it is a table, and words picked in its cell are words; what a style sheet of the HTML's own says of a kind of element or a class (`h1`, `.c2`, `p.MsoNormal`) is read as what the element says itself, the sheet read as text and never put on the page (`rulesOf` in `shell/clip.js`). Missing: a clause whose title is hidden as a clause, widths said on cells, sheet rules about a place or a state (`td p`, `a:link`) | four tests in `bindings/wasm/tests/session.rs`, six in `products/clm/tests/pages.rs`, fifteen checks in `web-test` (`one_cell_checks`, `sheet_checks` among them); one test each in the export and Word-file tests that a table of one cell is written as a table |
| Word file read (ADR 0046) | built: a `.docx` dropped on a page or handed to `view.bringWord` is unpacked and read in the browser and put in by the paste command — text with its looks, titles, lists with their depth, tables, links, pictures in a line. Missing: the sheet, heads and feet, notes, tracked changes, merged cells; a file made by Word itself | five checks in `web-test`: a file LibreOffice makes, the file this editor writes read back, and opened as a new document with its sheet and foot |
| Find and replace (ADR 0057) | built: the view looks for words through all the text shown — capitals as small letters unless asked, Arabic read over its short vowels and lengthened joins, every alef one alef, whole words where asked —, colours every place, picks one by its number and replaces one or all (all as one step); a ready bar at Ctrl/⌘+F and +H (`shell/find.js`), on the element unless `find="off"`. Missing: patterns, a place across two blocks, the heads and feet of pages | four tests in `crates/engine/src/find.rs`, one in `bindings/wasm/tests/session.rs`, nine checks in `cargo xtask web-test` |
| Everyday use against Word and Google Docs (2026-11-12) | built after a reader used the editor by hand in a browser and listed where it fell short: the word under a second click in a line from the right, steps taken back word by word and gone to, picked text drawn elsewhere, pages that scroll while text is picked, a forgiving link box with a hand and a small box at a click, Word's lists and named colours pasted, a frame with handles and a bar on a picture (float, keep, describe, cut, take out), lists kept inside the window, page keys by a window, block keys, word-by-word picking, clear looks, a brush for looks, a count of words, line spacing, a page's start, ready colours, signs no key types, a table of contents, cells of titles, a sheet that starts where its page does, text that goes round a floating picture (ADR 0058), things to tick (ADR 0059), notes at the foot of their page (ADR 0060), spelling checked in Arabic and English (ADR 0061), a ruler with margins, indents and tab stops, a grid to choose a table's size from, a list of how large the pages are shown. What is left of that reading is in `remaining.md` | checks in `cargo xtask web-test` (`look_checks`, `picture_checks`, `find_checks`), tests in `products/clm/tests/pages.rs` and `bindings/wasm/tests/session.rs`, planted bugs in `tools/mutants/ux.py`, `find.py`, `wrap.py` and `ticks.py` |
| Other browsers | `cargo xtask webkit-test`: 252 of the browser's checks pass in WebKit 26.6 (Safari's engine) — typing, pages, tables, fields, copy and paste with looks, a Word file read in, and set up as an iPhone the reading layout, a tap and typing. Not there: composing and fingers that hold and draw (driven through Chromium's own tools); Firefox | run by hand, not part of `ci` |
| Reading layout (ADR 0042) | built: one user's view laid out to be read on a small screen — one column as wide as the window, without the sheet, heads and feet; what floats stands in its line; print layout a call away. Missing: wide tables scrolled sideways, a real telephone | one test in `products/clm/tests/pages.rs`; four checks in `web-test` |
| Typing shortcuts (ADR 0037) | built: a marker and a space at the start of a paragraph start a list (`-`, `*`, `1.`, `١.`, `a.`, `أ.`) or a title (`#` to `######`); one step to undo. Missing: a key for a title's level, signs changed as typed | one test in `products/clm/tests/pages.rs` |
| Word file (ADR 0035) | built: the document read as prose by the plugins' own looks and labels (`Registry::prose`), written as `.docx` by `ed-docx`: paragraphs, runs cut where direction turns, lists and clauses with their numbers, tables with merged cells, pictures, fields, heads and feet with page numbers, titles as Word's own titles, links that are followed; the server hands it to the application. WebP is carried as PNG (ADR 0070). Missing: native multilevel numbering, some tracked formatting, validation in Microsoft Word | `crates/docx/tests/file.rs`, one test in `products/clm/tests/pages.rs`, one in `products/clm/cli/tests/print.rs`; `cargo xtask docx-test`, 50 checks, the file opened and printed by LibreOffice |
| PDF (ADR 0012) | built: `ed-pdf` writes pages as a PDF file from their display lists, with the text of every run so that it can be copied and searched; pictures and fonts are handed to it. the server makes one for the application (ADR 0029). links that are followed and an outline of the titles (ADR 0040). Missing: tags (PDF/UA, PDF/A), the best order of text for every reader | one test in `products/clm/tests/pages.rs`; `cargo xtask pdf-test`, 26 checks with tools from outside |
| First real plugins (study 06 §3.1) | built: `plugins/paragraph` (the node and the settings of any block of text), `plugins/document` (the root), `plugins/marks` (bold, italic, underline, strike, font, size, colour), `plugins/editing` (typing, line break, erasing both ways, new block, text picked across blocks), named as a set in `products/clm`. Each depends on `ed-api` only. Missing: every other plugin; the tests still bring their own way to put a caret by block number | `the_set_of_plugins_builds`, `commands_refuse_what_they_cannot_mean`, the `LAYERS` check |

Planted bugs (`tools/mutants/pages_real.py`, 58): all caught. The first round caught 46 of 54; the eight
that got through led to seven new tests and to three corrections: indents larger than the box put text
outside it, a line could be asked to have no height (and then any number of lines fit on a page), and a
plugin could hand the text engine a size of nothing or below. The random test (3,000 documents, written
and set at random, with layouts left half done) found nothing further.

Planted bugs in finding text and in the writing commands (`tools/mutants/find_edit.py`, 47): all caught.
The first round caught 39; the eight that got through showed that no test had a paragraph over two pages
where carets and clicks were checked, and led to that test, to four smaller ones, and to one change: a
point where two boxes meet now belongs to the lower one, as it already did between two lines.

Planted bugs in moving the caret and in the marks of caret and picked text (`tools/mutants/moves.py`,
35): all caught. The first round caught 32 of 36; three led to sharper tests and one showed a check that
could not fail, which was removed.

`tools/draw/draw.py` turns the bytes of a page into a picture; looked at once by eye for Arabic joining,
the order of mixed text, alignment and the rules under and through text.

## Stage 3 — the server

| Part | State | Proved by |
| --- | --- | --- |
| Rooms and transport (ADR 0013) | built: `ed-bind-server` (one room per document over the sequencer and its store; actor numbers; commit repair by the plugins' normalisers; WebSocket connections), `products/clm/server`, `shell/sync.js`. only who shows a pass the application signed comes in, to do what their seat allows; the room remembers who each actor is (ADR 0023). a page whose connection is cut comes back by itself with what it wrote and what it missed, also when the server itself stopped and started (ADR 0024); everyone sees where the others write, by name (ADR 0025); the application asks questions and runs commands from its own side over HTTP (ADR 0028). is handed a document as a PDF file set in the server's fonts (ADR 0029), makes a document out of another or takes one away (ADR 0030), saves versions and goes back to one (ADR 0031), lists the documents and asks how one stands, and is told when documents change (ADR 0033). Missing: closing idle rooms, a list of who is in the document | `bindings/server/tests/rooms.rs` (13 tests, five over real sockets), `products/clm/server/tests/server.rs` (6); `cargo xtask sync-test`, 46 checks with browser pages |

## Moving the old documents

| Part | State | Proved by |
| --- | --- | --- |
| Import (ADR 0014) | built for what this editor has a like of: text and looks, titles, lists, tables, pictures, fields, clauses, the sheet; tables and text that are not built as the old rules say keep every letter; the rest is left out and counted. Missing: PDF pages of another size than A4, the run over production | `products/clm/import/tests/import.rs` (16 tests); the run over 244 local documents |
| Moving under the server (ADR 0020) | built: `ed-clm-migrate` makes old documents into documents the server serves, each under its name, never over one that is stored. Missing: the move run from CLM, the way back | `cargo xtask sync-test` (39 checks: a moved document opened and written in from two browser pages), one test in `bindings/server/tests/rooms.rs`; 244 local documents moved |

Planted bugs in fields (`tools/mutants/field.py`, 67) and in clauses (`tools/mutants/clause.py`, 69),
each with what the import makes of the old ones: 61 of 68 and 64 of 69 caught in the first round. The
twelve that got through led to sharper checks (a side stored far out of range, a word stored empty, a
box asked wider than its line, the look beside a new field, two fields picked at once, made-up names
that meet a name already there, a clause whose title is gone, a name stored empty, a clause that says
nothing about being left, a body outside any clause), and one showed a guard that could not matter,
which was removed. Rules across the page (`tools/mutants/rule.py`, 19): 18 caught, the last after
a check that a paragraph saying it is no rule is none. The import list, grown to 61 with the sheet
and the tables that are not built as tables, was run again: 55 caught at first, all after sharper
samples (a title where a row or a cell should be, a line break in loose text, text at the end of a
row, a second table after the first, a document that says no direction). The picture list (32) was
run again after the inline layout's change: all caught.

Planted bugs in tables after merged cells, column widths and lines that can be left out
(`tools/mutants/tables.py`, grown from 45 to 115) and in the import after them
(`tools/mutants/import.py`, 77): 18 got through in the first rounds. They led to four new tests and
sharper checks in five (a line down that stops and starts again, a merged cell beside a narrow column,
text in a cell that is not shown, widths stored by hand, a part of a table that starts a page under a
cell from above, rows under one cell that fit where they are, a page the table itself starts, merging
that widens twice, cells of two tables, the caret's own merged cell split, lines that stay on the
page), and one showed a guard that could not matter, which was removed. The random test, given
merging, splitting and widths among its edits, found in its first hour what no test written by hand
had: a table whose last rows lie under one cell taller than a page could not be laid out, because a
row in which no cell starts had nothing to place. It is mended and kept as a test.

Colour behind cells, where their content stands and the least height of rows added 24 planted bugs to
the table list (139) and six to the import list (82): two got through, one a guard that could not
matter (removed), one answered by a row that keeps its height when the column it was said in goes.

Planted bugs in fields that float (`tools/mutants/floats.py`, 28) and in the names of blocks
(`tools/mutants/names.py`, 22): three got through in the first rounds, answered by a signature that
floats as a picture, a field that says how far across but not how far down, and a name too long to
be one.

Fields of dates, the words a field shows, and fields that must be filled (ADR 0015, decisions 10 to
13): the old documents hold only four kinds of field — words (214), signatures (63), dates (61, seven
of them in the Hijri calendar, stored already in it) and files (8) — and none of choices. Planted
bugs in `tools/mutants/dates.py` (51), all caught after four got through the first round (a date that
says it is written from the right, the colour of a filled date, two properties nobody registered).
Questions the application asks (ADR 0021): `tools/mutants/asks.py` (24); two got through, answered
by a question whose arguments are cut off and by `waiting` said as no. Where each field stands
(`tools/mutants/places.py`, 21): three got through, answered by a field in the last lines of a block
that goes over two pages and one that floats from it. Who fills which field (ADR 0022):
`tools/mutants/seats.py` (14); one got through, a check made twice, now made once. The door of a room (ADR 0023):
`tools/mutants/door.py` (36): one got through, answered by the same pass written with loose bits in
its last letter. That an actor nobody seated does nothing cannot be shown from outside — the hub
seats everyone it lets in — and stays as it is. Coming back after a cut connection (ADR 0024): `tools/mutants/back.py` (18); four got
through, answered by a word committed unheard before a long absence, by turning someone back
before the room empties, and by an outbox that must be empty after sending again. Where the others write (ADR 0025): `tools/mutants/others.py` (26); two got
through, answered by a caret that must stand at the end its owner moves. Text being composed (ADR 0026):
`tools/mutants/compose.py` (13); one got through, a limit that could not matter, now gone. Blocks by name and marks over text
(ADR 0027): `tools/mutants/marks.py` (19, all caught) and `tools/mutants/rewrite.py` (19): two got
through, both checks made twice, now made once. The application's own way in (ADR 0028):
`tools/mutants/api.py` (21, all caught). A document as a PDF from the server (ADR 0029):
`tools/mutants/printer.py` (18, all caught); that every page is in the file is counted with tools
from outside, in `cargo xtask sync-test`. Documents made and taken away (ADR 0030): `tools/mutants/keep.py` (15): two got through, a check
made twice (now once) and a copy asked of a document that is not there. Saved versions (ADR 0031): `tools/mutants/versions.py` (17): one got through,
answered by the door speaking before a version is looked for. The boxes of cells and pictures and how a
document stands: `tools/mutants/boxes.py` (15): three got through and showed a fault — a cell's said
width was told under the name of its box's width, and lost; it is `width-said` now.

The random test of suggestions in the core (`a_suggest_only_user_cannot_change_the_original`) found,
with a seed it had not met, a fault older than this stage: rejecting a suggestion that had split a
block left the split-off half standing when the first half had been deleted meanwhile. It is mended
in `crates/model` (the half goes with the block it was split from; an undo still leaves it), the seed
is kept, and the 29 tests of `crates/engine/tests/sim.rs` pass at 3,000 cases each.

Planted bugs in the heads and feet of pages, pictures that float and Word's heads brought over
(`tools/mutants/stories.py`, 53): two got through, answered by a head that says its own distance and
a page with a head and no foot.

After contracts that are PDF pages came over, the import list (95), the float list (26) and the picture
list (32) were run again with their anchors brought up to date: all caught.

A run over stored documents (`cargo run --release -p ed-clm-import --example run -- <file>`, one JSON
document a line): the 244 contract documents of a local CLM database all come over, sound, within the
plugins' rules, laid out and with every letter they had, in half a second. The first run found what
samples written by hand had not: text standing where blocks should, paragraphs where rows should, rows
outside tables and tables inside cells, whose text was lost without a word; and the page layout, left
out of 153 documents. Both are mended. Left out now, by how many documents: PDF pages (14) with the
fields that stood on them (5), and tables inside cells (3). Fields that float, in 22 documents, came
over once fields could float (ADR 0015, decisions 8 and 9). What Word set at the head and foot of every
page, in 58 documents, was not even counted as left out until it had a like (ADR 0019); with it, a
stored contract written as a PDF shows its logo, its bars, its tables and its page numbers. Contracts
that are PDF pages, in 14 documents, came over as a block a page with their fields at their shares
of the page. Tables inside cells, in three documents, came over once a cell could hold a table.
Nothing of the 244 documents is left out but the side of four tables, which start at the other
side than their page (told since 2026-11-12, when three things the pictures hid were found by
reading the old editor's style sheets against the import: a document that did not say which side
its pages start at — most of those Word made — had its tables' columns the wrong way round under
the bindings' own sheet, and now takes the side its tables and its words show; the old cells of
titles, 420 in 13 documents, were shown on grey with bold words and come over so; a field of the
old cover is left to the application). Rules across the page, in ten documents,
merged cells, in 62, and text set side by side, in eight, came over once there was a like of them
(ADR 0017, ADR 0018).

Planted bugs in the import (`tools/mutants/import.py`, 38): all caught. The first round caught 33; the
five that got through led to sharper samples: a block that says its direction against its letters, text
that starts with digits, a colour of three digits, a row longer than the first, and a cell with nothing
in it.

## Stage 3 — the browser

| Part | State | Proved by |
| --- | --- | --- |
| The bridge (study 06 §3.7; ADR 0006) | built: `ed-bind-wasm::Session` (requests as bytes: clicks, key moves, commands by name, undo, redo, more pages, a new sheet, commits from the server; replies with what changed, the page count and the caret; pages, marks and glyph shapes as bytes; an outbox for the server) and `products/clm/wasm-editor`, the one crate with `wasm-bindgen`. Missing: a new instance after a panic, generated TypeScript, permissions at open | `bindings/wasm/tests/session.rs` (23 tests), also inside 32-bit wasm |
| Glyph shapes (study 03 §3.2) | built: `Font::outline`, in font units, through the font reader the shaper uses. Fonts with PostScript outlines are read by the same call but no test font has them | `a_glyph_has_a_shape_to_draw_and_a_space_has_none`, `glyph_shapes_are_the_same_everywhere` |
| The shell (study 06 §3.7) | built: `shell/mount.js` (the editor on a page in one call: engine, fonts, view, the link to the server's room), `shell/wire.js` and `shell/editor.js`: only the pages in the window are kept, each drawn on a canvas from glyph shapes, with a second canvas for the caret; keys, mouse with dragging, typed text through an unseen field at the caret, copy, cut, paste, undo and redo; pages not made yet are made a few at a time between the user's doings. text being composed is seen as it changes (ADR 0026); the pages shown larger or smaller, from a quarter to four times, by `setZoom` or the wheel with the command key, what was at the top of the window staying there; a cover before the first page and a picture behind every page, handed over by the application (ADR 0032); a click on a field's box tells the application which field (`onField`); a page drawn small for a strip of pages (`thumbnail`) and the window sent to a page (`revealPage`). a field moved and made larger, and the edge of a table's column dragged, by the mouse; on a touch screen a tap puts the caret and a stroke scrolls; `shell/plain.html` is the editor alone on a page. and two fingers show the pages larger or smaller. a finger held in place picks the word under it. a grip beside the block under the mouse carries the block to where another stands; a picture made larger by its corner, picked by a click, and brought by the user as a file — chosen, pasted or dropped — kept by the application's `upload` or in the document. what a finger picked has a handle at each end that the finger draws elsewhere (ADR 0036). beside what a finger picked stands a menu — copy, cut, paste, pick everything — in the application's words (`words`), and a handle held at the window's edge scrolls it; text being composed has a line under it; the command key with K makes or changes a link; the line under a row of a table dragged; keys for a title of a level, a list and where lines stand; a picture that floats moved by the mouse | a bar of buttons ready to use, of chosen items, in Arabic or English, with the application's own items (`shell/toolbar.js`, `<ed-editor toolbar>`, ADR 0052) | menus on the pages ready to use (`shell/menus.js`, ADR 0053); editors that offer less (ADR 0054); things dragged onto the pages, a hint in an empty paragraph, the whole document as words or HTML | `cargo xtask web-test`: 336 checks in a real Chromium; 313 in WebKit and in Firefox; `cargo xtask monkey-test`: a user who does anything at random, in the three |

Planted bugs in the bridge (`tools/mutants/bridge.py`, 56): 54 caught. The first round caught 36; the
twenty that got through led to four new tests and sharper checks in five more (which of an overlay's two
lists is which, every step of a glyph shape read to its exact length, pages other than the first, a
snapshot of what is not confirmed yet, a user who comes back, text picked across blocks and over a sign
of two units, arguments by name, a flag set to no, fonts that arrive late, a command that only changes
what is picked). The two left cannot show with the two test fonts: a curve with two control points (only
PostScript outlines have them) and a shape whose drawing fails half way.

Planted bugs in the look a caret carries, the look shown to a toolbar, picking by repeated clicks and the
page keys (`tools/mutants/look.py`, 48): all caught. The first honest round caught 38; the ten that got
through led to three new tests and sharper checks in four, and one showed a guard that could not fail,
which was removed. Before that a round had reported every bug caught, for two wrong reasons that the
runner now rules out itself: a test was already failing with nothing planted, and a copy of the tree
made again got its old file times back, so what had been built from the last planted bug was reused.
The bridge list was run again after that and stands at 54 of 56.

Planted bugs in titles and in the kind that follows a kind (`tools/mutants/heading.py`, 23): all caught.
The first round caught 19; the four that got through led to three new tests (a title's bold font, a
block of another kind, what the paragraph after a title keeps).

Planted bugs in lists and labels (`tools/mutants/lists.py`, 55): all caught. The first round caught 37;
the eighteen that got through led to four new tests (a label that depends on later blocks, kept right on
earlier pages; stored values that make no sense; labels inside blocks inside blocks; a page break at a
split) and sharper checks in three, and showed one line that did nothing, which was removed.

Planted bugs in commands over several picked blocks (`tools/mutants/blocks.py`, 25): all caught in the
first round, but for one that showed a check that could not matter, which was removed.

Planted bugs in tables (`tools/mutants/tables.py`, 45): 44 caught. The first round caught 41; three led
to sharper checks. The one left changes nothing that is shown: a row that fits is laid out the way a
split one is, which only costs time.

Planted bugs in the sheet a document asks for (`tools/mutants/sheet.py`, 25): all caught. The first
round caught 24 of 26; one led to a sharper check and one showed a check that could not matter, which
was removed.

Planted bugs in undo steps that grow (`tools/mutants/steps.py`, 16): all caught. The first round caught
14 of 18; two led to a sharper test and two showed checks that could not matter, of which one was
removed and one, the clearing of what was undone, is kept as part of what the call promises.

Planted bugs in links and the colour behind text (`tools/mutants/links.py`, 16): all caught in the first
round.

Planted bugs in pictures (`tools/mutants/images.py`, 32): all caught. The first round caught 26 of 33;
six led to three new tests and one changed nothing that is drawn and was dropped from the list.

Planted bugs in justified lines (`tools/mutants/justify.py`, 14): all caught. The first round caught 12
of 15; two led to sharper tests and one showed a check that could not matter, which was removed.

Planted bugs in erasing across any blocks (`tools/mutants/erase.py`, 11): all caught. The first round
caught 7; the four that got through led to sharper checks (a cell with several blocks, the number of
changes an erasure takes).

Planted bugs in the lines on every page (`tools/mutants/furniture.py`, 20): all caught. The first round
caught 19; one led to a sharper check.

Planted bugs in the PDF exporter (`tools/mutants/pdf.py`, 18): all caught. The first round caught 12 of
20; six led to sharper checks of the page as a picture (colours, the place of the picture, the left
margin, the size of the title), and two changed nothing in the file and were dropped from the list.

Planted bugs in the server's rooms (`tools/mutants/server.py`, 22): all caught. The first round caught
19; three led to sharper checks.

Measured in Chromium on this machine, 3,000 paragraphs on 273 pages, at two device pixels per pixel: a
typed letter with the page drawn again takes about 3 ms; the first one after a jump to another part of
the document about 60 ms; pasting all 3,000 paragraphs in one request takes 2 s before the first page
shows.

After a first comparison by hand with the old editor inside the application: a family given as
one regular file has its bold and italic drawn from that file — heavier, leaning — on the canvas and
in the PDF, with the same widths (`ed_text::Font::styled`; `a_family_with_one_file_draws_bold_and_italic_from_it`,
`bold_and_italic_of_a_family_with_one_file_are_drawn_in_the_pdf`, and by its pixels in the browser); a
field may have a colour of its own (`tint`), which the file to sign is without, a waiting one told from
a filled one of the same colour by where it stands (`a_field_s_own_colour_fills_its_box_until_it_is_taken_away`,
`the_file_to_sign_is_without_a_field_s_own_colour`); the bar's button to look for words gives the keys
to its box; its lists show fonts, six levels of titles and what is so now where that is none of their
entries; picking everything leaves the window where it was; the grip stays on small pages; the bar over
picked text stands under it (`tools/web/test.py`: `synth_checks`, `list_checks`, `small_checks`,
`find_checks`).

Invariants of §4 that hold under test today: 1, 2, 3, 5 (through the reference model), 6 (within one container), 8, 9, 10, 12, 13, 14, 17,
18, 19, 20, 21, 22, 23, 24, 25 (two cases), 26, 28, 29 (insertion, deletion, split, join), 30, 31, 32, 33 (in the corrected form
below), 34, and 7 on one platform.

## Still missing from the core

`Exec` (server-side commands), `MoveLine`, line attributes, stories and parts, the derived change set for
layout, the per-character index of suggestions, node locks and the other capabilities (`comment_only`,
`fill_only`, `text_only`), folded hashing for table cells, undo of purged content, undo as a plugin through
the command pipeline, `cargo deny`, mutation testing in CI. Every test also passes on 32-bit inside wasm
(`cargo xtask wasm-test`, under Node; not yet part of `cargo xtask ci`).

Inline atoms (an image or a variable inside a line) need no new model part: one object-replacement
character carrying non-inheriting properties is addressable, deletable, lockable and suggestable like any
other character (`an_object_inside_a_line_is_one_character_with_a_property`).

## Known costs

- Layout: an edit inside a table cuts every page the table is on again. Taking over old pages copies one
  record per page. An edit that moves a page end moves every later one until a forced break or a page with
  room absorbs it; that is the cheap step only, and it can be done in slices.

- A command through the plugin layer applies its operations three times: in the builder, in the undo
  record, and in the replica. 15 µs per typed character against 5 µs for the bare session.

- The first hash of a document reads all of it (5 ms for 621,000 characters). After that a hash recomputes
  only the path an edit copied: each subtree of a block list remembers a fold of its children's hashes. The
  cells of a table are not folded this way yet, so a table with thousands of cells is rehashed in full.
- A suggestion's record is copied on every edit made under it. Consecutive insertions share one entry, so
  typing is cheap; a suggestion with thousands of separate format changes is not.

## Measured

`cargo run --release -p ed-engine --example pages` — pages kept right while typing, A4, toy text measure
(no shaping), one machine, informational:

| Document | All pages from nothing | First page | A key in the middle, all pages right again | A new paragraph near the top |
| --- | --- | --- | --- | --- |
| 3,000 paragraphs, 273 pages | 11 ms | 0.06 ms | usually 13 µs; 1.7 ms when a line is added and half the pages move | 0.02 ms: the first page has room, one page laid out |
| 12,000 paragraphs, 1,091 pages | 46 ms | 0.05 ms | usually 16 µs; 9 ms when half the pages move | 0.03 ms, one page laid out |

The usual key lays out one page and takes the others over. When pages move, only the cheap step runs for
them (one paragraph is worked out again), and it can stop after the pages on screen.

`cargo run --release -p ed-product-clm --example pages` — the real plugins, real fonts (Amiri and Crimson
Text, 12 point), A4, contract-like paragraphs of 110 to 150 characters in Arabic, mixed and Latin:

| Document | All pages from nothing | First page | A key in the middle, all pages right again | Drawing one page |
| --- | --- | --- | --- | --- |
| 3,000 paragraphs, 201 pages | 253 ms | 1.6 ms | usually 118 µs, 3.5 ms at worst | 54 µs, 75 items, 25 kB for the shell |
| 12,000 paragraphs, 801 pages | 1.06 s | 1.6 ms | usually 152 µs, 15 ms at worst | 73 µs |

Nearly all of it is shaping: about 90 µs a paragraph, once per paragraph and width. A key shapes its own
paragraph again and nothing else. A whole long document from nothing takes a second; the first page does
not wait for it, and the rest can be made in slices (`Paginator::run(budget)`).

`cargo run --release -p ed-text --example shaping` — one paragraph, 12 point, Amiri and Crimson Text:

| Paragraph | Shaping | Every line with every glyph placed |
| --- | --- | --- |
| Arabic, 279 characters | 146 µs | 4 µs |
| Arabic and Latin, 207 characters | 84 µs | 3 µs |
| Latin, 225 characters | 26 µs | 3 µs |

`cargo run --release -p ed-engine --example keystroke` — model only, no layout, node size 4 (the test setting, so
pessimistic), one machine, informational:

| Document | Local edit | Server commit | Own echo | Split + undo | First hash |
| --- | --- | --- | --- | --- | --- |
| 3,000 paragraphs, 621,000 characters | 6.3 µs | 3.1 µs | 2.9 µs | 29 µs | 4.8 ms |
| 12,000 paragraphs, 2,484,000 characters | 6.1 µs | 3.0 µs | 2.8 µs | 31 µs | 19 ms |

Server commit and own echo include the state hash attached to, and checked on, every 64th commit.

Typing as a command through the plugin layer (five toy plugins, schema check, filter, server repair), same
machine: command 15 µs, server commit with repair 6 µs, own echo 2.5 µs, the same at 3,000 and 12,000
paragraphs.

## Findings that correct the study

- **Finding the change between two versions must be exact, not merely safe.** The first version compared
  the two trees of blocks node by node from each end and stopped at the first pair that was not the very
  same node. That never reports too little, but after the tree moves entries between neighbouring nodes it
  reports far too much: one new paragraph was reported as a change of fourteen, and 47 pages were laid out
  again where one was enough. The comparison now walks both trees from each end, skipping what they share
  and opening what they do not (`Seq::common_prefix`, `common_suffix`), and is checked against a plain
  comparison after every random edit. Found by a test that counts pages laid out after two edits.
- **A container must not decide alone to move to the next page.** The first flow had a rule of its own: a
  container whose first child can only break badly declines to start on this page. That is right when the
  page has a good place to end before the container and wrong when it has none better: a title first on a
  page was left alone and its boxed text sent on. The rule is gone. A flow reports the appeal of the place
  it ends at, its parent compares that with its own places, and the best on the whole page wins; a version
  that also told each node the parent's best alternative gave the same pages in every test and was taken
  out again, as the planted bugs in it could not be caught.
- **Purge cannot be a server-only step.** The study has the server purge at snapshot time while connected
  clients keep their tombstones. An edit that lands next to purged content (for example an insert at the start
  of a merged-away block) then comes out differently on the server and on those clients. Purge is now an entry
  in the log, applied by every replica at the same point, and what is purgeable is decided from commit numbers
  stored in the state. Invariant 33 as written ("purging does not change the outcome of any later transaction")
  is false; what holds is: purging changes nothing visible, moves no surviving anchor, and all replicas agree.
- A block merged into a block that is purged has to be purged with it, whatever the age of the merge.

- **Purge was dropping live comments.** A range whose text was all purged was removed when nothing else was
  left in its block. It now moves to the start of the block; an end whose block is gone joins the other end,
  and only a range with both blocks gone is removed. The visible-hash test found this.
- A view keeps "not committed yet" stamps on its own deletions after they are confirmed, because a confirmed
  own commit does not rebuild the view. Harmless: purge runs on the confirmed state and the view is rebuilt
  from it.

- **Suggestions are not flags on the text.** The study flags runs (`pending_insert`, `pending_delete`) and has
  the server expand accept and reject into primitive operations. Built instead: a suggestion is a record in
  the document holding, by id, what was done under it and what it proposes. Rejecting is the same function as
  undo applied to that record; accepting carries out the proposals. `Resolve` is an ordinary operation that
  every replica applies, so nothing is expanded on the server and the echo rule is unchanged. A renderer
  will need an index from character to suggestion; that is derived data and not built yet.
- A part of a suggestion that reaches the server after the suggestion was closed is closed the same way on
  arrival. Without this, a reviewer accepting while the author is still typing makes the result depend on
  who arrived first, or forces a refusal.
- Everything done in suggestion mode has to go through the suggestion, undo and redo included. A first
  version let the author delete their own suggested text with a plain deletion; rejecting then no longer
  restored the original, because the record had a hole in it. Deleting or restoring what the suggestion
  itself created is now done for real and recorded; deleting anything else is proposed.
- Rejecting a suggested format change and typing inside the formatted text at the same time is
  order-dependent: the typed text keeps the format if it arrived first. The same is true of undo. The
  study's invariant 29 does not list formatting, and it should say so.
- A suggest-only user whose suggestion is accepted while they are still typing into it is refused, since the
  server will not let them add to a closed suggestion. Their editor must start a new suggestion and resend.

- A lock is positional, and three things about positions were not in the study:
  - An end anchored to the character outside the locked text (start after the previous character, end
    before the next) takes in whatever is typed at that edge; an end anchored to the locked text does not.
  - Splitting a deleted block brings its tail back into view, and a split that brings a merged block back
    can move the tail past other blocks. Both count as touching the whole tail.
  - A node's opening has its own place in document order, before its first character. Without it a lock
    that ends at the start of a paragraph does not see that paragraph being deleted.
- "Is the block still where I moved it" needs two answers, not one. Earlier work found it must look at the
  previous *live* sibling, so that deleted blocks appearing in between do not matter. The suggest-only test
  found the opposite case: the sibling it was placed after gets deleted, and the move then looks displaced
  and is never taken back. A move is now taken back if the block is after the same sibling **or** after the
  same live sibling.
- Undo of a split checks that the block it was split from is still right before it. When that block has
  itself been merged into another, the check has to follow the merge, or the split is never taken back.
- A register write that undo puts back carries the id of the write that had set the old value. The session's
  table of "which of my writes restored which" is gone, and the same record can be undone again after a redo
  or after a suggestion is reopened.

- **A line no page holds is not alone on its page where it stands in a table.** The random test of real
  pages asked that whatever ends below a page be the only line on it. In a table's row that cannot be:
  a line taller than the page — or than what a cell's padding leaves of it — is set where a page
  starts and the other cells of its row stand beside it. The layout was right and the rule too coarse;
  it failed about once in 3,500 documents (a sheet of 80 points, a table, a line set to 310% of its
  height or to 35 points under large margins). The rule now says what is meant: what ends below a
  page is one line, with nothing above it in its column. A row forced where a page does not start is
  caught by it in five named tests and the random one. `a_line_no_page_holds_stands_at_a_page_s_top_with_the_cells_of_its_row_beside_it` keeps the two
  cases found; 24,000 random documents then found nothing.
- **What is not bold in a title must say so in HTML.** A title's text is bold of itself, and text in it
  that is not bold says `bold: false`. The HTML written said only what is bold, so a title that was
  not bold — every title brought over from the old editor — came back bold when its HTML was put in
  again, and an added clause's title stood bold among titles that were not. The writer now says
  `font-weight:normal` there; the reader hands "not bold" on, and `paste` keeps it where the block's
  text is bold of itself (a title, a clause's title) and nowhere else. A regular weight said in a
  title by Word or Google Docs is honoured the same way; a wrapper that says `normal` around a title
  does not make it plain, as it does not in a browser.
  `text_of_a_title_that_says_it_is_not_bold_is_copied_and_brought_so`, two checks in the three
  browsers; five planted bugs, all caught.

## Stage 0 — still open

Toy schema with random names (needs `ed-api`), `cargo deny`, 32-bit and wasm test runs, mutation testing in CI,
and the items that need the owner: device checks, production queries, a contract sample, merging the application's pull request.

- Plugin layer, found while building it:
  - Two operations reported "applied" while changing nothing: setting a property to the value it has, and
    proposing again what is already proposed. Both are no-ops now, and any no-op returns the very same
    document.
  - In a Word file of 12,568 blocks on 1,035 pages (2026-11-12) a letter typed in the middle took
    about 270 ms in the browser: 25 ms for the letter and 230 ms after it. Two things, both the
    paginator's: when the pages were finished, what stands at the head and the foot of **every**
    page was set again, though the letter had changed one page and the number of pages was the
    same (now only where it can have changed: `Page::stood_for`, `Stats::stood`); and the labels
    of the whole document — list numbers, title numbers, clause numbers — were found afresh for
    every version (now a part that is the same node as before is not gone through, and a node
    whose blocks are the same blocks saying the same of themselves keeps the labels they were
    given: `Layouts::labels_from`). After: 4 ms for the letter, 1 ms after it; natively 0.13 ms
    for the command, 0.9 ms for telling the pages, 0.3 ms for laying them.
  - Checking a touched node's parent by walking its children made every keystroke cost as much as the
    document is long (1.5 ms at 3,000 paragraphs). A node's summary now counts its live children, and
    whether a child may be where it is is checked from the child.
  - A container emptied while it sat inside a deleted container showed up broken when the outer one was
    restored. Rules are therefore checked, and repaired, for every node that is not itself deleted, hidden
    or not.
  - A user must not be blocked by a rule someone else's concurrent edit broke, but must not add to it
    either; comparing problems for equality let a second violation on the same node through. Problems
    carry counts.
  - Repairs that are right on the server are wrong on the user's machine: there the schema should refuse
    the command, not quietly rewrite it. Normalisers can tell the two apart (`Tx::is_commit`).

- Durable log and versions, found while building them:
  - After a crash in the middle of a write, the next commit must not be appended after the torn bytes: it
    would be unreadable for ever. Both stores cut the tail off when they load.
  - A deletion is taken back by naming the operation that made it. Something deleted twice needs two
    restores; a restore that names a new operation does nothing and still reports "applied" (not fixed
    yet; `restore_ops` names the right ones).
  - Restore cannot always be by id, and the study's three lines on it do not say so. What still exists is
    brought back under its own id, text a split carried into a following paragraph is joined back, and
    kept characters must still be in the old order; a node that was merged away, text that now sits in
    another node, and anything purged are made again with new ids. The guarantee that always holds is
    about what a reader sees, and that is what the test checks.
  - A range end must be on a character. To put a range back into a paragraph that has no text left, one
    character is typed and deleted at once, which is also where a purge leaves such an end.
  - A range that was live but hidden in the old version and would show after the restore is deleted;
    there is no other way to hide it.
  - A table cell nobody wrote in reads the same whether or not it was ever created, so the redline and the
    restore treat the two as equal.
