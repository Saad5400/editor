# 0050 — Tab stops

Status: accepted, 2026-11-12. Source: the contracts gathered to try the editor on (ADR 0046): their Word files say tab stops in thousands of places — tables of contents with dots leading to the page numbers, lines to sign on, numbers set off from their text. A tab went to the next of one every 36 points and nothing else.

## Decisions

1. A block of text says the stops its tabs go to (`tabs`, `set-tabs`): up to eight, each how far
   it is from the edge the block's lines start at, what the text after the tab does there —
   starts, stands with its middle, ends — and whether dots lead up to it. Counted from the
   edge, not from where the text starts: an indent does not move them. Past the last stop, and
   where none is said, a tab goes to the next of one every 36 points, as before.
2. The text after a tab that ends or is centred at its stop pulls the tab's room in as it grows;
   text that does not fit before the stop stands right after what is before it. The line
   breaker counts lines so (`ed_text::next_line`), not only the painter: a line is as full as it
   will be drawn.
3. On a first line that starts before the others — a number hanging before its text — where the
   others start is a stop, nearer than any other: the number, a tab, and the text stands with
   the lines under it, as Word sets it.
4. Dots are drawn, not written: no character of the document is a dot of a leader.
5. In the files: Word's own tab stops both ways (`w:tabs`; its left and right are the start and
   the end of a line); the PDF is what the pages draw. Pasted blocks may say them
   (`0.tabs` of the paste command, with every other setting of a paragraph under its own name).
6. The stops a block says are kept small — one number a stop — because a block's style is copied
   wherever the block is set.

## Enforced by

| Decision | Enforcing artifact |
| --- | --- |
| 1–4 | `tabs_go_to_the_stops_a_block_says` in `products/clm/tests/pages.rs` |
| 5 | the paragraph test in `crates/docx/tests/file.rs`; `a Word file's paragraphs are set as its styles say` in `web-test` |

## Not built yet

- A stop that numbers stand at with their decimal signs under one another (read as one text
  ends at), a line or dashes leading up to a stop, a bar.
- Stops in the line at the head and the foot of pages, which are one text.
