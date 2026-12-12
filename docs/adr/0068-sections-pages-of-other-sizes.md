# 0068 — Sections: pages of other sizes, sides, margins and numbers in one document

Status: accepted, 2026-11-20. Source: the owner's request for page sizes (A4, Letter, Legal, A3, A5,
B5, any width and height) and for pages of one document that differ in size, side, margins and page
numbers, as Word's sections do. Before this a document had one sheet (ADR 0003, 0019): the root's
`page-width`, `page-height`, `margin-*`, `page-dir`.

## Decisions

1. **A section starts at a block of the document itself that says `section`** (an attribute of the
   document plugin, kept on a block whose parent is the root: not in a clause's body, not in a
   cell). Everything from one such block to the next is one section; what comes before the first is
   the document's own. A document with none — every document written before this, and every old
   document the importer reads — is one section on the root's sheet, as it was. A block, not a
   node of its own: nothing new to type over, delete, fold or carry, and Word too keeps a
   section's settings in a paragraph.
2. **A section says only what it changes.** The block carries the root's names (`page-width`,
   `page-height`, `margin-top|bottom|start|end`) and those of page numbers (decision 6); what it
   does not say is as the document says. So "the whole document" is the root, and a section is the
   root with a few things over it. One model, one set of names, one merge rule: every setting is an
   attribute, so two people setting two different things of one section both keep theirs, the last
   of two setting the same thing wins (the model's rule for attributes), and undo takes back a
   setting like any other change. A block split in two leaves the section and its settings on the
   first half (`stays_at_split`).
3. **Pages.** A section's block starts a new page (it is laid out with `break_before`): a page never
   holds two sections. Each page carries the sheet it was made on (`Page::sheet`), the block its
   section starts at (`Page::section`) and the number it shows (`Page::shown`). A page's section is
   the last that starts no later than the page; a page made on a guess whose first block turns out
   to start another section (after blocks folded away) is made again on that section's sheet.
   Everything that finds things on a page — clicks, carets, frames, painting, tables' grids — reads
   the page's own sheet. After an edit, pages are kept or taken over only while the sections (each
   start, its sheet and first number) are the same; where they are not, pages are made again from the
   first page whose sheet or section is no longer its section's, and the numbers shown are counted
   again on every page.
4. **What a command applies to.** `set-section` sets any of decision 2's settings (`null` takes one
   away):
   - with no `from`: the whole document — on the root, and taken away from every section; a section
     left saying nothing goes, so no page break stays where there was a section for nothing;
   - with `from` (a block of the document): from the section starting there, or one started there
     saying what the section it was in said; with `until` the settings stop before that block, where
     a section is started that gives back what was in force there; without `until` they hold to the
     end: later sections forget them.
   `insert-section` starts a section at the block of the caret (cutting a paragraph at the caret);
   `remove-section` (`id`) ends one. The question `sections` tells each section, the document's own
   first: its block (`id`, none for the document's own), its sheet as it stands, its numbers and
   `own` (the names it says itself).
   "This page only", "from this page on" and "this section" are the shell's (decision 11): it knows
   which block each page starts in and names them. A page that starts inside a block has that block
   start the section, which moves it whole to the new page — the one way to keep a section's pages
   of one sheet without cutting a block in two.
5. **Page sizes** are lengths, not names: presets are the host's (A4 595×842 pt, Letter 612×792,
   Legal 612×1008, A3 842×1191, A5 420×595, B5 499×709); orientation is width against height. Limits
   are those of `set-page` (72–5000 pt a side, margins up to 2000 pt).
