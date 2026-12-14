# 0063 — A field its writer filled flows with its line

Status: accepted, 2026-11-13. Source: the old editor's rule (study 07, variables: "filled,
single-line, no participant, non-image — the value wraps across lines like text; no width or
height"), which `docs/archive/parity.md` found missing: a filled field was a box at least as wide as it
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
3. The words take part in the line's breaks and justification as typed words would, but read
   in their own direction: they stand between two marks that set them apart from the line
   (U+2068, U+2069), so that a telephone number or a name ending in a full stop in a line of
   Arabic is drawn as it was written, as it was in a box — and they say nothing of the
   direction of a block that says none. Beside the field a caret stands at the side of the
   words' whole extent that the line's own direction gives it, and a press inside the words
   goes to the nearer of those two sides. The start and the end of a line that begins or ends
   inside the words are places on that line.
4. `ask('fields')` says `flows` and tells where the words start — the room they take on their
   first line — and, where they go on, the room on each further line (`lines`: `x y width
   height` of each, `;` between). A press on any of them finds the field. The shell offers no
   corner to resize it by.
5. Files are as before: HTML and the Word file wrote a field's words already; the PDF is drawn
   from the same layout.

## Not done

Words that flow in a field a party filled (the old editor kept its chip too). Room at the two
sides of the words. A least and a most size by kind.
