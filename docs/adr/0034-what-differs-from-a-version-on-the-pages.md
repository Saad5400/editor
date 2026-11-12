# 0034 — What differs from an earlier version, shown on the pages

Status: accepted, 2026-11-12. Source: the old editor compared two versions of a contract side by side (`VersionHistory`, `useVersionComparison`). The core says how a document differs from an earlier version of itself by id (`Document::redline`, study 06 §3.15); ADR 0031 saved versions for the application but showed nothing to whoever writes.

## Decisions

1. An editor is handed an earlier version of its document — its snapshot — and shows on its own
   pages how the document differs from it (`Session::compare`, `view.compare`): what was written
   since is laid over in green, what only changed its look in yellow, a block whose kind or setting
   changed, or that was moved, in blue; where something was taken out stands a red stroke, at the
   place it was. The document is read as it is now: nothing that is gone is drawn back into it.
2. The same is told, a record each (`what`, the `text` it is about, where it stands), for a list
   beside the pages; the text of what was taken out is read from the earlier version.
3. The marks are the application's kind (ADR 0027): held by ids, no part of the document, seen by
   nobody else, gone when the comparing ends.
4. Going back to the version is the editor's own writing (`view.restoreTo`): one transaction through
   its seat's policy, sent to everyone, undone by one step.
5. Whoever is in a room asks the server for the list of saved versions, for one of them, and to
   save the document as it stands under a name (`link.versions`, `link.version`, `link.saveVersion`).
   Any seat may: none of it changes the document.

6. A version is also read *against* an earlier one, on a page of its own (`mount` with `snapshot`
   and `against`, `Session::open_against`): what was taken out since stands in the text again
   where it was, with a red line through it and looking as it did; a block that went whole
   stands again, as what it was, under the block it stood under; what was written since has green
   behind it. `view.differences()` tells each, what went where it stands struck. The document on
   such a page is nobody's — the later version with what went written back into it by nobody's
   hand — so the page is for reading: it is in no room, and nothing done there is sent. The
   document people write in is never the one shown this way, so decision 1 holds for it.

## Enforced by

| Decision | Enforcing artifact |
| --- | --- |
| 1–4 | `how_the_document_differs_from_an_earlier_version_is_shown_and_told_and_it_goes_back` in `bindings/wasm/tests/session.rs` |
| 5 | `the_application_saves_versions_of_a_document_and_goes_back_to_one` in `bindings/server/tests/rooms.rs` |
| 6 | `a_version_read_against_an_earlier_one_shows_what_was_taken_out_struck_where_it_was` in `bindings/wasm/tests/session.rs`; one check in `web-test`; planted bugs in `tools/mutants/against.py` |
| 1, 2, 4, 5 | two checks in `cargo xtask sync-test`: a version saved from a page, the differences told, the document sent back to it for two pages |

## Not built yet

What was taken out shown struck through in the document people are writing in (there it is a
stroke and a line in the list; a page opened against the version shows it), rows and columns of a
table that went put back, the differences of tables' rows and columns told, a panel of versions in the trial page, versions saved by the server itself now and then.