6. **Page numbers** belong to a section and are drawn by the document plugin: `page-numbers`
   (`head-start|head-center|head-end|foot-start|foot-center|foot-end`, or `none`), `page-number-start`
   (the section's first page has this number; without it the numbers go on from the page before),
   `page-number-digits` (`latin` 1 2 3, `arabic` ١ ٢ ٣, `roman` i ii iii, `roman-upper`),
   `page-number-text` (`{page}` and `{pages}` in any words: `{page} / {pages}`, `صفحة {page} من
   {pages}`). `{page}` in the head and foot blocks says the page's shown number in its section's
   digits; `{pages}` is the document's number of pages.
7. **Head and foot blocks** stay the document's (ADR 0019): on every section, laid as wide as that
   section's text, with room taken from each section's own sheet.
8. **PDF**: every page is its own size (each page's `MediaBox` is its sheet; a backdrop is drawn as
   large as each page). **Field geometry** for signing (the server's `placer`, which CLM's
   `EditorGeometry` reads) tells each page's own `width` and `height` and each field's box on that
   page from that page's top left corner.
9. **Word.** Written: every section but the last ends with an empty paragraph holding a `w:sectPr` in
   its `w:pPr` (Word's place for it), the last in `w:body`; each with its own `w:pgSz` (`w:orient`
   where wider than tall), `w:pgMar` and `w:pgNumType` (`w:start`; `w:fmt` = `decimal`, `lowerRoman`,
   `upperRoman`; Arabic digits are `decimal`, which Word shows in the paragraph's own digits), and,
   where it shows numbers, a foot or head of its own holding the document's and a line with a `PAGE`
   field; a section without numbers among sections with them names an empty one, or Word would give
   it the one before. Read (`shell/docx.js`): each paragraph holding a `w:sectPr` ends a section
   (empty, it is dropped); the first section's sheet, head and foot are the document's, its
   `w:pgNumType` the document's numbers; every later section starts at the block after, saying its
   whole sheet, its `w:pgNumType`, and — where it names a foot or head of its own that counts pages
   — where and in what words its numbers stand.
10. **HTML** (the clipboard, `htmlOf`): a section's block carries its settings in `data-ed-set`
    (`section=1;page-width=…;page-numbers=foot-center`, `;` `=` `%` in words written `%3B` `%3D`
    `%25`), read back by this editor's paste; `html()` (HTML for others) leaves them out.
11. **Shell.** A reply's flag `SECTIONS` (32) says the document has sections; the shell then reads
    each page's sheet (`Session::page_sheets`) and shows pages of other sizes one under another,
    each in the middle of the widest; a page is found from a point by the tops kept, not by one
    height (`view.pageTop(page)`, `view.pageSize(page)`, `view.leftOf(page)`); fitting the width
    fits the widest page, fitting a page the tallest; a page drawn small (`thumbnail`) has its own
    shape; the ruler shows the caret's page and sets that section's margins.
    `view.ask('pages')` tells each page's sheet, orientation, shown number, section, first block
    and its section's numbers; `view.pageSetup(settings, { apply: 'document' | 'section' | 'from' |
    'page', page })` runs `set-section` for those pages.
12. **A contract that is a PDF** (ADR 0014): a page whose own size (`pdfSheets`) is not the
    sheet's is a section of that size, its picture over the whole page, and the page after it
    starts a section again on the document's sheet; its fields stand at their shares of the page
    as before. Before this such a page was drawn smaller inside the sheet, and a field put in the
    sheet's empty part landed at the page's edge in the signed file. Enforced by
    `a_contract_that_is_pdf_pages_of_another_size_is_set_on_a_sheet_of_that_size`.

## Not built

Other head and foot blocks per section and per even page (one set for the whole document);
sections of other column counts or directions; Word's "continuous" and "odd page" breaks (a section
always starts a new page); a section inside a clause or a cell.

## Enforced by

| Decision | Enforcing artifact |
| --- | --- |
| 1, 2, 4 | `products/clm/tests/pages.rs`: `a_section_break_starts_a_page_on_its_own_sheet`, `set_section_for_one_page_gives_back_the_sheet_after_it`, `the_whole_document_takes_away_what_sections_said` (with `insert-section` and `remove-section`); `bindings/wasm/tests/session.rs`: `pages_of_other_sheets_are_told_and_two_users_setting_one_section_keep_both` |
| 3 | random edits with `section` in `products/clm/tests/pages.rs` (every layout after edits equals one from nothing, sheets and shown numbers too) |
| 6 | `page_numbers_restart_in_a_section_and_are_written_in_its_digits` |
| 8 | `fields_on_pages_of_other_sizes_are_told_on_their_own_page` in `products/clm/server/tests/print.rs`; CLM `MixedPageSizesTest` |
| 9 | `each_section_is_a_sect_pr_of_its_own` in `crates/docx/tests/file.rs`; `sections_checks` (a Word file of two sections) in `tools/web/test.py` |
| 10, 11 | `sections_checks` in `tools/web/test.py` |
