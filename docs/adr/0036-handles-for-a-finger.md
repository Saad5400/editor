# 0036 — Handles to pick text by touch

Status: accepted, 2026-11-12. Source: on a telephone the old editor relied on the browser's own handles for picked text; pages drawn on canvases have none. A finger held in place picks a word (the shell, study 06 §3.7); more than a word could not be picked by touch.

## Decisions

1. The engine says where the two ends of what is picked stand — the end that stays, then the end
   that moves, each a caret's box on its page (`View::ends`, `Session::ends`) — and nothing where only
   a caret stands.
2. What is picked is turned round on request (`View::turn`, record 13): the end that stayed is the
   one that moves. Nothing else is new: a hand that draws an end sends the clicks that stretch a
   selection, as a dragging mouse does.
3. The shell shows a handle under each end after a touch, and none to a mouse: each hangs below its
   line and away from the other, with room for a finger (44 pixels) even where the two ends are a
   letter apart. A finger on a handle aims at the middle of the line above it, not at where the
   finger is. Taking hold of the end that stays turns the selection round first.
4. The handles are the shell's: no part of the document, not told to the others, gone with the
   selection. One that is held stays while the finger draws it across the other end, where for a
   moment nothing is picked.
5. A finger's tap puts the caret when it lifts, not when it comes down: a stroke that scrolls
   leaves what is picked, and its handles, as they are.

## Enforced by

| Decision | Enforcing artifact |
| --- | --- |
| 1, 2 | `the_two_ends_of_what_is_picked_are_told_and_taken_hold_of` in `bindings/wasm/tests/session.rs` |
| 3, 4, 5 | six checks in `cargo xtask web-test` on a page with a touch screen: the handles under a word a finger picked, each end drawn to another place, one drawn across the other, a stroke that scrolls, gone after a tap |

## Not built yet

- The window scrolling by itself while a handle is held near its edge.
- A menu beside what is picked (copy, cut, paste), a magnifier under the finger.
- A real telephone: checked in Chromium's touch emulation only.
