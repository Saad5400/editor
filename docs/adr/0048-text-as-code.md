# 0048 — Text as code

Status: accepted, 2026-11-12. Source: the old editor's `code` mark and `codeBlock` node (Tiptap's StarterKit; Ctrl+E). None of the 244 local contracts holds either, but both are in the old schema and come over.

## Decisions

1. Code is a look of text like bold (`code`, `toggle-code`, in `plugins/marks`): the text is set
   in a family whose letters are all one width (`Courier New`, where the page has it; the next
   family otherwise) on light grey. A font or a colour behind that the text says for itself has
   the last word.
2. There is no block of code: a block of code is a paragraph all of whose text is code, and the
   old documents' `codeBlock` comes over so. What a contract needs of it — a look — is all there;
   a block that keeps its line ends and is not wrapped is not built.
3. Ctrl/⌘+E in the shell. Pasted, what stands in `<code>`, `<kbd>`, `<samp>`, `<tt>` or `<pre>` is
   code (`0.0.code` of the paste command). Copied, it is its family and its grey, as any look: the
   files — Word, PDF, HTML — need know nothing of code.

## Enforced by

| Decision | Enforcing artifact |
| --- | --- |
| 1, 3 | `text_made_code_is_set_in_a_family_of_one_width_on_grey` in `products/clm/tests/pages.rs`; one check in `web-test`; planted bugs in `tools/mutants/code.py` |
| 2 | `what_has_no_like_here_is_left_out_and_counted_and_its_text_is_kept` in `products/clm/import/tests/import.rs` |

## Not built yet

- A block of code that keeps its lines unwrapped; `` ` `` typed around words.
- `<code>` written in what is copied (it is copied as its family and grey, and pasted so).
