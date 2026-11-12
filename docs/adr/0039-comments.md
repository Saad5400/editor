# 0039 — Comments

Status: accepted, 2026-11-12. Source: the old editor's comments (`CommentMark`, threads kept by the application). The core keeps ranges anchored to text (study 06 §3.13); nothing made or showed them.

## Decisions

1. A comment is a range of its own kind over the words it is about; what it says — who wrote it,
   which comment it answers, its words — is the range's data. It is no part of the text: writing
   one changes no letter, and it stays on its words while everyone writes around them.
2. A plugin (`comment`) makes them: `add-comment` about what is picked, `reply-comment` to one (an
   answer to an answer answers the first), `edit-comment`, `remove-comment` (with its answers: a
   settled thread). `ask('comments')` tells those that stand with their words, what they are about
   and where they stand; the application asks and writes the same over HTTP.
3. Who may: whoever may write or suggest, by the core's rule for ranges. A reader writes none. The
   seat `commenter` writes, answers, changes and takes away its own comments and touches nothing
   else: for someone who reviews a contract without writing in it.
5. A thread is settled (`settle-comment`, asked by any of its comments) and opened again
   (`reopen-comment`): settled, it is kept and still told, as `settled`, and its words are coloured
   no longer.
4. Plugins say what they want a colour laid behind on everyone's pages (`Registrar::lays_over`),
   read again whenever the document changes and when it is opened; the comment plugin says the words
   each thread is about. The binding lays them as marks (ADR 0027): no part of the document.

## Enforced by

| Decision | Enforcing artifact |
| --- | --- |
| 1–4 | `comments_are_written_about_text_answered_changed_and_taken_away` in `bindings/wasm/tests/session.rs` |
| 1, 2, 3 | two checks in `cargo xtask sync-test`: two pages and the application over HTTP |

## Not built yet

- Taking away only one's own comments in the other seats.
- The time a comment was written (the application knows when it was told of the change).
- The list beside the pages and the box to write in: the application draws them.
- Comments in the PDF (the Word file has them: ADR 0035, decision 8).
