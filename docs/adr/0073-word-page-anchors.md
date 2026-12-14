# 0073 — Editable Word page anchors and spacing

An object with a physical sheet index may belong to a paragraph that has
flowed to a different page. A Word drawing must have a host paragraph.
For paginated prose, choose an unannotated body paragraph near the middle
of the requested native sheet. This avoids depending on paragraphs near a
break. Keep the source, clipboard and unpaginated prose untouched. If a
sheet has no suitable host, retain the existing anchor. Leave annotated
passages, wrapped objects and tracked objects in place.

Paragraph-relative drawings in Word start above the space before their text.
Include that space in the vertical offset. Keep page offsets unchanged.

Preserve the document's loose page ending policy in Word's paragraph
defaults. Keep explicit page breaks and heading keep rules independent of
this choice. Use the separator paragraph between tables for their requested
spacing. Simple rows with a minimum height carry their vertical insets on
the text paragraph. This prevents the reader from adding them outside the
minimum, and lets the row grow when edited. Horizontal merges and nested
tables keep their usual margins. Multi-paragraph cells and vertical merges move only their top inset. Cell text with a uniform run size uses
that size for proportional leading.

Reflow in the reader can still change both page count and anchor locations.
Measure numbered blocks and the printed positions of the artwork separately.

Choose the paragraph whose center is nearest the target in the middle
third of the text area. Prefer hosts in the middle half when available. A deep footer can put the lower third of the sheet outside that
space. On a sheet containing only tables, use the first suitable table
starting there. The Word writer already lifts its page drawings into a
short paragraph just before the table. Skip annotated first cells.

For single-column sheets, consider short neighboring blocks in the first
half of the page. The first whole paragraph at the top stays with the next
block. Additional pairs in the top third qualify only when there is room
for the pair on the final sheet before the next manual break or document
end. If the final sheet is less than a third full, keep a short continuation
on the preceding page with its neighbor. Otherwise a reader can pull that
line back, collapse the gap before the next paragraph and lose the final
sheet. These hints introduce no manual breaks.

For a one-line paragraph dominated by a tall inline picture, account for
half the text descender in the gap above it. For text in a uniform family
and size, use the measured line height when all lines have the same height,
the natural font metrics would expand it and the current run has at least
1.5 em of room. Preserve flexible leading for mixed sizes, mixed families,
raised text and inline objects. The adjustment affects only the paginated
projection. It leaves ordinary prose, clipboard contents and the source
document untouched. Readers can still wrap lines differently.

A Word table can inherit the direction of a right-to-left section. In a
document with such sections, specify each table's physical direction,
including left-to-right tables and those in shared headers. Do the same
inside a right-to-left table. The logical order of cells stays intact.
Check the horizontal order of printed cell labels independently of the
number of rows, page numbers and paragraph text.
