# 0038 — Suggestions seen and answered on the pages

Status: accepted, 2026-11-12. Source: the old editor's suggestion mode (`tiptap-track-change`): a reviewer's edits shown in colour, accepted or rejected one by one. The core already keeps suggestions (study 06 §3.14): what is written under one is in the text and recorded on it, what it would take out is only proposed; nothing showed them.

## Decisions

1. A plugin (`suggest`) tells the open suggestions (`ask('suggestions')`): each one's `id`, `who`
   made it, the text it wrote (`inserted`), the text it would take out (`deleted`), the blocks it
   would join (`joins`), whether it changed anything else (`changed`), and — from whoever lays the
   document out — where it stands. The application's side asks the same over HTTP: it can see that
   a contract still has open suggestions before it is sent to be signed.
2. The same plugin answers them: `accept-suggestion` and `reject-suggestion`, with an `id` or, with
   none, every open one. Each is one step, undone by one step. Who may do which is the core's rule
   and the seat's: a suggester takes their own back and accepts none.
3. A session suggests on request (record 14, `view.suggest(on, who)`): from then on every command
   that writes goes into a suggestion made under that name. Writing on at the same place is one
   suggestion; after the caret was put elsewhere the next writing is a new one. One that holds
   nothing yet is used again, so that moving about opens none.
4. In the seat of a suggester the page suggests from the start (`mount`): what such a user writes is
   not refused, it waits for an answer.
5. On the pages, for everyone: a colour behind what open suggestions wrote, a fainter one behind
   what they would take out with a line through it, a red stroke where a block would be joined to
   the one before. A maker who gave a name has a colour of their own, one of eight chosen by the
   name, so it is the same on every page and in every document and is told with the suggestion
   (`color`) for a panel to match; one who gave none writes in green and takes out in red. The
   plugin says the colours through `lays_over`, as the comments' plugin does; they are marks over
   the text (ADR 0027), made again whenever the document changes, and no part of it.

## Enforced by

| Decision | Enforcing artifact |
| --- | --- |
| 1, 2, 3, 5 | `what_is_suggested_is_seen_told_and_accepted_or_rejected` in `bindings/wasm/tests/session.rs` |
| 1–5 | two checks in `cargo xtask web-test`; two in `cargo xtask sync-test`: a suggester's page and an owner's, and the application asking over HTTP |

## Not built yet

- A suggestion answered in part; a note written with it; the list beside the pages (the application
  draws it from `ask('suggestions')`).
- Comments in the PDF.
- Suggestions in the PDF: it prints what the pages show without the colours (the Word file has
  them as tracked changes: ADR 0035, decision 8).
