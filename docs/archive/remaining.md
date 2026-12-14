# What is not built yet

One list, kept true: an item leaves it in the commit that builds it. The notes at the end of each
ADR say the same in more words; where they disagree, this page is the newer.
Last gone through: 2026-11-13.

## Asked for by name, next in line

Nothing: the four named on 2026-11-12 — writing in the head and foot of pages, what differs from a
version shown on the pages, the Word file, handles for a finger — are built (ADR 0019, 0034, 0035,
0036). What each still lacks is in the groups below.

## Writing and looks (what a user of the old editor would miss)

- Typing shortcuts (ADR 0037 makes lists, titles and rules of what is typed; keys make a title of
  a level, a list, and say where lines stand): signs changed as they are typed — `--` to a long
  dash, straight quotes to curled ones — which the old editor did not do either.
- Finding (ADR 0057 looks for words and replaces them): words as a pattern, a place found
  across two blocks, words at the head and foot of pages.
- Picking: from outside a table into it as whole cells (ADR 0043 picks cells from corner to
  corner, and `pick-column` a column).
- Tables: lines and padding of a single cell, a table wider than the page
  (rows and columns are made once more and moved a place; rows at the head and a column at the
  start are titles: `set-table-titles`; a table may start at the other side than its page:
  `set-table-side`).
- Pictures: a table, or text in another holder, going round a floating picture (ADR 0058: the
  text of its own block and of the blocks after it does; a picture is cut to a part of
  itself: `view.cropPicture`); its
  words (`alt`) are kept in the Word file and not yet in the PDF, which has no tags.
- Titles: numbers in other shapes than `1.1.` (titles that say so are numbered by their levels;
  `ask('titles')` tells the outline for a panel beside the pages).
- Pasted looks: of a style sheet in pasted HTML, a rule about a place or a state (`td p`,
  `a:link`), about an `id` or everything (`*`), which of two rules is the more exact (the later
  one stands), the short way of saying a font (`font:`), and the room around a block and
  between its lines. (What a sheet says of a kind of element, of a class or of both — `h1`,
  `.c2`, `p.MsoNormal`, several in one rule — is read as what the element says itself is:
  weight, slant, lines under and through, colour, the colour behind, size, family, where the
  lines stand and which side they start at; so a title Word made regular by its style sheet
  alone comes in regular.)
- Fonts: of a file that holds many weights, other axes than the weight (a width, a slant);
  more than a plain and a bold weight of one family (the two are said: `weights.txt`, and
  `weight` and `boldWeight` at mount).
- Text: lengthened joins (kashida) in justified Arabic, hyphenation (tabs go to the stops a block
  says: ADR 0050).
- Versions: rows and columns of a table that were taken out put back struck (a version is read
  against an earlier one on a page of its own — `mount` with `snapshot` and `against` — with the
  text and the blocks that went struck through where they were).
- Heads and feet: other words on even pages; sections with their own sheets (the first page
  has a head and a foot of its own where the document gives it one, or none: `first`,
  `skip-first`).
- A note too tall for its page going on at the next page's foot, and notes written to the
  Word file as Word's own (ADR 0056 gives notes; ADR 0060 sets them at the foot of the page
  their number is on where the document says so); columns for a part of a document, a title across all columns (ADR 0055 sets the
  whole text in two to four columns); small capitals; lines of other kinds along a block's edges (ADR 0051 gives
  a block a colour behind it and plain lines along its edges, and text small above or below its
  line).
- The line under text being composed, where that text runs over more than one line.

## What a user of Word or Google Docs reaches for (gone through 2026-11-12)

Built since that reading: things to tick (ADR 0059), finding and replacing (ADR 0057), clearing looks, a brush that copies
them, a count of words, line spacing, a page break and a paragraph's indent in the toolbar, a
bar at a picture with cutting. Not built:

- Spelling (ADR 0061 checks Arabic and English as they are written): words a user adds to a
  dictionary of their own kept by the editor, grammar, a language said for a stretch of text.
