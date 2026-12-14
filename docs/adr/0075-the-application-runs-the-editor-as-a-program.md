# 0075 — The application runs the editor as a program

Status: accepted, 2026-12-14. Source: CLM is to run without the editor's server (the design in
`target/bg/future/serverless-design.md`, step S1). What the application asked the server's HTTP side
for (ADRs 0028, 0029, 0035) needs no room: a document in, a projection or a file out.

## Decisions

1. `ed-clm` (`products/clm/cli`) answers one request a process: the verb and its options on the
   command line, the bytes on its input, the answer on its output. `import` takes the old editor's
   JSON and answers `{snapshot, left_out, …}`; `read` takes a snapshot and answers what is wanted
   (`old`, `text`, `html`, `places`, or anything a plugin answers); `print pdf|docx` takes
   `{snapshot, …}` with the same fields `POST …/pdf` took; `clean` takes `{snapshot, values}`.
2. Exit 0 is an answer, 2 a request refused (what the HTTP side said with 4xx), 1 anything else.
   The reason is one line on the error output.
3. The answers are the server's, byte for byte: the same printer, reader and writers, moved out of
   `products/clm/server` and used by both until the server goes. The old JSON is written again as
   the server wrote what it was sent before it is read, since the ids the reader makes follow the text.
4. Fonts are read from `--fonts` only by what lays a document out.
5. `clean` keeps only what was agreed and fails closed: fields filled (unknown ones passed over), open
   suggestions left as before them, clauses that were left taken out, every range removed (comments
   are ranges; no kind is kept), and what was deleted purged. A copy that still holds a range, a
   suggestion or a left clause is refused, never handed over.
6. The release binary is static (`x86_64-unknown-linux-musl`): it runs on whatever Linux the
   application's image is.

## Enforced by

| Decision | Enforcing artifact |
| --- | --- |
| 1, 2, 4 | `products/clm/cli/tests/verbs.rs` (the real program over its input and output) |
| 3 | `print_makes_the_same_files_byte_for_byte_as_the_printer`, `import_makes_the_snapshot_the_reader_makes_and_says_what_was_left_out` |
| 5 | `clean_keeps_only_what_was_agreed_and_fills_the_values`: no word of a comment, a suggestion or a left clause in the bytes |

## Not built yet

`save` (the replay of a host's commits, step S4); ids of a clean copy renumbered to one actor; an
allow-list of attributes for outsiders.
