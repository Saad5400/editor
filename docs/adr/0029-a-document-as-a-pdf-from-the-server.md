# 0029 — A document as a PDF file from the server

Status: accepted, 2026-11-12. Source: ADR 0012 wrote pages as a PDF but left "a service for CLM" open; the old application made its PDFs on its own side, with a browser it kept for that (`ContractPdfExportService`). Here the pages a reader sees and the pages of the file are laid out by the same code, so the file needs no browser.

## Decisions

1. The server hands the application a document as a PDF file, as it stands at that moment
   (`Hub::print`, `GET /v1/docs/<document>/pdf` on the application's address, ADR 0028). Any seat may
   ask. The room is not held while the file is made: who is writing goes on writing.
2. The rooms know nothing of PDF: a server is given a printer — a function from a document and the
   plugins' registry to a file — or makes no such files and says so. The contracts' server brings
   one (`ed_clm_server::printer`).
3. The contracts' printer sets the pages in the fonts of a directory, read once when the server
   starts: each file is a font, its name saying the family and whether it is the bold or the italic
   of it (`amiri.ttf`, `amiri-bold.ttf`, `Amiri-Regular.ttf`). A family the document asks for and the
   directory has not is set in the first family, by name, that has the letters. A server started on
   a directory without fonts, or with a file that says it is a font and is not, does not start.
4. The same document makes the same file, byte for byte.
5. Pictures written into the document itself are in the file. Pictures the document only names the
   address of are in it when the application sends them along with its request (`POST .../pdf`
   with `{"pictures": {"<address>": "<base64>"}}`): signatures, what was uploaded. The plugins say
   which addresses a document names (`images` with `src`, `fields` with `value`). The server fetches
   nothing from addresses a document names.
6. Asked for a clean file (`"clean": true`), the contracts' printer leaves out the colours that
   mark fields — what only helps whoever fills the document in: the file that is signed and kept.

## Enforced by

| Decision | Enforcing artifact |
| --- | --- |
| 1, 2 | `the_application_is_handed_a_document_as_a_file_over_http` in `bindings/server/tests/rooms.rs`; `the_server_hands_the_application_a_document_as_a_file` in `products/clm/server/tests/print.rs` |
| 3–5 | `a_font_file_s_name_says_its_family_and_its_weight`, `a_contract_is_made_into_a_pdf_file_in_the_fonts_of_a_directory`, `a_printer_needs_a_directory_with_fonts_in_it` in the same file |
| 1, 3 | two checks in `cargo xtask sync-test`: the file asked for over HTTP holds what was written, on one A4 page; a long document's file has all its pages, its last words on the last — read back with `pdftotext` and `pdfinfo` |
| all | `tools/mutants/printer.py` |

## Not built yet

A file made once and kept
until the document changes, the application's own fonts handed over at run time, links, an outline
and tags in the file (ADR 0012).