- On the ruler (`shell/ruler.js`: margins, a block's indents and its tab stops, each drawn
  to change it): a stop's kind chosen there (one put by a press is where text starts).
- A table of contents that follows the titles by itself (`view.contents()` and the bar's
  `contents` put one in and bring it up to date when asked; a box of signs no key types is in
  the bar too: `symbols`).
- Styles by name beyond the titles' levels.

## From using it by hand against Word and Google Docs (2026-11-12)

A reader who had not written the editor used it in a browser as a user would. What it found
that blocked or clearly fell short is fixed (a second click on an Arabic word, steps to take
back word by word and gone to, picked text drawn elsewhere, the pages scrolling while text is
picked, the keyboard kept beside the pages, a table's edge under the grip, a forgiving link
box, Word's lists and named colours pasted, a frame and handles on a picture, lists kept in
the window, the page keys by a window's height, F3). Left, all of them polish:

- Picking: nothing of that reading is left. (A second click held and drawn on picks word by
  word, the word key with the up and down arrows goes by blocks, the tab key picks what the
  cell it goes into holds, and a look taken back picks its text again.)
- Tables: nothing of that reading is left. (A new table's size is chosen from a grid under
  its button; a column's edge trades width with its neighbour alone; a sheet that is not told
  its side starts where the page around the editor does — at the right in an Arabic page —
  so a new table does too.)
- Toolbar: the line list shows its name where the block's own height holds; hints are
  the browser's. (On a screen narrower than 640 pixels the bar is one row drawn through
  sideways, its boxes whole in the window: `rows: 'wrap'` keeps it in rows.) (The bar is one stop of the Tab key.)
  (Colours are chosen from ready ones, with none at their head; the size list shows the size
  the block gives its text; a link has a hand over it and a small box at a click.)
