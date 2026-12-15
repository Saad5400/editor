# 0084 — Where a line's room goes, the height Word is given, and Word 2010's justifying

Status: accepted, 2026-12-15.

A line of the editor stood elsewhere than in Word and LibreOffice, measured with `tools/fidelity`.
The editor shared the room a line height adds (or takes) half above and half below the text, as a
web page does. LibreOffice, opening a Word file, puts a proportional line's room under the text,
an at-least line's above it, and an exact line's baseline at four fifths of its height (measured:
12 pt Amiri at 100, 150, 200 and 80 %, exactly 30 and 10 pt, at least 30 pt). A heading's text
stood up to half its added room lower than Word's.

A block whose lines are a share of their text's size (`line-of-size`, CLM's way) was written to
Word as an at-least height below one and a half times the size. Word and LibreOffice then make each
line as tall as the font's own metrics ask: Amiri asks 1.76 times its size in LibreOffice and 2.76
in Word (its `win` metrics), so headings at a line height of 1.4 and lines of 1 grew.

The Word file asked for Word 2013's rules (`compatibilityMode` 15). Under them Word, and LibreOffice
since 24.2, justify a line by shrinking its spaces as well as widening them, so more words fit on a
line than in the editor, which only widens.

## Decisions

1. **A share's room is under the text; a least height's above it; an exact line's baseline at
   four fifths.** For `Leading::Font`, `Percent` and `Exact` (what Word files and the toolbar's
   share and exact heights give), as LibreOffice sets Word's lines. `Leading::OfSize`, a web
   page's way and CLM's, keeps half above and half below: CLM's documents do not move.
2. **Lines all as tall are written exactly that tall.** When every line of a block set by a share
   of its size has the same height, with no picture in a line and no raised text, the Word file
   says that height, `exact`, whatever the share. A block whose lines differ keeps what it wrote
   before. A reader clips what reaches more than four fifths of such a line above its baseline,
   where the editor draws it over the line above.
3. **The Word file asks for Word 2010's rules** (`compatibilityMode` 14), which justify by
   widening spaces only. Word shows such a file as in compatibility mode. Under them a block that
   starts a page keeps its room above after a page break, so a block that says it starts a page is
   written with none, as the editor sets it at the top.

## Consequences

The 45-page booklet read in: mean bad 0.398 to 0.383, ink F 0.413 to 0.462, drift +3.7 to +0.9 pt;
its Word export against the editor 0.113 to 0.058, ink F 0.632 to 0.811. A file of each rule (the
paragraphs above) is drawn as LibreOffice draws it (bad 0.000, ink F 1.000).

Over 24 real contracts exported, a line's pitch in LibreOffice is now the editor's (30.0 pt against
29.95 before; a heading's 21 pt against 26.4). Mean bad 0.347 to 0.349: two contracts improve much
(0.345 to 0.090, 0.189 to 0.049), and those whose fields or tables come out shorter in LibreOffice
than in the editor lose the over-tall headings that hid it (one goes from 3 pages to 2).

Word 2010's rules: the booklet's Word export against the editor goes from 0.058 to 0.003 (ink F
0.811 to 0.991); three of the contracts from 0.210 to 0.200; the Word set does not move.

