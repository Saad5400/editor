# 0040 — Links and an outline in the PDF file

Status: accepted, 2026-11-12. Source: ADR 0012 left out everything a PDF holds besides what its pages draw. The file that is signed and kept is read in a PDF reader: its links should be followed and its titles listed.

## Decisions

1. Where the links and the titles of a document stand on its pages is read from the layout
   (`Registry::landmarks`): the plugins say which text leads somewhere and which blocks are titles
   (ADR 0035, decision 7), the pages say where that text is drawn — a link over two lines is two
   boxes, one over two pages is on both.
2. `ed-pdf` writes them (`export_with`): each box is a place that leads to its address when
   clicked, and the titles are the reader's outline, each under the title of a lower level before
   it, leading to where the title stands. It still knows nothing of documents.
3. The server's printer hands them over with every PDF it makes, and calls the file what the
   document's first title says.

## Enforced by

| Decision | Enforcing artifact |
| --- | --- |
| 1, 2 | three checks in `cargo xtask pdf-test`, with `pdfinfo` and `qpdf`: the link where its words are drawn, the title listed and leading to its place |

## Not built yet

- Links inside the document (to a clause, a page), tags for readers that read aloud (PDF/UA), the
  file made for keeping (PDF/A), the document's author.
