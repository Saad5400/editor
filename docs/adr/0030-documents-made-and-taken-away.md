# 0030 — The application makes a document out of another and takes one away

Status: accepted, 2026-11-12. Source: the old application started every contract from a template — a row copied into another — and deleted drafts. Here documents are the server's (ADR 0013); a new empty one comes into being when its room is first opened, but a copy and a removal are the application's to ask for (ADR 0028).

## Decisions

1. `Hub::copy` makes a document as a copy of another as that one stands now
   (`PUT /v1/docs/<document>` with `{"copy_of": "<another>"}`). It is refused if anything is stored
   under the new name — a document is never replaced — or nothing under the other; asking makes
   nothing. The copy is its own document from then on: writing in it leaves the other as it was,
   and who sat in the other has no seat in it.
2. The copy keeps the other's ids, so the names of its fields and blocks, and what the application
   keeps about them, still fit. Its own actors are numbered after the other's: no number that wrote
   the model writes in the contract.
3. `Hub::remove` takes a document away for good (`DELETE /v1/docs/<document>`), and is refused
   while anyone is in its room. Under the name a new document then starts empty.
4. Both need a pass for the document made or taken away, in a seat that keeps documents
   (`Door::keeps`; for contracts the owner alone). The other document needs no pass of its own: the
   application that signs passes could sign that one too.
5. `Hub::info` (`GET /v1/docs/<document>`) says how a document stands without opening it for
   anyone: whether anything is stored under the name, the number of its last commit — which grows
   with every change, so the application can tell whether it changed since it last looked — and
   who is in its room, each as the application named them, with their seat. Any seat may ask.
6. `Hub::list` (`GET /v1/docs`) names the documents stored, for a pass made out for all documents
   (`*` in place of a name) in a seat that keeps documents. Such a pass opens no document.

## Enforced by

| Decision | Enforcing artifact |
| --- | --- |
| 1–6 | `the_application_makes_a_document_out_of_another_and_takes_one_away` in `bindings/server/tests/rooms.rs`, also over a real socket; `a_party_seated_to_sign_fills_its_own_fields_and_nothing_else` for who keeps; `tools/mutants/keep.py` |
| 1, 3, 4 | two checks in `cargo xtask sync-test`: a copy made over HTTP, opened in a browser page and written in; taken away only once the page is closed |

## Not built yet

A document made from the old editor's JSON through this way (the move is a program, ADR 0020), a
copy of a saved version, a document taken away kept for a while before it is gone, a copy whose fields are emptied.
