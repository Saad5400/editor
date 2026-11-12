# 0057 — Find and replace

Status: accepted, 2026-11-12. Source: the pages are canvases (ADR 0006), so the browser's own
search finds nothing in them — something every user of the old editor had without anyone
building it.

## Decisions

1. Looking for words is the view's, not a plugin's and not the document's: it changes nothing
   that is stored and nobody else sees it. `View::find` goes through all the text that is
   shown, keeps every place found by the ids of its ends — so a place stays on its words while
   the text changes around it — and lays a colour over each as one marked group.
   `View::pick_found` picks one place; replacing is picking a place and typing over it, so the
   plugins' rules, a reader's seat and suggesting hold for it as for any typing.
2. Words are compared as the eye reads them (`crates/engine/src/find.rs`): capitals as small
   letters unless asked otherwise; the Arabic short vowels, their like and the lengthened join
   passed over, in the text and in what is looked for; every shape of alef one alef. A place
   found ends after the signs written on its last letter. Whole words: neither neighbour is a
   letter or a digit. At most five thousand places.
3. The binding takes the words, two flags and a colour (`Engine.find`) and answers the count; a
   record of a request picks a place by its number (`Request.found`). The shell's view has
   `find`, `pickFound`, `replaceFound` — all places last to first as one step to undo.
4. `shell/find.js` is the ready bar (`finder(view)`): the command key with F and with H, Enter
   and Shift+Enter, Escape; it looks again when the document changes under it. The element
   has it unless `find="off"`; the toolbar has an item `find`.

## Not done

Words looked for as a pattern; a place found across two blocks; what stands at the head and
foot of pages; replacing with the looks of other text than the place's own.
