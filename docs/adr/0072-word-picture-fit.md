# 0072 — Picture proportions in Word

The browser and PDF centre artwork in the available rectangle. Word used the
full rectangle for the picture even when the image had a different aspect
ratio. This distorted stamps, signatures and initials.

Allow ed-docx to use the existing imagesize library for PNG, JPEG and GIF
headers. Converted WebP images already reach this point as PNG. Read dimensions
once per distinct image and compute the inset for each use. A negative DrawingML
source crop adds equal transparent space at opposite edges. Original media,
object extents, anchors, wrapping and line layout stay unchanged. Unknown
dimensions retain the previous behaviour. The tests reuse one square stamp
in a wide inline box, a tall anchor and a square box.

Page-relative shapes nested in table cells disappeared from the printed file
in LibreOffice even with layoutInCell disabled. Anchor them to a one-twip
paragraph kept with the first row outside the outermost table. Retain normal
in-cell pictures and ordinary flowing text. A floating drawing has no effect
on its paragraph's line height.

For nonwrapping objects extending outside the text column, use their page
coordinates from the settled native layout. The server asks for this view
only for Word export. If the document cannot paginate, the existing prose
export remains available. Clipboard and HTML exports retain relative offsets.
Word still lays out editable text itself. A host paragraph can land on a
different page when a reader reflows text or splits a long table.
