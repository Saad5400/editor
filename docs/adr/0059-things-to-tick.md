# 0059 — Things to tick

Status: accepted, 2026-11-13. Source: what a user of Google Docs or Word reaches for (a
checklist); `docs/archive/remaining.md`.

## Decisions

1. A list of things to tick is a kind of list like the others (`list: check`), and an item says
   whether it is ticked (`list-checked`). `toggle-list` with `kind: check` makes the items,
   `toggle-check` ticks and unticks, `ask('checks')` tells them with their places, and `[]` and
   a space typed where a block starts start one. The item split off a ticked one is not ticked;
   an item made another kind of list loses its tick.
2. The box is drawn, not written: the label a list gives is words, and no font that comes with
   the editor has a box to write. A label that is exactly the sign of an empty box or of a
   ticked one (U+2610, U+2611) is set as an object that draws one (`Shown::Tick`): four thin
   bars, and a smaller square inside where it is ticked. Files that have such signs get them:
   the Word file and HTML write the sign itself, plain words `[ ]` and `[x]`.
3. In the browser a press on the box ticks it (`boxAt`): the box stands before the item's first
   line at the side its words start at, which is found by asking where a caret would stand a
   little way into the words. The grip beside such a block stands further out.

## Not done

A tick drawn as a tick; ticked items struck through; a count of what is left to do.