- Looks: nothing of that reading is left. (A number typed with a bracket — `1)`, `a)` — keeps it;
  an item's number is set as its first words are — their family,
  size and colour; the line down a quote stands before an item's number, not over it.)
- The picture cut to size is shown in the middle of the window, not where the picture is.
  (A place found is shown below the find bar, not under it. The wheel keeps the place under the
  pointer where it is while the pages grow; the bar's `zoom` shows and sets their size.)
- For those who do not see the pages: a cell of a table is not said to be one, and it was
  not tried with a reader of screens itself (a title and an item of a list say what they are); what is typed is left to the reader's
  own echo of keys. (The letter, the word, the line and the block the caret comes to, what is
  picked and what an erasing key takes out are said in a live region; an application says what it did with `view.say`; Escape, then Tab, leaves the pages.)

## Contracts

- Clauses: an explanation with looks of its own (it is plain words; the old editor's comes over in `data`),
  numbers in levels and in Arabic letters, the library's panel. (A clause that was left is
  struck out on the pages and is not in the file that is signed; another wording is put in its
  place with its looks, lists and fields: `put-clause-wording`, `view.putClauseWording`. A clause
  is folded to its title in one view: `view.fold`, ADR 0064 — with its tables, which say their clause (ADR 0016), and
  the control beside the title is the application's.)
- Fields: fields on the cover (the cover is the application's, ADR 0032; the old documents' cover
  fields are told as left out when they come over); a date checked against its calendar's own months (a field of
  dates takes a year, a month of twelve and a day up to 31; a field chosen from takes its choices).
- Suggestions (ADR 0038 shows and answers them, each maker's in a colour of their own): one answered in part.
- Contracts that are a PDF: a sheet of its own for a page of another size (the document has
  one sheet — `pdfSheet: { width, height }`, in points, among the old document's attributes
  when the application sends it to be read; none said is A4 — and a page of another size or
  turned a quarter, said with `pdfSheets: [{ width, height, rotation }, …]`, is shown whole,
  fitted to that sheet, with its fields at their shares of it).

## What comes over from the old editor (ADR 0049)

- Measured against the old page, how many of 1,314 blocks stand on their old page is the
  font's to say more than the layout's: measured again on 2026-11-13 — the same before and
  after fields came to flow with their lines — 1,035 with Noto Naskh Arabic, 1,018 with Noto
  Sans Arabic, 990 with IBM Plex Sans Arabic (half of those within 63 pixels of where they
  stood), 656 with Tajawal, Almarai or Cairo, 465 with Amiri (112 before the old style sheet's
  sizes, lines and rooms were carried over; 767 was read on 2026-11-12 with another stand-in).
  With the families the contracts name set as the measuring machine's browser set them —
  Readex Pro at the weights 300 and 600 the old page used, Liberation Sans for Arial, DejaVu
  Sans for a family the machine has not — 1,043 stood on their old page, and the longest
  contract had its 33 pages. Measured anew later that day (twenty contracts, 1,317 blocks; the
  measurements and the command that takes them are kept outside the repository): 1,044 — and
  1,140 since a document that comes over says its pages end loosely (`page-ends: loose`), for
  the old page let a line stand alone at a page's foot or head and this editor, as Word does,
  did not. Where a paragraph still takes a line more here, the measuring
  browser (Chromium on Linux) had set each letter a whole number of pixels wide — a line of
  105 letters came out 591 pixels there and is 605 by the font's own widths, which is what
  this editor sets on every machine, and what a browser on Windows or a Mac comes near to. Of the rest, three contracts hold a table Word had fixed to a
  place on the page: the old editor drew it over the text and cut its end off at the page's
  foot; here it stands in the text and goes on to a second page. Left: a page that may end between a clause's title and its body, the step
  of a list's level, the room at a cell's sides — and the contracts' own fonts, which decide
  where lines break and are not on the machine that measures.

## The file

- PDF (ADR 0040 gives it links that are followed and an outline of the titles): tags for readers
  that read aloud (PDF/UA) and for keeping (PDF/A).
- Word file written: lists of levelled numbers (`2.1.3`) as Word's own (they are written out;
  the other kinds are Word's own lists), a suggestion's changes of look as tracked changes,
  animated WebP beyond its first frame, a look in Word itself (checked with LibreOffice only).
- Word file read (ADR 0046 reads text, looks, titles, lists, tables, links and pictures in the
  page, and its sheet and the words at the ends of its pages where it is opened as a new
  document): heads and feet with looks or pictures, tracked changes and comments (its notes come over
  as notes), column
  widths, what floats; a file made by Word itself; reading one on the server's side.

## Found by going through the old editor's whole list (2026-11-12)

Every line of the list at the end of the study's inventory (file 07) was held against the code by
a reader who had not written it. What it found and the groups above did not say, most seen first:

- **What comes over, lost**: `anchorId` (where a Word file's contents pointed: there are no
  links to a place inside the document); a link's `title` (its `target` and `rel` are not
  wanted: every link opens in a window of its own, without leave to reach back); a drawing written into
  the document that is more than one box of colour. None of these stands in any of the 244
  local contracts. (Since that reading: rows the old editor split off a cell taller than its
  page go back under their row, cell by cell — `rmRowId`, `rmLinkedTo`, told as `joined_rows`
  —, a block takes the tallest line height its text says, the pictures that
  floated over the page, pictures written into the document or kept under a file's name —
  `/media/<name>`, which the application answers —, cells merged the old editor's own way,
  columns that say their share, a field's choices and a clause's explanation in words all come
  over.)
- **The PDF the server makes**: no form fields to fill in a reader of PDF files. (A picture
  behind every page, a cover before the first and pages after the last are in it where the
  application asks — `"backdrop"`, `"cover"`, `"appendix"` — and fields are filled for one file
  alone with `"values"`.)
- **Menus on the page** (`shell/menus.js` gives a bar over picked text, a list at a `/`, at a
  `+` beside a block and at the other mouse button, and a bar at a picture that was pressed on): lists with pictures
  or groups' names in them, a list that opens to the side for a table's size.
- **Fields**: (one is dragged from the application's list onto the page and stands in the line
  or floats where it fell: `DRAGGED`, `view.putAt`); a field a party fills keeps its box when filled, and words longer than a line go on over lines inside it
  (one its writer filled stands in its line as words: ADR 0063; a field that says no size has its kind's usual one, and its corner is drawn by its kind's rules — a date no taller, a stamp and initials in their shape, none past 600 by 450 points); a calendar to pick a Hijri date from is the
  application's (a field says its date is Hijri — `calendar: 'hijri'` — and takes thirty days
  a month at most; a field chosen from may take the filler's own words too: `other`).
- **Whole-document words and HTML** are built (`/v1/docs/<doc>/text`, `/html`; `view.text()`,
  `view.html()`). Left: HTML with a style sheet of an e-mail's own, words with a separator the
  application chooses.
- **Pictures**: a pasted picture another site will not let the page fetch stays at its
  address (the others are handed to the application's `upload`). (A picture and a table may be
  kept as they are — `set-image-lock`, `set-table-lock` — and a table's lines have a colour. A picture keeps its
  shape while its corner is drawn and is no smaller than thirty points — the shift key frees
  it — and a dropped file floats where it fell where the application asks: `dropFloats`.)
- **Typing**: a picture typed as `![words](address)`; lines pasted with
  their numbers made a numbered list. (`**bold**` and its like as they are typed, a key for
  struck text, the erase key in an empty clause title and at the start of a title, and the
  paragraph after a table that ends the document are built.)
- **Smaller editors** are built (ADR 0054: `profile: 'text' | 'plain'`, or `without`): the
  server does not yet refuse what such an editor's user sends another way.
- **For the application's code**: the whole text with a separator of choice; no way
  back to the old JSON; `add-block` makes a paragraph (made anything else by `pick-block` and
  the command for it, as one step with `view.together`). (Every block has an `id` that names
  it; `pick-block` picks text by name and offsets; a view set read only takes what the
  application runs with `force`; `view.snapshot()` takes the document out of the page; places
  to fill are led through with `view.stops`; the server makes a document of the old JSON on
  `PUT … {"import": …}`.)
- **Notes of the old review**: put back by their block and words with `add-anchor` and
  `migrate: true`, which takes them only where one block alone holds them and leaves the rest
  for the application to keep as detached (ADR 0076): no step of the move runs it yet, and it is
  not tried on real notes.
- **Not carried at all**: the old stored versions, the old Yjs state.

## Server and application

- Inside CLM itself nothing is changed yet. `integrations/clm/` holds what goes there, ready to
  copy: the PHP that signs passes and calls the server (tried with CLM's own PHP against a running
  server), a Vue component over the editor's element (compiled, not run in a page), and the steps.
  Left for CLM: who gets which seat, the panels beside the pages, the move of production's
  contracts.
- More than one server process for one document; a store on a database (one message is at most
  8 MB, one connection is read at five hundred messages a second after a first six hundred, a
  room nobody is in is closed within two minutes and opened again from what is stored).
- Passes good once only (ADR 0045 gives and takes seats while their holders are in the room;
  the secret file may hold the old secret under the new one while the application changes it).

## Not tried

- Anything on a real telephone or tablet (touch is checked in Chromium's emulation, and the
  reading layout, a tap and typing in WebKit set up as an iPhone).
- Composing with a real Japanese, Chinese or telephone keyboard.
- The contracts of production (244 local ones come over whole).
- Safari itself on a telephone (`cargo xtask webkit-test` runs 252 of the browser's checks in
  WebKit, the engine Safari is built on, and `cargo xtask firefox-test` 244 in Firefox; composing
  and fingers that hold and draw are driven only in Chromium).
- The Word file opened in Word itself (LibreOffice opens and prints it).
