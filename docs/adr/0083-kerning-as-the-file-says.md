# 0083 — Kerning as the file says, and a kerned word one word in the PDF

Status: accepted, 2026-12-15.

The editor shaped every run with the font's `kern` feature on. Word and LibreOffice kern a run only
where the file asks (`w:kern`, from a size up). Amiri kerns hard after a word's first ر, ز, د or و
(up to a fifth of the size): text read from a Word file broke its lines and pages elsewhere than
Word did (the 45-page booklet came out as 47), and in our PDFs `pdftotext` parted such words at the
gap (`ر يال`), which breaks search and copy.

## Decisions

1. **Kerning is a block setting, `no-kern`.** A text block that says it shapes its text without
   the `kern` feature (`TextStyle::kern`, `ed_text::Style::kern`); a change of kerning parts a run.
   It is a block's, as `text-size` is, so it survives a change of looks and a paste carries it.
2. **Native documents kern.** Without the setting text is kerned, as before: modern Word and
   LibreOffice kern new documents, and turning it off would move where pages start in 7 of 24 real
   contracts (none changed its page count). Nothing stored changes.
3. **A Word file's text kerns where the file asks.** `shell/docx.js` sets `no-kern` on a paragraph
   unless its style chain or the file's defaults say `w:kern` at or below its text's size (Word's
   rule; ten points where no size is said).
4. **The Word file says kerning.** A kerned run is written with `<w:kern w:val="2"/>` (from one
   point), so Word and LibreOffice kern what the editor kerns; an unkerned one says nothing.
5. **A word kerned apart stays one word in the PDF.** Painting marks the glyphs of a word whose
   gap inside, past the font's own widths, is over a twentieth of the size (`RunText::whole`). The
   PDF writer gives them one text, which `krilla` writes as an `ActualText` span. A right-to-left
   word's text is said letter by letter in the order its glyphs are drawn, each letter with its
   marks: poppler and PDFium lay a span out from the left and read it back as they read the
   glyphs. Only a word whose glyphs all had their own text told earlier in the file is spanned:
   readers without `ActualText` (pdf.js) read each glyph by that text, and `krilla` would otherwise
   map a new glyph to the whole word or to nothing.

## Consequences

Measured with `tools/fidelity/run.py`: the 45-page booklet read in comes out on
46 pages instead of 47 (mean bad 0.417 to 0.398, words lost 96 to 26), its Word export's words lost
fall from 153 to 13; 24 real contracts printed: words lost 3177 to 2192, mean bad 0.364 to 0.347;
no contract changes its page count. Over 11 of them the Arabic words that are not words of the
source fell from 1465 to 764 in poppler, 547 to 511 in PDFium and 2121 to 2038 in pdf.js. The first
word of a file made only of glyphs not yet drawn can still be parted. A Word file's mixed runs take
their paragraph's kerning.
