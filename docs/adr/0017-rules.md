# 0017 — Rules across the page

Status: accepted, 2026-11-12. Source: the run of the import over stored contracts (ADR 0014, decision 10): ten of 244 documents hold the old editor's `horizontalRule`.

## Decisions

1. A rule is not a kind of node. It is an empty paragraph that says it is a rule (`rule` on the
   paragraph), drawn with a line across the text area through the middle of its one line. So a caret
   can stand on it, and it is split off, joined, erased, picked and undone as an empty paragraph is,
   with nothing new in the model, the layout's cutting of pages or the editing commands.
2. The inline layout knows a ruled block, not a rule (`BlockStyle::ruled`): a line of one colour
   across the block's box, on the piece that has the block's first line.
3. A rule holds no text. Text written into one makes it a paragraph again (a normaliser takes the
   attribute away), and the block split off a rule is a paragraph.
4. `insert-rule` puts a rule after the caret's block and the caret into a new paragraph after the
   rule; an empty paragraph becomes the rule itself. Only a paragraph can be a rule.
5. The import makes a rule of every `horizontalRule`.

## Enforced by

| Decision | Enforcing artifact |
| --- | --- |
| 1–4 | `a_rule_is_an_empty_paragraph_with_a_line_across_it` in `products/clm/tests/pages.rs`; one check in `cargo xtask web-test` |
| 5 | `what_has_no_like_here_is_left_out_and_counted_and_its_text_is_kept` in `products/clm/import/tests/import.rs` |

## Not built yet

A rule's thickness, colour and style (dashed, double), a rule narrower than the text area.
