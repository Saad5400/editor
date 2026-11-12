# 0020 — Moving the old documents under the server

Status: accepted, 2026-11-12. Source: the methodology's one move of all documents, once; ADR 0013
(the server), ADR 0014 (the import).

## Decisions

1. `ed-clm-migrate <file> <directory>` reads old documents, one a line — the name each is to be kept
   under, a tab, the old document as JSON — makes each into a document of this editor (ADR 0014) and
   puts it under its name in a directory the server serves (ADR 0013). It says what it moved, what it
   did not and why, and what was left out in all; it ends in failure if any document was not moved.
2. A document is put under a name by `ed_bind_server::seed`: the document as the first checkpoint of
   the name's store. A name that already has anything stored is never written over: moving twice is
   harmless, and a document people have written in is safe from the mover.
3. A document that is put there is written by no user's number: the import writes as the founder, and
   the first person in the document's room is given the first user's number as in any room.
4. Nothing of the move is special to the server afterwards: a moved document is opened, written in,
   stored and started again like one that was begun empty.

## Enforced by

| Decision | Enforcing artifact |
| --- | --- |
| 1, 4 | `cargo xtask sync-test`: an old document moved before the server starts, a second one refused, the first opened in a browser with its text and its field, written in, and seen by a second page |
| 2, 3 | `a_document_made_elsewhere_is_put_under_a_name_once_and_served` in `bindings/server/tests/rooms.rs`; the second move in `sync-test` |

The 244 contract documents of a local CLM database move in a third of a second; one of them, opened
in the browser through the server, shows its logo, bars, tables and page numbers.

## Not built yet

The move run from CLM (which contract is which name, who may open it), the way back for a contract
that does not come over whole, a report per contract kept beside it, moving while the old editor is
still in use (a contract changed after it was moved).
