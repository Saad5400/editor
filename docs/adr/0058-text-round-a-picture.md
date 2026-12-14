# 0058 — Text that goes round a picture

Status: accepted, 2026-11-13. Source: `docs/archive/remaining.md` (text flowing round a picture); what a
user of Word reaches for once a picture floats.

## Decisions

1. A picture that floats says whether the text goes round it (`image-wrap`, set by
   `set-image-wrap`); one that does not say so lies over the text as before, which is what every
   picture that came over from the old editor does.
2. The lines of the picture's own block go round it, and so do the lines of the blocks after
   it under the same holder, as far down as the picture reaches: a picture is most often put
   in a block of its own, and the words are in the next. The picture floats from its block's
   corner, so the room it takes is known where that block's lines are broken
   (`crates/inline/src/para.rs`, `Hole`); what reaches below the block is handed on by the
   holder that lays its children one under another (`crates/layout/src/flow.rs`, `Floats`;
   `Payload::keeps_out`, `Cx::kept_out`), counted from each child's own box. What is kept of a
   block's layout is kept for its content *and* the room it had to keep out of. A page's end
   lets go of it: on the next page the text is as wide as ever. A table after the picture
   does not go round it, nor does text in another holder (a cell, a clause).
3. A line that would stand beside the picture ends before it or starts after it — the picture
   takes the side its middle is nearer to — with eight points between; where less than half an
   inch would be left for text, the line stands under the picture instead. The room stepped
   over belongs to that line, above its text, so the lines of a block still stand one right
   under another and a page ends between them as it always did.
4. The Word file says the same (`wrapSquare` in place of `wrapNone`); HTML does not: a page of
   HTML has no such place for a picture.

## Not done

Text before the picture's block going round it (a picture drawn upward); tables and text in
other holders going round it; text on both sides of one picture; a shape of the room other
than the picture's box. Text only above and under a picture, and Word's own such pictures read
back, are ADR 0080.
