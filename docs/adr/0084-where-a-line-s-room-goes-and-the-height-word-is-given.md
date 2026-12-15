# 0084 — Where a line's room goes

Status: accepted, 2026-12-15.

A line of the editor stood elsewhere than in Word and LibreOffice, measured with `tools/fidelity`.
The editor shared the room a line height adds (or takes) half above and half below the text, as a
web page does. LibreOffice, opening a Word file, puts a proportional line's room under the text,
an at-least line's above it, and an exact line's baseline at four fifths of its height (measured:
12 pt Amiri at 100, 150, 200 and 80 %, exactly 30 and 10 pt, at least 30 pt). A heading's text
stood up to half its added room lower than Word's.

## Decisions

1. **A share's room is under the text; a least height's above it; an exact line's baseline at
   four fifths.** For `Leading::Font`, `Percent` and `Exact` (what Word files and the toolbar's
   share and exact heights give), as LibreOffice sets Word's lines. `Leading::OfSize`, a web
   page's way and CLM's, keeps half above and half below: CLM's documents do not move.

## Consequences

The 45-page booklet read in: mean bad 0.398 to 0.383, ink F 0.413 to 0.462, drift +3.7 to +0.9 pt;
its Word export against the editor 0.113 to 0.058, ink F 0.632 to 0.811. A file of each rule (the
paragraphs above) is drawn as LibreOffice draws it (bad 0.000, ink F 1.000).
