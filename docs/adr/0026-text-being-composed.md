# 0026 — Text being composed

Status: accepted, 2026-11-12. Source: study 06 §3.7 and the shell's status: text typed through a keyboard that composes — Japanese and Chinese spelt out, an accent waiting for its letter, the word lists of telephones — was not seen until it was chosen.

## Decisions

1. Text being composed stands in the document while it changes. Each change takes the place of what
   was composed so far (`insert-text` with `replace`: that many UTF-16 units before the caret, in
   the order the text is written). There is no second kind of text, nothing the layout or the model
   must know: what is on the page is the document.
2. `replace` works only at a caret, with that much text before it in its block, never cutting a sign
   in two; no text at all takes what was composed away. The text put in has
   the look of what it replaces.
3. Composing is typing: the composed text and the letters typed around it are undone together.
4. Others see the text while it is composed, as they see typing. A composition is not kept back
   until it ends: an editor that waited would show its user text the document does not have.
5. The shell follows the browser's composition events on its unseen field; if what was composed is
   no longer before the caret — someone else wrote there — the text goes in as typed. What some
   browsers say after a composition ends is not taken for typing a second time.

## Enforced by

| Decision | Enforcing artifact |
| --- | --- |
| 1–3 | `text_being_composed_is_replaced_as_it_changes_and_undone_with_the_typing` in `products/clm/tests/pages.rs`; `tools/mutants/compose.py` |
| 1, 3, 5 | five checks in `cargo xtask web-test`, composing through the browser's own input method calls |

## Not built yet

A line under the text being composed and under the part of it being chosen, the place of the word
list told for every keyboard (the unseen field stands at the caret), composing on telephones tried
on real ones, composing over text that is picked across blocks.
