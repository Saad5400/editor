# 0060 — Notes at the foot of their page

Status: accepted, 2026-11-13. Source: `docs/archive/remaining.md` (ADR 0056 left the notes at the
document's end); what a reader of Word expects of a footnote.

## Decisions

1. A document says where its notes stand (`notes-at: foot`, set by `set-notes-place`); said
   nothing, they stand after its last block as before. Nothing else of a note changes: its
   words are still the paragraphs after the document's last block, in the model, in the Word
   file, in HTML, for a search and for a count of words. Only the pages set them elsewhere.
2. A plugin tells the layout which blocks are set at the foot of pages and what place in the
   text each belongs to (`Registrar::asides`, `ed_layout::Aside`). A flow leaves those blocks
   out. A page is made as before; then the blocks whose place the page shows are laid out as
   wide as the page's text, and where there are any the page is made again shorter by their
   height — but never leaving its text less than an inch — and the blocks whose place is
   still on it stand at the foot of its text, one under another, under a short line
   (`Page::notes`). A place that went to the next page takes its note with it.
3. They are parts of the page like the blocks at its head and foot: clicked, written in,
   picked, found by a caret (`paint::boxes`, `Paginator::pages_of`).
4. A page is found by what the flow holds, and these blocks are not in it: when a block set at
   a foot is another block, or holds other words, than when the pages were made, every page is
   made again. Writing in a note in a very long document is therefore slower than writing in
   its text.
5. Read on a small screen there are no pages and no feet: the notes are where the model has
   them, at the end.

## Not done

A note too tall for its page going on at the foot of the next (it is set whole, and may reach
into the margin); notes in the columns of a page set in columns (they are as wide as the page's
text). The Word file writes them as Word's own footnotes since ADR 0079.
