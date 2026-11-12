# 0058 — Text that goes round a picture

Status: accepted, 2026-11-13. Source: `docs/remaining.md` (text flowing round a picture); what a
user of Word reaches for once a picture floats.

## Decisions

1. A picture that floats says whether the text goes round it (`image-wrap`, set by
   `set-image-wrap`); one that does not say so lies over the text as before, which is what every
   picture that came over from the old editor does.
2. Only the lines of the picture's own block go round it: the picture floats from that block's
   corner, so the room it takes is known where the block's lines are broken
   (`crates/inline/src/para.rs`, `Hole`), and nothing else needs to be told. A picture drawn
   down over other blocks lies over them.
3. A line that would stand beside the picture ends before it or starts after it — the picture
   takes the side its middle is nearer to — with eight points between; where less than half an
   inch would be left for text, the line stands under the picture instead. The room stepped
   over belongs to that line, above its text, so the lines of a block still stand one right
   under another and a page ends between them as it always did.
4. The Word file says the same (`wrapSquare` in place of `wrapNone`); HTML does not: a page of
   HTML has no such place for a picture.

## Not done

Text of other blocks going round the picture; text on both sides of one picture; a shape of
the room other than the picture's box.
