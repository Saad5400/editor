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
4. Not read: the sheet, heads and feet, notes, fields, column widths, styles
   beyond what makes a title, what floats. They are listed below, not guessed at.

## Enforced by

| Decision | Enforcing artifact |
| --- | --- |
| 1–3 | three checks in `cargo xtask web-test`: a file LibreOffice makes out of HTML is read in a real Chromium — title, text, both lists, table, link, looks, a paragraph from the right in the middle — and a file that is no Word file puts nothing in |
| 1–3 | a fourth check there: the Word file this editor writes (ADR 0035) is read back with its title and its text |
| 2 | the tests of ADR 0044's command |

## Not built yet

- The sheet's size and margins, heads and feet, footnotes, comments and tracked changes as
  suggestions and comments here.
- Column widths, the lines and shades of a table (cells that lie over others are read so).
- Pictures that float, shapes, text boxes; a picture kept through the application's `upload`.
- A file made by Word itself has not been read (LibreOffice's are); a file from the server's
  side (`POST` a `.docx` to make a document) is not there.
