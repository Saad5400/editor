# 0037 — A marker and a space start a list or a title

Status: accepted, 2026-11-12. Source: the old editor's input rules (Tiptap's `BulletList`, `OrderedList`, `Heading`): `- `, `1. `, `# ` typed at the start of a paragraph.

## Decisions

1. A space typed after a marker that is all there is before the caret, in a plain paragraph, takes
   the marker away and makes the paragraph what the marker asks for. It is the plugin of that kind
   that listens (`Registrar::before` on `insert-text`): no table of rules in the core.
2. Lists: `-`, `*`, `•` dots; `1.` or `1)`, in the digits of either script, numbers counting from
   the number typed; `a.` letters; `أ.` the letters of the Arabic count. Titles: one to six `#`.
3. Nothing happens in a block that is an item or a title already, where text is picked, while a
   word is being composed, or for a marker nobody knows: the space is a space.
4. It is one step: undone, the paragraph is plain again with its marker in it.
5. A third dash typed in a paragraph that holds two dashes and nothing else makes it a rule, the
   caret going on in a new paragraph under it (the rule plugin listens; test
   `three_dashes_at_the_start_of_a_paragraph_are_a_rule`).

## Enforced by

| Decision | Enforcing artifact |
| --- | --- |
| 1–4 | `a_marker_and_a_space_typed_at_the_start_of_a_paragraph_start_a_list_or_a_title` in `products/clm/tests/pages.rs` |

## Not built yet

- (`[]`, `[ ]` and — ticked — `[x]` start a task; `>` and a space start a quote: ADR 0047.)
- Signs changed as they are typed (straight quotes to curved, two dashes to a long one).
