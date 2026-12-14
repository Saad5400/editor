# 0056 — Notes

Status: accepted, 2026-11-12. Source: `docs/archive/remaining.md` (footnotes); the Word files gathered to try the editor on, whose notes were lost when they were read.

## Decisions

1. A note is a small number in the text and, under that number at the document's end, what is
   said about the place: one character that names its note (`note`, with its number kept on it:
   `note-number`) and one or more paragraphs after the last block of the document that say whose
   they are (`note-of`). The paragraphs are text like any other: written in, given looks, split
   into several, shown on the pages where they fall.
2. The plugin keeps them as they must be after every change that touches one (a normaliser):
   every number has its paragraphs and every such paragraph its number; a name met twice — a
   number copied — is a note of its own from the second on; the paragraphs stand last in the
   order of their numbers; the numbers count from one as the text reads. Erasing the number
   takes the note's words with it; one step back gives both again.
3. `insert-note` puts one in at the caret (`text`: its words; without, the caret goes into its
   paragraph to write them), `remove-note` takes one away — named, or the one the caret is in or
   after — and `ask('notes')` tells them with their numbers, words and places. No note stands
   in a note.
4. The number is drawn as a sign of its own kind (`Shown::Mark`): its text alone, small above
   the line, as wide as it is. HTML writes it as `<sup>`, plain words as `[1]`, Word as text
   raised small.
5. A Word file's notes — at the foot of a page or at the file's end — come over as notes with
   their words (`shell/docx.js`, by `insert-note` through the paste command).

## Not done

Notes set at the foot of the page their number is on (they stand at the document's end); a
note's words with their looks from a Word file (they come as plain words in one paragraph);
written into a Word file as Word's own notes (they are paragraphs at its end); a line between
the text and the notes.
