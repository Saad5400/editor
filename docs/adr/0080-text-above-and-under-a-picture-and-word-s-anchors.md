# 0080 — Text only above and under a picture, and Word's pictures the text goes round

Status: accepted, 2026-12-15. Source: the plan for page layout (section ١); ADR 0058 let text go
round a floating picture at its sides, and the Word reader still put such a picture in its line.

## Decisions

1. A picture the text goes round may say that no line stands beside it (`image-clear`, set by
   `set-image-wrap` with `clear`): the lines it reaches go on under it, as Word's wrapping top and
   bottom. It is one more fact on the room the picture keeps (`Hole::clear`, `Kept::clear`), so
   the blocks after it, handed that room by their holder, do the same.
2. The Word file writes it as `wrapTopAndBottom`; one going round at its sides stays
   `wrapSquare`. Both float from their paragraph, so the picture moves with its anchor.
3. Reading a Word file, a picture anchored in a paragraph of the body with any wrapping but none
   (`wrapSquare`, `wrapTight`, `wrapThrough`, `wrapTopAndBottom`) and counted down from its
   paragraph or line floats from that paragraph's corner, the text going round it; across, Word
   counts from the left of the column, and this editor from the side the paragraph's lines start
   at.
4. `images` tells `clear` of such a picture.

## Enforced by

| Decision | Enforcing artifact |
| --- | --- |
| 1 | `the_text_of_a_block_goes_round_a_picture_that_floats_and_asks_for_it`, `the_text_of_the_blocks_after_a_floating_picture_goes_round_it_too` in `products/clm/tests/pages.rs`; `tools/pdf/test.py` (a clause starts a picture's height lower) |
| 2 | `pictures_are_carried_in_the_file` in `crates/docx/tests/file.rs`; `tools/docx/test.py` (LibreOffice prints that clause under the picture too) |
| 3, 4 | "and a picture the text goes round only above and under, at its paragraph's corner" in `tools/web/test.py` |

## Not built yet

- A picture counted down from the page or the margin with text round it is still read into its
  line; counted from a character across, it is read as from the column.
- A paragraph that does not say it runs from the right is taken to run from the left when the
  place across is turned round, even where its letters are Arabic.
- Wrapping on one side only (`wrapText="left"`/`"right"`/`"largest"`), the distance Word keeps
  round a picture (`distT`/`distL`…: eight points here, always), a shape tighter than the box
  (`wrapTight`'s outline), and pictures in table cells or at the head and foot going round text.
- Shapes, text boxes and charts anchored in Word (`wps`, `wpg`): only pictures are read.
- Saving into CLM: the old editor's floats lie over the text, so `image-wrap` and `image-clear`
  are not carried through `products/clm/export` and `import`.
