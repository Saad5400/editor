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

## Enforced by

| Decision | Enforcing artifact |
| --- | --- |
| 1–4 | `how_the_document_differs_from_an_earlier_version_is_shown_and_told_and_it_goes_back` in `bindings/wasm/tests/session.rs` |
| 5 | `the_application_saves_versions_of_a_document_and_goes_back_to_one` in `bindings/server/tests/rooms.rs` |
| 1, 2, 4, 5 | two checks in `cargo xtask sync-test`: a version saved from a page, the differences told, the document sent back to it for two pages |

## Not built yet

What was taken out shown as struck-through text where it was (it is a stroke and a line in the
list), two earlier versions compared with each other, the differences of tables' rows and columns
told, a panel of versions in the trial page, versions saved by the server itself now and then.
