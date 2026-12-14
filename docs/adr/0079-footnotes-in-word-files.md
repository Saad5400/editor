# 0079 — Notes at the foot of pages as Word's own footnotes

Status: accepted, 2026-12-15. Source: the plan for page layout (section ١); ADR 0060 set notes at
the foot of their page in the editor and the PDF, and left them paragraphs at the end of a Word file.

## Decisions

1. Prose says what is set at the foot of pages (`Prose::footnotes`, from `Registrar::asides`): for
   each, the pieces of the body that are its words, and the one stretch that is its sign
   (`Stretch::foot`). The body still holds those pieces, so HTML and plain text read as before.
   Only blocks of the document's own are told so.
2. The Word writer writes the sign as Word's reference to a footnote and the words in
   `footnotes.xml`, under the number Word counts (`footnoteRef`), after the separator lines Word
   draws; not in the body. The first block's own label, the number, is not written again.
3. A document whose notes stand at its end writes them as before: paragraphs at the end.
4. Reading a Word file as a new document (`bringWord` with `sheet`), notes from its footnotes put
   the document's notes at the foot of pages (`set-notes-place`); endnotes leave them at the end.

## Enforced by

| Decision | Enforcing artifact |
| --- | --- |
| 1 | `notes_stand_at_the_foot_of_the_page_their_number_is_on_where_the_document_says_so` in `products/clm/tests/pages.rs` |
| 2 | `notes_at_the_foot_of_pages_are_word_s_own_footnotes` in `crates/docx/tests/file.rs`; `tools/docx/test.py` (LibreOffice prints the note at the foot of the first page); `tools/pdf/test.py` |
| 4 | "and its footnotes as notes at the foot of their pages" in `tools/web/test.py` |

## Not built yet

- A note too tall for its page going on at the foot of the next (ADR 0060).
- Notes written as Word's endnotes; a note's looks read from a Word file (its words come plain).
