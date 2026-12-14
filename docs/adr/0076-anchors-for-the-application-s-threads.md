# 0076 — Anchors for the application's threads

Status: accepted, 2026-12-14. Source: the plan for discussions and suggestions (gap report "section ٣"). A comment (ADR 0039) keeps its words, its writer and its answers in the document, where every seat reads them and every saved version keeps them; the application keeps who may see a discussion, when it was written and who is told. And a range whose words are gone told no words and could be found again on other words.

## Decisions

1. An anchor is a range of the comment plugin's kind whose data is only the application's
   `thread`, the words it was put on and the `seq` the application says it was put at. It says
   nothing else: the discussion is the application's. Being of the comments' kind, the seats that
   write comments put anchors (`commenter` its own), and what leaves comments out leaves anchors
   out.
2. `add-anchor` places one by what is picked or by a block's name, as `add-comment` does; a thread
   has one anchor. `ask('anchors')` tells each with its `thread`, `quote`, `seq` and `detached`, and
   where its words stand while they do. `remove-comment` takes one away. Anchors are not comments:
   `ask('comments')`, the colour behind words and the Word file's notes leave them out, and none is
   answered. `view.showComment(thread)` and `view.onComment` take them as they take comments.
3. An anchor is detached when none of its words stand: they were taken out, their block was, or what
   was taken out was later dropped for good. Detached, it is told with the words it was put on and
   no place, and stays detached — words written again where its words were, or brought in from a
   cut, are other letters. One step back that brings its words back brings it back on them.
4. A live anchor is put only on the words of the block named. Looking for the words in other blocks
   is for bringing old notes over (`migrate`), and then only where one block alone holds them (or one
   alone also holds the words said to stand before and after them): an ambiguous note is put nowhere
   and the application keeps it as detached.
5. Suggestions are opened again (`reopen-suggestion`), and `ask('suggestions', { all: true })` tells
   the answered ones with the words they had, how they were answered, by whom (the number the
   server knows the answerer by) and the `seq` of the commit that did it.

## Enforced by

| Decision | Enforcing artifact |
| --- | --- |
| 1–4 | `an_anchor_carries_only_its_thread_and_never_moves_to_other_words` in `bindings/wasm/tests/session.rs` |
| 2 | the comment check in `cargo xtask web-test` |
| 5 | `what_is_suggested_is_seen_told_and_accepted_or_rejected` in `bindings/wasm/tests/session.rs` |

## Not built yet

- Anchors on a field, a picture, a cell or a whole block as such (they are on the characters that
  stand for them).
- Who wrote an anchor as the server knows them, rather than the actor number.
- A file with every suggestion taken, written by the server.
