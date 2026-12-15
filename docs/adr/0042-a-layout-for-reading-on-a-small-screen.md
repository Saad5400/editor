# 0042 — A layout for reading on a small screen

Status: accepted, 2026-11-12. Source: Saad, 2026-11-12: on a telephone the document should be shown as writing programs for telephones show it — easy to read, not "the print version" — with fields and inputs at places that make sense, and the print layout one choice away. A printed A4 page on a telephone is letters of three points.

## Decisions

1. A view is laid out for print or for reading (`Paginator::set_reading`, record 15,
   `view.setReading`). It is a choice of one user's view: nothing in the document changes, the
   server and everyone else are not told, and the files (PDF, Word) are always the printed ones.
2. For reading, the sheet is the one the view sets and nothing else of the document's: one column
   as wide as the window, in letters of their true size, with narrow margins. The document keeps
   the side it starts at.
3. What belongs to print is left out: the head and the foot of pages, the lines at the ends of
   pages, page numbers. Pages are a few screens long with nothing between them and no margin at
   their top or bottom: they read as one, a paragraph going on from one to the next as within one.
4. What floats on the printed page — a field or a picture put beside the text — stands on a line
   of its own after the words of the paragraph it is anchored to, so it parts none of them; a
   paragraph that holds nothing else shows it in its line. Its character stays where it is: the
   caret steps over it there, and the lines down go past it. Fields stay fields: they are clicked,
   filled and told as on the printed page. Source: Saad, 2026-12-15.
5. The shell lays out for reading when asked (`mount`'s `reading: true`), or by itself in a window
   narrower than 640 pixels (`reading: 'auto'`); a window that changes its width is read at the
   new width.

## Enforced by

| Decision | Enforcing artifact |
| --- | --- |
| 1–4 | `the_document_is_laid_out_to_be_read_on_a_small_screen_and_as_printed_again` in `products/clm/tests/pages.rs` |
| 1–5 | six checks in `cargo xtask web-test` on a page with a touch screen 400 pixels wide |

## Not built yet

- A table too wide to read in a narrow column scrolled sideways (its columns are made narrower).
- The size of the letters chosen by the reader; the reading layout offered on a wide window.
- Tried on a real telephone.
