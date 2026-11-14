# 0064 — A clause folded in one view

Status: accepted, 2026-11-14. Source: the last gap of `docs/parity.md` against the old editor of
CLM — there a clause that may be left and that nobody has decided on yet is shown as its title
alone, faint, until a viewer opens it to read it; ADR 0016 (a clause is a title and the blocks
that carry its name), ADR 0042 (a setting of one user's view).

## Decisions

1. A fold is one user's view of the document and nothing else: it is not stored, the server and
   the others are not told, and `html()`, `text()`, `old()`, the snapshot, the PDF, the Word file
   and the count of words are the whole document as before. The view holds the names of what it
   folded (`View::fold`, `View::folded`); the read-only seat folds too, since nothing is written.
2. The core names no node type, so a plugin says what a name means: `Registrar::folds`, handed
   the document and a name, answers what stays shown of it and what is left out
   (`ed_api::Fold`), or nothing. `plugins/clause` answers for a clause's name: the title stays,
   the blocks of the body go. A clause whose title is not shown cannot be folded — nothing of it
   would be left to open it by — and a fold whose name comes to mean nothing is forgotten.
3. The answer is asked for again after every change, the user's own and the others': a block
   that comes into a folded clause is folded with it, one that leaves it is shown.
4. The pages leave the blocks out (`Paginator::set_folded`): a flow gives them no room, as it
   gives none to what a plugin sets at the foot of a page, and what follows closes up. Every
   page is made again when the blocks are others; what was worked out for each node is kept,
   but for the nodes a folded block stands inside (a table cell and its table). What stays
   shown is drawn fainter in that view (`View::show` lays the sheet's white over its box); the
   pages themselves, and so every file, know nothing of it.
5. The caret is never put into a fold by a key or a click: steps from block to block, the ends
   of the text and block steps pass over folded blocks (`View::press`); lines and clicks are
   found on the pages, which do not have them. Folding a clause the caret stands in takes the
   caret to the nearest text before it that is shown. What is picked across a fold is everything
   between its ends — the document, not the view.
6. Nobody changes what they cannot see. After a change the user of the view makes
   (`View::write`: a command, a step taken back or made again, a version restored), a fold is
   opened when its blocks are no longer what they were — one holds something else, one went,
   one came — or when the change left the caret inside it. So erasing backwards at the start of
   the block after a folded clause, erasing forwards at the end of its title, a new block asked
   for at the end of the title, writing over what is picked across it, and a command about its
   body all show the clause, with what they did to it. What only touches the title, or text
   outside, leaves it folded.
7. A change that is not the user's own (`View::edit`: what arrives from the server) leaves
   every fold as it is. If it puts the block of the user's caret into a fold, the caret stays
   with its block, unseen: the next key that moves it sets out from the nearest place shown,
   and the next thing written opens the fold by decision 6.
8. A command that changes nothing and only picks — the application picking a clause's body to
   read it with its looks (`view.clauseHtml`) — leaves the folds alone. Going to words a search
   found inside a fold (`View::pick_found`) opens it, as a search opens what is folded in any
   writing program; looking alone (`View::find`) counts those words and opens nothing.
9. The bridge: record 19 folds or shows by name; the reply's flag 16 says the folded names are
   others than before the request, whatever made them so; `Engine.folded()` lists them. The
   shell: `view.fold(id, true | false)`, `view.folded()`, `foldsChanged` in what `onChange`
   hears, and `folded` on every record of `ask('clauses')`. Which clauses start folded is the
   application's: the old editor's rule is three lines there (`docs/usage.md`).

## Enforced by

| Decision | Enforcing artifact |
| --- | --- |
| 1, 4 | `blocks_a_view_folds_away_take_no_room_and_come_back_where_they_stood` in `crates/engine/tests/layout.rs`; `a_clause_folded_in_a_view_is_its_title_there_and_whole_in_the_document`, `a_clause_folded_inside_a_table_cell_makes_its_row_shorter` in `products/clm/tests/pages.rs` |
| 2, 3, 7, 8 | `a_fold_follows_what_comes_into_its_clause_and_goes_with_the_clause` (pages.rs); `a_view_passes_over_what_it_folded_and_opens_it_for_what_its_user_does_to_it` (layout.rs, names from a seed) |
| 5 | `a_fold_takes_the_caret_out_and_the_ends_of_the_text_are_the_ends_shown` and the first test above |
| 6 | `what_the_user_does_to_a_folded_clause_opens_it_first` (pages.rs) |
| 1, 3, 6, 9 | `a_clause_folded_on_one_page_is_whole_for_everyone_else_and_stays_folded_while_they_write_in_it` in `bindings/wasm/tests/session.rs`; nine checks in `cargo xtask web-test` (`fold_checks`, run in Firefox and WebKit too), one in `cargo xtask sync-test` |

Planted bugs (`tools/mutants/fold.py`, 23, and 4 in the shell's code by hand): all caught.

## What this gives up, recorded

- A table inside a clause does not carry the clause's name (ADR 0016), so it stays shown under
  the folded title. The hook could leave it out; the clause plugin would have to say which
  tables are a clause's first.
- A fold leaves out blocks that stand one under another in a flow — the document's, a table
  cell's. A cell, a row or a part of a block cannot be folded.
- Picking everything, or a command of the application's that picks, can leave an end of what
  is picked inside a fold; it is not drawn there. Nothing is lost: what is done next to the
  picked text opens the fold.
- Folding makes every page again (the nodes are not laid out again): a long contract is paged
  anew at each fold, as at each change of its first paragraph.
- Folds are not kept when the page is loaded again; an application that wants them kept keeps
  `view.folded()`.

## Not built yet

A ready control beside the title to fold and unfold by (the application draws its own by
`ask('clauses')` and `boxOf`); a fold for anything but a clause — a title with what is under it.
