# 0053 — Menus on the pages, ready

Status: accepted, 2026-11-12. Source: the reading of the old editor's whole list against this one (2026-11-12): it had a bar over picked text, a list at a `/`, a `+` beside a block and a list at the other button of the mouse; this one had only a finger's menu.

## Decisions

1. `shell/menus.js` gives `menus(view, options)`: the four of them, each left out by `false`.
   Like the toolbar (ADR 0052) they are the application's side of the bridge and use nothing an
   application could not: what they needed and the view did not yet tell was added to the view
   for everyone — `picked()`, `spot(place)`, `onKey`, `onPlus`.
2. The bar over picked text is a toolbar of its own, with the toolbar's items. It waits for the
   mouse's button to be let go, and a finger gets its own menu instead (ADR 0036).
3. One list serves the `/`, the `+` and the other button. At a `/` it shows everything and
   greys what cannot be put there; at the mouse it shows only what can be done. What was typed
   to ask for it is erased before the thing chosen comes, so one step back undoes the thing and
   another the typing.
4. The `/` opens the list only where it starts a block, and Escape leaves it a sign until the
   line changes: text that begins with a sign can be written.
5. What stands over the pages keeps its presses from the pages under it: no caret moves, the
   keyboard stays where it was.
6. The element takes them by an attribute: `<ed-editor menus>`.

## Not done

A menu on a picture; entries with a picture or under a group's name; an entry that opens a
second list.
