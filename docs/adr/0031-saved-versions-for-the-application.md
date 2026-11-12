# 0031 — The application saves versions of a document and goes back to one

Status: accepted, 2026-11-12. Source: the old application kept a row for every version of a contract and could show and restore any. The core keeps saved versions beside the log (study 06 §3.15: named ones kept, automatic ones only when a reader would see a difference) and can make a document read as an earlier version did; nobody could ask it to.

## Decisions

1. The application saves a document as it stands as a version (`Hub::save`,
   `POST /v1/docs/<document>/versions`): under a name, kept; or under none, saved only if the
   document reads otherwise than its last version. Any seat may save and list
   (`GET .../versions`): saving changes nothing in the document. A version says the commit it was
   cut after, its name, and when — by the door's clock.
2. Going back to a version (`Hub::restore`, `POST .../restore`) is writing: one transaction that
   makes the document read as it did, in the seat the pass names and checked as that seat's writing
   is, handed to everyone in the room. What still exists comes back under its own ids, so the names
   of blocks and fields hold. Nothing is lost by going back: the versions after it are still saved,
   and the way forward is to restore one of them.
3. A version's file is asked for like the document's (`GET .../pdf?version=<seq>`, ADR 0029).
4. Versions are kept when the server starts again.

## Enforced by

| Decision | Enforcing artifact |
| --- | --- |
| 1–4 | `the_application_saves_versions_of_a_document_and_goes_back_to_one` in `bindings/server/tests/rooms.rs`, also over a real socket; `tools/mutants/versions.py` |

## Not built yet

A version saved by the server itself now and then, versions pruned, a version taken away or named
anew, what differs between two versions told to the application (the core's redline) and shown on
the pages, versions in the shell.
