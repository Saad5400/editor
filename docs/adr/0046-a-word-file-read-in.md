# 0046 — A Word file is read in

Status: accepted, 2026-11-12. Source: the product owner's measure for the editor — Word files in and out that really match (study 12). Contracts arrive as `.docx`; until now only what could be copied out of Word and pasted came over (ADR 0044), and the file itself could not be opened.

## Decisions

1. A Word file is read in the page, not on the server: `view.bringWord(file)`, and a `.docx`
   file dropped on a page. The shell unpacks the zip with the browser's own inflater and reads
   its XML parts with the browser's own reader (`shell/docx.js`); nothing in the file is run.
2. What is read is turned into the same content a paste is (ADR 0044) and goes in by the same
   command: checked the same way, at the caret, one step to undo. So a Word file read in can do
   nothing a user could not have typed.
3. Read: paragraphs and their runs with bold, italic, underline, strike, colour, a marker's
   colour or shade, size, font; titles by their style's name or outline level; items of lists
   by the file's numbering (dots, numbers, letters, Roman, abjad, Arabic-Indic) with their
   depth; where lines start and stand; tables with what their cells hold, cells that lie over
   others, tables inside them too; links that lead to an address; pictures drawn in a line, carried inside the document
   up to 3 MB each, with their size and what they show in words; text a tracked change
   inserted (what one deleted is left out).
4. Asked for (`bringWord(file, { sheet: true })` — opening a file as a new document), the
   document also takes the file's sheet: its size, its margins, the side it starts at; and the
   words at the head and the foot of its pages as one line each, the page's number and the
   number of pages that Word counts as numbers this editor counts.
5. Not read: notes, fields, column widths, styles beyond what makes a title, what floats, the
   looks and pictures of heads and feet. They are listed below, not guessed at.

## Enforced by

| Decision | Enforcing artifact |
| --- | --- |
| 1–3 | three checks in `cargo xtask web-test`: a file LibreOffice makes out of HTML is read in a real Chromium — title, text, both lists, table, link, looks, a paragraph from the right in the middle — and a file that is no Word file puts nothing in |
| 1–3 | a fourth check there: the Word file this editor writes (ADR 0035) is read back with its title and its text |
| 4 | a fifth check there: that file opened as a new document gives its sheet and its foot with the pages' numbers |
| 2 | the tests of ADR 0044's command |

## A long file, and many files

Added 2026-11-12. A file may hold more than one `paste` takes: it is handed over in parts of
four thousand blocks, each cut after a block of text and put into a new block under the one
before; a table of more rows than a table is made with is as many tables one under another.
Nothing of a file is left out without a word: a file of 217,000 words is read whole, in seven
seconds, onto 840 pages. `tools/web/corpus.py <directory>` opens every Word file of a directory
in the built editor and says of each whether it was read and laid out, how many blocks, pages,
tables and pictures it made, how long it took, and how many of the words LibreOffice reads in it
came over. Over 69 contracts gathered from public sources — 41 Arabic, 4 in two languages, 24
English, from one page to 840 — every file is read and laid out without a fault; the median
file has 99 in 100 of the words LibreOffice counts, the least 92 (LibreOffice counts the numbers
of numbered paragraphs as words; here they are labels).

## As its styles set it

Added 2026-11-12. A paragraph of a Word file is set by more than what it says itself: by its
style, the styles that one is based on, and what the file says of every paragraph. The reader
follows that chain for what a paragraph is set by — where its lines stand and start, its
indents (Word's hanging indent turned into this editor's: the first line where the block starts,
the others further in), the room above and below it, its lines (a share of what the font asks
for, an exact height, a least one), its tab stops (a nearer style's stop over a further one's, a
cleared stop gone), whether it stays with the next and starts a page — and for the look of its
text: a run's own settings, its character style's, then its paragraph's style's. The size a
paragraph's style gives is the block's (`text-size`), so that an empty line is as large as its
neighbours and what is typed there too; a run says a size only where the run or its own style
does. Enforced by `a Word file's paragraphs are set as its styles say` in `web-test`.

## Not built yet

- Heads and feet as written blocks with their looks and pictures (their words come over as a
  line), a first page's own; footnotes, comments and tracked changes as suggestions and
  comments here.
- Column widths, the lines and shades of a table (cells that lie over others are read so).
- Pictures that float in the text round them, shapes, text boxes; a picture kept through the
  application's `upload`. Letterheads, watermarks, the sheet's colour and the table of contents
  are read (ADR 0074).
- A file made by Word itself has not been read (LibreOffice's are); a file from the server's
  side (`POST` a `.docx` to make a document) is not there.
