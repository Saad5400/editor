# 0063 — A field its writer filled flows with its line

Status: accepted, 2026-11-13. Source: the old editor's rule (study 07, variables: "filled,
single-line, no participant, non-image — the value wraps across lines like text; no width or
height"), which `docs/parity.md` found missing: a filled field was a box at least as wide as it
said, and long words broke inside the box, not with the line.

## Decisions

1. A field flows when it is filled with words, no party fills it, it stands in its line, and
   its box is one line tall (30 points at most) — `field::flows`. Any other field is a box as
   before: an empty one, one a party fills (its place was agreed with the party), one that
   floats, a signature, a tall one.
2. A flowing field is still one character of the document. Only the layout differs: where it
   sets the block's text it writes the field's words in the character's place, in the look of
   the text around them with the colour of a filled field behind them, and remembers which
   stretch of what it set stands for the character (`Para::stood`). Offsets go through that:
   no caret stands inside the stretch, a press inside it goes to the nearer side, a step goes
   over it whole, and picking the character covers its words on every line they are on.
3. The words take part in the line as typed words would: breaks, justification, and the
   direction of a block that says none (a block holding only a field filled in Arabic reads
   from the right).
4. `ask('fields')` says `flows` and tells where the words start — the room they take on their
   first line. The shell offers no corner to resize it by.
5. Files are as before: HTML and the Word file wrote a field's words already; the PDF is drawn
   from the same layout.

## Not done

Words that flow in a field a party filled (the old editor kept its chip too). Room at the two
sides of the words. A least and a most size by kind.
