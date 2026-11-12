# 0021 — Questions the application asks the plugins

Status: accepted, 2026-11-12. Source: the old application's rule for what holds up signing (`blocksSigning` in its `variableUtils.ts`): it reads every field out of the document itself; here the document is the engine's.

## Decisions

1. A plugin may answer questions about a document (`Registrar::answer`): a name, and a function from
   the document and named arguments to a row of records, each named values as the arguments of a
   command are. Answering changes nothing and needs no transaction. Two plugins cannot answer one
   name. The core answers nothing and knows no question.
2. The application asks through the bindings (`Session::ask`, `editor.ask(name, args)` in the shell)
   and gets the records, or nothing for a question nobody answers or a request that cannot be read.
3. The field plugin answers `fields`: every field in reading order with its `id`, `name`, `type`,
   `value`, `party`, `shown` and `data` where it has them, and whether it is `required` (a signature
   always is), `filled` and `floats`; with `waiting` true, only those the document still waits for
   before it may be signed. `field::waiting` is that answer's names.
4. A record may be about an object in the text: it then names the node and the offset of the
   object's character (`Told::at`), which never leave the engine. The layout says where on the pages
   the object at such a place stands, in its line or floating (`Payload::objects`,
   `Paginator::object`), and the binding adds it to the record: `page`, and `x`, `y`, `width`,
   `height` in 1/64 point from the sheet's corner, as a caret's place is told. A record whose page is
   not made yet has no place. Every record of `fields` is about its field's character.

## Enforced by

| Decision | Enforcing artifact |
| --- | --- |
| 1 | `a_plugin_answers_questions_about_a_document_and_two_cannot_answer_one` in `crates/engine/tests/plugins.rs` |
| 2, 3 | `the_application_asks_a_plugin_about_the_document_and_is_told` in `bindings/wasm/tests/session.rs`; two checks in `cargo xtask web-test`; `tools/mutants/asks.py` |
| 3 | `a_field_says_what_it_shows_and_whether_the_document_waits_for_it` in `products/clm/tests/pages.rs` |
| 4 | `the_layout_says_where_each_object_of_the_text_stands` in `products/clm/tests/pages.rs`; the same binding test; one check in `cargo xtask web-test`; `tools/mutants/places.py` |

## Not built yet

Where what is no object stands (a clause's title, a block by its name), answers that follow the
document as it changes without being asked again, questions answered by the server for a document
nobody has open, the clauses and the names of blocks as answers.
