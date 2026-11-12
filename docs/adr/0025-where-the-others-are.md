# 0025 — Where the others are writing

Status: accepted, 2026-11-12. Source: ADR 0013 left "the others' carets" open. Study 06 §3.7: presence is not the document — it is neither ordered nor stored, and losing it loses nothing.

## Decisions

1. Where someone's caret is, or what they picked, is told by ids (the two anchors of their
   selection), so it stays put in everyone's pages while all of them edit. An editor writes it as
   bytes (`Session::selection`) and shows another's from those bytes under a number and in a colour
   the caller chooses (`Session::show_other`); bytes that cannot be read show nothing.
2. The engine draws the others on the pages (`View::set_other`, `Other`): what one picked is laid
   over in their colour, pale; their caret is a line in their colour. Both are drawn with the page,
   under the text, not with the user's own caret: they do not blink, and stay when the page loses
   the keyboard. A place the document does not have — the other wrote on, and their commit has not
   arrived — is shown nowhere until it does.
3. Names are the shell's to write: the engine says where each other's caret stands on a page
   (`Session::others`) and the shell writes the name there in the same colour. The name is whatever
   the application gives for who the pass said they are (`link.nameOf`).
4. The server passes it round the room and keeps none of it: a word of at most 64 bytes it does not
   read, sent on to everyone else with the actor and who they are (from their pass, ADR 0023); who
   comes in later is told where everyone last said they were; when a connection leaves the others
   are told so. Nothing is written to the log or the store, and a reader's caret is seen as anyone's.
5. The shell tells where its caret is at most every 80 ms, shows nobody while its own connection is
   away, and tells again on coming back.

## Enforced by

| Decision | Enforcing artifact |
| --- | --- |
| 1–3 | `the_others_carets_and_what_they_picked_show_on_the_pages` in `bindings/wasm/tests/session.rs` |
| 4 | `where_each_one_is_goes_round_the_room_and_is_not_kept` in `bindings/server/tests/rooms.rs` |
| 1–5 | `cargo xtask sync-test`: six checks with three browser pages — names, a caret where it stands in its owner's page, one that moves, a name written over it, a page closed, a page cut off and back |
| all | `tools/mutants/others.py` |

## Not built yet

A list of who is in the document beside the page, following someone as they move, the others shown
that someone is away rather than gone, carets in the head and foot of pages, a limit on how often a
connection may speak.
