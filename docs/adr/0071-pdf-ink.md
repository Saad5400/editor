# 0071 — Interpolated PDF ink

PDF viewers can scale a colour plane separately from its opacity mask. This
darkened the edges of magnified single-colour strokes when the transparent
pixels in a PNG contained black. The browser interpolates premultiplied RGBA.

Allow ed-pdf to use the existing png dependency directly. For a static, unprofiled
8-bit RGBA PNG with one visible colour, extend that colour under zero alpha before
embedding it. Preserve every opacity and visible colour. Only the export copy
changes. Cap the extra pixel buffer at 4 MiB per image and use the normal writer
for all other pictures. The writer caches each address once per document.
