# 0016 — Clauses

Status: accepted, 2026-11-12. Source: the design study (not published), file `07-current-editor-inventory.md` §2.2,
`09-parity-to-plugins.md` L9–L11, ADR 0008 (lists as blocks that say their list; labels).

## Decisions

1. A clause is not a box around blocks. It is a title — a block of a kind of its own,
   `clause-title` — and the blocks of text that carry the same name in their `clause` attribute, as
   the items of a list are blocks that say their list. Nothing new in the model, and every command
   that works on blocks works inside a clause.
2. The name of a clause is the application's; no two clauses share one (`insert-clause` refuses a
   name that is taken). What belongs to the clause as a whole is on its title: whether it is numbered,
   whether the reader may leave it and whether they took or left it, the clause and the wording of the
   library it came from, and a word the application keeps for itself (`clause-data`). These stay with
   the title when a block is split off it.
3. The number before a title is counted from the titles before it among the same blocks and is
   stored nowhere (a label, ADR 0008). A clause that says it is not numbered, and one the reader left,
   are not counted. A counted title's text starts after room for its number.
4. A new block asked for in a title never cuts the title in two: it starts a paragraph after the
   title, in the clause. A block split off any block of a clause stays in the clause.
5. `set-clause`, `unwrap-clause` and `remove-clause` are about the clause they name, or else the
   clause of the caret's block. Unwrapped, the blocks are plain blocks with nothing of the clause
   left on them. Removed, they are gone.
6. The import (ADR 0014) makes a clause of every `clause` of the old editor: the title first whatever
   the order was, then every block of its body carrying the clause's name. A clause without a name of
   its own, or with one another clause has, is given one (`clause-N`). `ordered`, `optional` and
   `optionalValue` become the three flags; `groupId` and `activeVariantId` the library's names;
   the wordings, the explanation and what else only the application reads go over untouched in
   `clause-data`. A clause inside a clause is a clause of its own. A title or a body that stood
   outside any clause — the stored contracts have such — becomes plain blocks. The stored `order` is
   not kept: it is counted.

- Added 2026-11-12. Another wording takes the place of a clause's (`set-clause-wording`): its
  lines take the place of the old blocks one for one, blocks left over go, lines left over are new
  blocks of the clause; the title's settings and its number stay, its words and the wording's name
  change where said. One step. The application keeps the library of wordings and hands the words
  over; `ask('clauses')` tells every clause with its title, its body, its group and its wording.
  Enforced by `another_wording_takes_the_place_of_a_clause_s_and_the_clauses_are_told` in
  `products/clm/tests/pages.rs`.
- Added 2026-11-12. A wording with looks of its own takes a clause's place too
  (`put-clause-wording`, `view.putClauseWording(html, …)`): the new body is content as the paste
  command takes it (ADR 0044) — blocks with their kinds, text with its looks, lists, tables, and
  fields carried as themselves, each a field with a name of its own. The paste plugin owns the
  command, since it knows that content: it has the clause's own command change the title and
  empty the body, then writes the content there; everything written is the clause's, and struck
  out if the clause was left. One step. Enforced by
  `another_wording_brought_with_its_looks_takes_the_place_of_a_clause_s` in
  `products/clm/tests/pages.rs`, one check in `web-test`, planted bugs in `tools/mutants/clip.py`.

- Added 2026-11-14. A clause is folded down to its title in one user's view, in the document
  as whole as before: ADR 0064.
- Added 2026-11-14. The body of a clause is one thing for everything that is done with a
  clause (`clause::body`): the blocks that carry its name, and what stands among them after
  the title (`clause::among`, the rule the file for the old editor nests a body by) — a
  table, and a clause inside the clause.
  - A table says its clause too. One made where a block of a clause stands before it — by
    the table command, by a wording put in, by a clause pasted — is claimed by the clause as
    the change is made sound (`claim`, a normaliser; only what the change itself made, so a
    table that stood after a clause stays its own); the import says it of every table in an
    old clause's body, and the file for the old editor writes a table in the body of the
    clause it says. So a table that stands last in a clause is the clause's.
  - Left: every block of text in the body is marked (`clause-left`) and struck out in grey —
    the clause's own, those in the cells of its tables, and a clause inside it from its title
    down, whatever that one says of itself; a title so marked is not counted. The lines of a
    table are drawn as before: it is its words that are struck out. Taken again, each is as
    it says of itself. The marks are kept in step by the commands about clauses, by `claim`
    and by a wording put in; what is done to the body by other means is marked at the next.
  - `remove-clause` takes the whole body out, tables and the clause inside too — so the file
    to sign, which is the document with the clauses that were left taken out, is without
    them (PDF, Word, HTML, words). `unwrap-clause` leaves a table an ordinary table and a
    clause inside a clause of its own.
  - Another wording takes the place of the whole body: `set-clause-wording` rewrites the
    clause's own blocks of text and takes out what else the body held; `put-clause-wording`
    makes everything it writes the clause's, the words after a table and a table at the
    start or the end too. `pick-clause-body` picks the body whole — from the end of the
    title where a table stands first, to the start of the block after where one stands last
    — and `view.clauseHtml` reads it so: a wording read and put back is the same wording,
    with every table once.
  - `ask('clauses')`: `text` is every block of text of the body, a cell a line; `first` and
    `last` are the first and the last block of text that stand in the body themselves.
  Enforced by `a_table_made_in_a_clause_is_the_clause_s_in_all_that_is_done_with_the_clause`,
  `a_wording_with_tables_is_the_clause_s_whole_and_a_table_that_stood_there_stays_its_own`
  (`products/clm/tests/pages.rs`), `what_stands_in_a_clause_that_was_left_is_left_with_it`
  (import tests), `what_is_folded_of_a_clause_is_what_is_written_in_its_body` (export tests),
  `the_file_to_sign_is_without_the_tables_and_the_clauses_inside_a_clause_that_was_left`
  (`products/clm/server/tests/print.rs`), six checks in `cargo xtask web-test`
  (`clause_table_checks`); planted bugs in `tools/mutants/clause_body.py` (22, all caught).
  A table of one cell in a wording is read as a table (ADR 0044: it is picked with the
  blocks around it, or with the title's end, and so is among what is picked) and put back as
  one. Given up: documents moved before this say no clause on
  their tables — one among a clause's blocks is the clause's by `among`, one that stood last
  in an old clause's body is not until the document is moved again or the table made anew.

## Enforced by

| Decision | Enforcing artifact |
| --- | --- |
| 1, 3, 4, 5 | `a_clause_is_a_numbered_title_and_the_blocks_that_say_they_belong_to_it`; three checks in `cargo xtask web-test` |
| 2 | `commands_about_clauses_refuse_what_makes_no_sense` |
| 6 | `clauses_come_over_as_a_title_and_blocks_that_say_their_clause` in `products/clm/import/tests/import.rs` |

## What this gives up, recorded

- (Until 2026-11-14 a table put inside a clause did not say its clause; it does now, see
  above.)
- Nothing stops blocks of one clause from standing apart, with blocks of another between them. A
  clause is whatever carries its name.
- Titles are counted among the children of one node: titles inside a table cell are counted on their
  own.

## Not built yet

Other wordings of a clause shown and swapped in (they travel in `clause-data` unread), the
explanation of a clause, a title that is hidden, the body of a clause that was left shown as left and
kept out of the exported file, the clause library's panel and the controls beside a clause, clauses
from the picked blocks, erasing backwards in an empty title taking the clause away, numbers in
levels (1.1) and in Arabic letters, the number written in the exported JSON for the server.
