# 0075 — The application runs the editor as a program

Status: accepted, 2026-12-14. Source: CLM is to run without the editor's server (the design in
`target/bg/future/serverless-design.md`, step S1). What the application asked the server's HTTP side
for (ADRs 0028, 0029, 0035) needs no room: a document in, a projection or a file out.

## Decisions

1. `ed-clm` (`products/clm/cli`) answers one request a process: the verb and its options on the
   command line, the bytes on its input, the answer on its output. `import` takes the old editor's
   JSON and answers `{snapshot, left_out, …}`; `read` takes a snapshot and answers what is wanted
   (`old`, `text`, `html`, `places`, or anything a plugin answers); `print pdf|docx` takes
   `{snapshot, …}` with the same fields `POST …/pdf` took; `outsider` takes `{snapshot, values}`;
   `replace-blocks` takes `{snapshot, old, blocks}`.
2. Exit 0 is an answer, 2 a request refused (what the HTTP side said with 4xx), 1 anything else.
   The reason is one line on the error output.
3. The answers are the server's, byte for byte: the same printer, reader and writers, moved out of
   `products/clm/server` and used by both until the server goes. The old JSON is written again as
   the server wrote what it was sent before it is read, since the ids the reader makes follow the text.
4. Fonts are read from `--fonts` only by what lays a document out.
5. `outsider` keeps only what was agreed and fails closed: fields filled as the application fills them
   (unknown ones passed over, `null` empties one, `reference_id` goes into its data), open
   suggestions left as before them, clauses that were left taken out, every range removed (comments
   are ranges; no kind is kept), and what was deleted purged. A copy that still holds a range, a
   suggestion or a left clause is refused, never handed over. A file printed `clean` is refused too when
   its open suggestions cannot be left.
7. `replace-blocks` writes the blocks the application changed in its JSON into the stored document as a
   change of it, made as an actor no page is given (`1 << 62`): a block both have takes the JSON's text,
   one only the JSON has is split off the block named before it, one only the document has is taken
   out. Nothing else changes, so comments and suggestions elsewhere stay; a block named in neither is
   refused.
6. The release binary is static (`x86_64-unknown-linux-musl`): it runs on whatever Linux the
   application's image is.

## Enforced by

| Decision | Enforcing artifact |
| --- | --- |
| 1, 2, 4 | `products/clm/cli/tests/verbs.rs` (the real program over its input and output) |
| 3 | `print_makes_the_same_files_byte_for_byte_as_the_printer`, `import_makes_the_snapshot_the_reader_makes_and_says_what_was_left_out` |
| 5 | `outsider_keeps_only_what_was_agreed_and_fills_the_values`: no word of a comment, a suggestion or a left clause in the bytes; a value emptied |
| 7 | `replace_blocks_changes_only_the_named_blocks_and_keeps_comments_elsewhere` |

## Not built yet

`save` (the replay of a host's commits, step S4); ids of a clean copy renumbered to one actor; an
allow-list of attributes for outsiders.
