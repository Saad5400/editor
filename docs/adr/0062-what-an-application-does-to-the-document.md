# 0062 — What an application does to the document itself

Status: accepted, 2026-11-13. Source: the audit against the old editor's list (`docs/archive/parity.md`):
blocks a user types had no name, a locked view refused its own application, nothing took the
document out of a page, old JSON came in by one tool only, no template blanks to Tab through.

## Decisions

1. Every block of text is known by its own `id` — the id the model gave its node, written as a
   UUID — besides the name an application may give it (`ref`). `ask('blocks')` tells it, and
   wherever a command or `view.mark` asks for a `ref`, an id is taken: the name is looked for
   first, the id after. A block may not be named what reads as another block's id. Nothing new
   is stored.
2. `pick-block` picks text of a block by name or id and two offsets, so that every command about
   what is picked can be run on a block from outside; `add-block` stays a maker of paragraphs.
3. `view.run` takes `{ still }` (no scroll to the caret) and `{ force }` (run in the user's seat
   though `setEditable(false)` was said). A seat the server gave — a reader's — is not got round:
   `force` only undoes the view's own lock.
4. `view.snapshot()` gives the document's bytes, for an editor with no server.
5. `view.stops(places)` leads through places to fill with Tab and Shift+Tab. The places are the
   application's — block and offsets — and live in the view only: the shell moves the later
   places of a block along by how much the block grew while one was filled.
6. The server makes a document of a file written another way when it was given a reader for it
   (`Hub::with_reader`, `PUT /v1/docs/<doc>` with `{"import": …}`); the CLM server reads the old
   editor's JSON with `ed-clm-import`. Never over a stored document.

## Not done

Places to fill marked in the document itself; ids for table parts and pictures; a way back to
the old JSON.
