# 0077 — Heads and feet of sections and of even pages

Status: accepted, 2026-12-15. Source: the plan for page furniture (gap report "section 3", E2). Until now one set of heads and feet stood on every page of every section (ADR 0019, ADR 0068), with a first page's own; Word files with heads of their own per section or on even pages lost them.

## Decisions

1. A head or foot story may say the section it is of (`of-section`: the id of the block the section
   starts at) and that it is even pages' (`even-only`), beside `first-only`. Without `of-section` it
   is the document's own; old documents have only those and show as before.
2. Linked by default, as in Word: a section without its own of a kind (every, first, even) shows
   the one before it's, back to the document's. A first page's own is not passed on. A story whose
   block no longer starts a section is not shown, and comes back with the section on undo;
   `remove-section` takes the section's own away with it.
3. A section's first page is a title's page where the section has a first page's own at either end,
   or its own every-page one says `skip-first`. There it shows its own, none where `skip-first`
   says so, and else every page's — on an even page too, as Word does.
4. With the root's `even-pages`, an even page (by the number it shows) shows the even one; where
   there is none it shows nothing at that end, as Word does.
5. Layout knows a page is its section's first (`Sheet.first`); the PDF and the Word writer read the
   same stories through the prose (`ProseSection.head`/`foot`, `End.even`, `Prose.even_pages`).
6. The Word writer names every part each section shows (default, first where it has a title's page,
   even where even pages are on) and says `evenAndOddHeaders`; parts that hold the same are one.
   `shell/docx.js` reads them back: a section that names the part the one before named, or one that
   says the same but for its page numbers, is linked.
7. Commands: `add-`, `remove-` and `set-page-head`/`foot` and `paste` `into` take `section`, `first`
   and `even`; `set-page` takes `even-pages`. Adding a section's own unlinks it; removing it links
   it again. `ask('ends')` and `ask('sections')` tell them.

## Enforced by

| Decision | Enforcing artifact |
| --- | --- |
| 1–5, 7 | `a_section_shows_its_own_head_or_the_one_before_it_and_even_pages_their_own` in `products/clm/tests/pages.rs` |
| 6 | `a_section_s_own_ends_and_even_pages_are_parts_each_section_names` in `crates/docx/tests/file.rs` |
| 3, 4, 6 | `tools/docx/ends.py` in `cargo xtask docx-test`: the editor's PDF and LibreOffice's print, page by page |
| 6 | the Word sections check in `cargo xtask web-test` |

## Not built yet

- The old JSON bridge (`products/clm/export`, `import`) carries only the document's own every-page
  head and foot, as before.
- Unlinking does not copy the one before's blocks into the new own story; it starts empty or with
  the words given.
- Parity is by the number a page shows, not by its place in the document; a section that starts
  on an odd page in Word is a section that starts on a new page here.
