# 0033 — The application is told when documents change

Status: accepted, 2026-11-12. Source: the old application knew of every change because every change was a request to it; here changes go to the editor's server, and the application — its search index, its "last edited", its autosaved versions — would only know by asking each document in turn (`seq`, ADR 0030).

## Decisions

1. A hub tells whoever listens (`Hub::with_heard`) the name of a document and the number of its new
   last commit, whenever a change is committed: by someone in the room or by the application's own
   side. What was refused, where a caret is, a question asked and a version saved change nothing and
   are not told.
2. The contracts' server sends this on to the application over HTTP (`ed_clm_server::notifier`, the
   sixth argument of `ed-clm-server`): `POST` to an address of the application's, inside its own
   network, with `{"documents": [{"doc": "…", "seq": 7}]}` — what a second gathers in one message,
   each document once with its last commit, so that a document being typed in is one message a
   second and not one a letter.
3. A message that does not arrive is not sent again, and nothing waits for the application: the
   rooms never slow down for it. The application that must not miss a change also asks.

- Added 2026-11-12. The message is sealed: `x-editor-signature` is the body's HMAC-SHA256 under
  the secret the application shares with the server, so that the application takes news only from
  its server. One that is not answered with a 2xx is sent twice more, a moment apart, then given
  up. Enforced by `what_the_application_is_told_is_sealed_and_told_again_when_it_is_not_taken` in
  `products/clm/server/tests/print.rs`, which holds the value PHP gives for the same seal.

## Enforced by

| Decision | Enforcing artifact |
| --- | --- |
| 1 | `whoever_listens_is_told_when_a_document_changes` in `bindings/server/tests/rooms.rs` |
| 2, 3 | `the_application_is_told_that_documents_changed_once_for_what_a_moment_gathers` in `products/clm/server/tests/print.rs`, over a real socket |

## Not built yet

The message signed so that the application knows who sent it (it comes from inside its network),
who changed the document told along, people coming and going told, messages kept and sent again
when the application was away.
