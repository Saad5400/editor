# 0032 — A cover before the first page and a picture behind every page

Status: accepted, 2026-11-12. Source: the old application showed, with every contract, a cover and a page background that belong to the workspace's brand, not to the contract (`CoverPage.vue`, `BrandPageBackground.vue`): no stored document holds either.

## Decisions

1. Both are the application's to show and no part of the document: the shell is handed their
   addresses (`setCover`, `setBackdrop`, or `cover` and `backdrop` when it is made) and the engine
   knows nothing of them. They are not stored, not sent to the others, and not counted as pages.
2. The cover is a sheet of its own before the first page, as large as a page; the pages start after
   it, and a click, the caret and what is revealed are placed as before.
3. The picture behind the pages is drawn over the whole sheet of every page, under the text and
   under every mark.

## Enforced by

| Decision | Enforcing artifact |
| --- | --- |
| 1–3 | five checks in `cargo xtask web-test` |

## Not built yet

Both in the PDF the server makes (the application must hand the pictures over), fields on the
cover, a cover of several pages, a picture behind only some pages.
