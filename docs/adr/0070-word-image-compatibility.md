# 0070 — Keep WebP pictures in editable Word exports

CLM accepts WebP for document images and signatures. The browser and PDF renderer can draw
those files, but the Word writer previously skipped them. The application still checks media
ownership and provides the bytes. The editor owns format conversion.

Only the Word writer gains direct dependencies on the pinned image-webp and png codecs already
in the PDF dependency graph. It converts the first frame to PNG and keeps transparency. The
same source address reuses one media entry. Native PNG, GIF and JPEG keep their original bytes.

To bound the additional decoding work, the writer accepts up to 64 MiB of output pixels per
WebP and 128 MiB across the document. Invalid or over-budget files follow the existing missing
image path. These limits concern decoded pixels, not total process memory. A caller that needs
a complete archival record should verify the media inventory before distributing an export.

The DOCX test decodes the embedded PNG and compares RGBA bytes. A malformed RIFF fixture
continues to exercise omission of invalid data.
