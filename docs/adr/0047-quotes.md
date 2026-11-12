# 0047 — Quotes

Status: accepted, 2026-11-12. Source: the old editor's `blockquote` (Tiptap's StarterKit: a node around blocks, made by `> ` and by Ctrl+Shift+B). None of the 244 local contracts holds one, but the kind is in the old schema and comes over.

## Decisions

1. A quote is a block of text that says it is one (`quote`, on any block of text): a paragraph, a
   title, an item of a list. There is no node around the blocks: quotes that follow one another
   read as one quote, and a block is quoted or plain as it is made a title or an item — by what it
   says. It is a plugin of its own (`plugins/quote`), as the rule across the page is.
2. It is set in from the side its lines start at by 18 points, with a grey line down that side as
   tall as the block (`BlockStyle::barred`, drawn by the paragraph as the rule's line is: the core
   knows a line down a block, not a quote). In a block that starts at the right the line is at the
   right.
3. `toggle-quote` makes the blocks picked, or the caret's, quotes; where all are, plain. `>` and a
   space typed in an empty paragraph start one (ADR 0037). The key that starts a new block goes on
   quoting; in a quote with nothing in it, it ends the quote; the key that takes back, at a
   quote's start, makes the block plain. Ctrl/⌘+Shift+B in the shell.
4. In the files: Word has a border at that side of the paragraph and the indent; the PDF is what
   the pages draw; copied as HTML the quotes that follow one another are one `<blockquote>`, and
   a `<blockquote>` pasted — from here or elsewhere — is quotes (`0.quote` of the paste command).
5. The old documents' `blockquote` comes over as its blocks, each a quote (it was an indent).

## Enforced by

| Decision | Enforcing artifact |
| --- | --- |
| 1–3 | `a_quote_is_set_in_with_a_line_down_the_side_its_lines_start_at` in `products/clm/tests/pages.rs` |
| 4 | `quotes_that_follow_one_another_are_copied_as_one_quote` in `bindings/wasm/tests/session.rs`; the paragraph test in `crates/docx/tests/file.rs`; one check in `web-test` |
| 5 | `what_has_no_like_here_is_left_out_and_counted_and_its_text_is_kept` in `products/clm/import/tests/import.rs` |
| 1–4 | planted bugs: `tools/mutants/quote.py` |

## Not built yet

- One line down a run of quotes without the gaps between its blocks.
- A quote read from a Word file (its border and indent come as an indent).
