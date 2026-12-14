# 0013 — The server of documents written by several people

Status: accepted, 2026-11-12. Source: the design study (not published), file `10-core-model-spec.md` §3.8–3.10,
`06-rust-architecture.md` §3.8.

## Decisions

1. One room per document (`ed-bind-server::Hub`). A room holds the document's sequencer and everyone
   connected to it. A transaction that arrives is put in order, stored before it is answered, and the
   commit is handed to everyone in the room, the sender included; nothing is transformed and nobody's
   change is merged by guesswork.
2. A document is kept in a directory of its own: the sequencer's log and checkpoints, and the next
   actor number. When the last one leaves a room the document is stored as one checkpoint. A document
   nobody wrote yet starts as the product's empty document.
3. The server gives each connection an actor number never given before for that document, also across
   restarts; numbers below 100 are kept for the founder of documents and for the server's own repairs.
   A transaction written as another actor is refused.
4. The server runs the plugins' normalisers on each commit, as the client does on each command, so
   that two changes that are each right and wrong together are put right once, by the server.
5. Messages are the words the bridge already speaks. A client says which document it comes into and
   then sends transactions; the server answers with who the client writes as and the document as it
   stands, then sends commits. What is refused is said with the reason and the connection stays.
6. The transport is WebSocket, one thread per connection (`serve`). The rooms themselves know no
   transport and are tested without one. The product's program (`ed-clm-server`) is the rooms, the
   product's plugins and a listening address.
7. In the browser, `shell/sync.js` comes into a room, makes the editor from the welcome, sends what the
   editor's outbox holds after every change and gives the editor the commits that arrive.

## Reopening a document from an edited snapshot

A snapshot can contain edits from an earlier room even when the new store
has no transactions or actor counter file. When decoding the checkpoint,
observe the actors of individual ids, text runs and id ranges. Include
acknowledged writers and the actors in the log. Allocate new actors after
all those writers and respect a higher counter already stored on disk.
Derived cell identities are outside the namespace of writing sessions.
Reserve the repair actor's counters through the end of any stored span.

This needs no change to snapshot or checkpoint bytes. A fresh room grants
no seats for the actors it discovers this way. A snapshot on its own does
not contain version history or access generations. Recover those from a
consistent backup of the document service.

## Enforced by

| Decision | Enforcing artifact |
| --- | --- |
| 1, 2, 3 | `two_people_in_a_room_write_one_document` (through a restart of the server) |
| 3, 5 | `what_cannot_be_done_is_refused_with_the_reason` |
| 6 | `two_people_write_one_document_over_real_connections`; `LAYERS` (`tungstenite` in `ed-bind-server` only) |
| 7 | `cargo xtask sync-test`: the server program and two pages of a real browser: each sees what the other writes, letters typed at the same time are all kept, undo takes back its user's letters only, a page opened later or loaded again is handed the document, the server starts again on what it stored (`tools/web/sync.py`) |

All tests in `bindings/server/tests/rooms.rs`.

## Not built yet

Who may come into a room and what they may do there (every connection is let in and may do
everything; CLM is to stand in front), a client that was cut off coming back as the same actor with
its unsent work, where the others' carets are, purging and saved versions driven from the server,
rooms closed when nobody has been in them for long, more than one server process for one document,
a store on a database, limits on how much one connection may send.
