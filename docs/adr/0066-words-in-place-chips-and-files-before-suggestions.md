# 0066 — Words shown in place in one view, chips at blocks, files as before the suggestions

Status: accepted, 2026-11-20. Source: CLM's review on its old pages. A reviewer's change to a
paragraph is kept by CLM, not in the document (`contract_review_edits`: the paragraph's words
before and after); the page of whoever decides it shows the proposed words in the paragraph's
place with a pencil at the paragraph's start, and the reviewer's own page shows what they wrote
in green and what they took out struck in red. Nothing of it is in the contract until it is
taken. ADR 0038 (suggestions) is the editor's own way to propose changes; ADR 0064 (what one
view folds away).

## Decisions

1. A view may show other words in place of a stretch of a block's text, or put words in where
   nothing is taken out (`view.standIn`). They are a resource of that view's pages
   (`ed_layout::StandIns`, by block), read when a block is laid out: the document is not
   changed, nothing is sent, the pages from the first holding a changed block are made again.
   Suggestions (ADR 0038) stay the way to propose changes inside the document; this is for an
   application that keeps proposals of its own and only shows them.
2. In the line, the words stand as one character of the block: the first character of the
   stretch is drawn as the words, the others as nothing (a zero-width space each), and words put
   in go with the character after them (or, at the block's end, the one before). So a caret,
   a click and every offset an application or a command uses still count the document's
   characters, and nothing of the text engine had to learn a new kind of stretch.
3. Their colours are given in the call or read from the page's CSS variables when it is made;
   a change of theme is a new call.
4. A chip of the application's — a small button with its own SVG — stands outside where a
   block's first line starts, placed by the shell from `ask('blocks')` as the grip is, and a
   press is told back with the chip as given. It stands over the grip: it says something the
   user is to answer.
5. A file asked for `as_before` reads as the document did before its open suggestions: each
   left, as `reject-suggestion` with no id leaves them, on a copy. The file to sign and keep
   (`clean`) is always so: what nobody accepted is not agreed. The Word file under review keeps
   showing them as tracked changes.
6. `view.caretHidden` hides the caret and the bar over picked text while an application's own
   box holds the user; `view.suggesting` is `view.suggest` as a property.

## Not done

- Words put in at the start of an empty block have no character to stand with and are not shown.
- Stand-ins do not follow edits by themselves: the application calls again after a change, as
  CLM does when the document changes.
- `view.html()` and `view.old()` in the browser have no `as_before`; the server's files do.
