# 0023 — The door of a room: passes the application signs

Status: accepted, 2026-11-12. Source: ADR 0013 left "who may come in" open — the server let everyone in to do everything; ADR 0022 says what a party may do but nobody seated one. The application (CLM) knows its users and what each may do in each contract; the server knows neither and must not ask a database of its own.

## Decisions

1. The server lets into a document's room only who shows a pass the application signed. A pass
   says which document, who the bearer is (as the application names them), which seat they take
   there, and the last second it is good at. It is five lines of text — `v1`, document, who, seat,
   that second of Unix time — in base64 for URLs without padding, a dot, and the lines'
   HMAC-SHA256 under a secret the application and the server share, in hexadecimal. Any language
   writes one in three lines; the server keeps no list of users and asks nobody.
2. A pass is checked before the room is opened: who is turned away learns nothing about the
   document and leaves nothing stored. The signature is compared in constant time. A pass for
   another document, for a seat nobody knows, changed after signing, or past its second is refused
   with the reason.
3. What a seat allows is the product's to say (`Door::known`, `Door::allows`; for contracts
   `Seat::named`: `owner`, `editor`, `suggester`, `reader`, `party:<name>`, ADR 0022). The room's
   policy asks it for every operation of every transaction, with the seat the actor holds; an actor
   nobody seated does nothing. So a reader's writing is refused where commits are ordered, and
   taken back in the reader's own editor by the refusal.
4. The room remembers who each actor is and their seat, also across restarts (`seats` beside the
   document's log). Coming back as an actor is only for who was that actor before — nobody writes
   under another's number — and takes the seat the pass shows now, so the application moves a user
   to another seat by signing the next pass differently.
5. The welcome names the seat, for the application's page to show what its user may do.
6. An editor is opened in the seat the welcome named (`Session::open_as`, the product's `seated`):
   what the seat does not allow is refused in that editor at once, with nothing written and nothing
   sent. That is for the user's sake; what keeps the document is the server's check.
7. The server program takes the secret from a file and refuses to start on one shorter than 32
   bytes. `--open` in place of the file serves everyone everything, and says so when it starts: for
   one's own machine only. The core still never reads the clock: the door is handed one.

## Enforced by

| Decision | Enforcing artifact |
| --- | --- |
| 1, 2 | `a_pass_is_what_the_application_signed_and_nothing_else` in `bindings/server/tests/rooms.rs`, with passes written by another language |
| 2–5 | `only_who_the_application_vouches_for_comes_in_to_do_what_their_seat_allows` in the same file |
| 1–3, 5, 7 | `cargo xtask sync-test`: passes signed in Python, a reader who cannot write, four ways of being turned away, a server that will not start on a short secret |
| 6 | `an_editor_opened_in_a_seat_refuses_at_once_what_the_seat_does_not_allow` in `bindings/wasm/tests/session.rs`; one check in `cargo xtask sync-test` |
| all | `tools/mutants/door.py` |

## Not built yet

A seat taken away while its holder is in the room (it holds until they leave or the pass's second
passes — the connection is not cut), passes that are good once only, more than one secret at a time
(for changing it without a pause), connections over TLS (a proxy's job today), limits on how much one
connection may send.
