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
