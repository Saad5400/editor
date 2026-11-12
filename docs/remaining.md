# What is not built yet

One list, kept true: an item leaves it in the commit that builds it. The notes at the end of each
ADR say the same in more words; where they disagree, this page is the newer.
Last gone through: 2026-11-12.

## Asked for by name, next in line

Nothing: the four named on 2026-11-12 — writing in the head and foot of pages, what differs from a
version shown on the pages, the Word file, handles for a finger — are built (ADR 0019, 0034, 0035,
0036). What each still lacks is in the groups below.

## Writing and looks (what a user of the old editor would miss)

- Typing shortcuts beyond lists and titles (ADR 0037): a key for a title's level, three dashes for
  a rule, signs changed as they are typed.
- Picking across blocks that are not side by side: from outside a table into it; a whole
  column of a table (`pick-row` and `pick-table` pick a row and the table).
- Tables: the height of a row dragged, lines and padding of a
  single cell, a table wider than the page.
- Pictures: text flowing round one, moved by the mouse when it floats, a text read out in its
  place, cropping.
- Touch: the window scrolling while a handle is held at its edge, a menu beside what is picked
  (copy, cut, paste).
- A block dragged to another place by a handle (`move-block-up` and `-down`, Alt+Shift+arrows,
  move it a place at a time).
- Lists: Arabic-Indic digits and other digit policies, numbered titles, an outline of titles.
- Text: lengthened joins (kashida) in justified Arabic, tab stops, hyphenation.
- Links: a way to make and change one from the editor's page (the command exists).
- Versions: what was taken out drawn struck through where it was; two earlier versions compared.
- Heads and feet: other words on the first page (it can be left without: `skip-first`) or on even
  pages; sections with their own sheets.
- Footnotes; columns.
- A line under text being composed.

## Contracts

- Clauses: a swapped-in wording that keeps looks and fields (it is plain paragraphs now), the explanation, a hidden title, the body of a clause that was
  left, numbers in levels and in Arabic letters, the library's panel.
- Fields: a field that may
  no longer be changed once its party signed, what a field may be filled with by its kind, fields on
  the cover.
- Suggestions (ADR 0038 shows and answers them): what would be taken out struck through, a colour
  for each maker, one answered in part.
- Comments (ADR 0039 writes, answers and shows them): a seat that only comments, a thread kept
  once settled.
- PDF pages of another size than A4 in contracts that are a PDF.

## The file

- PDF (ADR 0040 gives it links that are followed and an outline of the titles): tags for readers
  that read aloud (PDF/UA) and for keeping (PDF/A), the document's title and author, the cover and
  the picture behind the pages.
- Word file: lists as Word's own numbering (their numbers are written out), a suggestion's
  changes of look as tracked changes, WebP pictures, a look in Word itself (checked with LibreOffice only),
  reading a Word file in.

## Server and application

- Inside CLM itself nothing is changed yet. `integrations/clm/` holds what goes there, ready to
  copy: the PHP that signs passes and calls the server (tried with CLM's own PHP against a running
  server), a Vue component over the editor's element (compiled, not run in a page), and the steps.
  Left for CLM: who gets which seat, the panels beside the pages, the move of production's
  contracts.
- Rooms closed when nobody has been in them for long; limits on what one connection may send; more
  than one server process for one document; a store on a database.
- A seat taken away while its holder is in the room; passes good once only; two secrets at a time.
- The message that documents changed signed and sent again when it did not arrive.

## Not tried

- Anything on a real telephone or tablet (touch is checked in a browser's emulation only).
- Composing with a real Japanese, Chinese or telephone keyboard.
- The contracts of production (244 local ones come over whole).
- Browsers other than Chromium.
- The Word file opened in Word itself (LibreOffice opens and prints it).
