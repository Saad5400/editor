# 0028 — The application's own way in: questions and commands over HTTP

Status: accepted, 2026-11-12. Source: the old application did part of its work on documents with no browser at all — it read the fields of a contract to know whether it could be sent, wrote a party's signature into its field when the party signed, and let its assistant rewrite paragraphs — because the document was a row in its own database. Here the document is the server's; the application must be able to ask and to change from its own side.

## Decisions

1. The server answers the questions of ADR 0021 for a document nobody need have open
   (`Hub::ask`): no room is come into, nothing changes. Where there is a door (ADR 0023) the
   application shows a pass like anyone; any seat may ask.
2. The server runs a command for the application (`Hub::run`) as an editor with no caret would: so
   only commands that say what they are about do anything — a field by its name, a block by its
   name (ADRs 0015, 0027). It is one transaction, put in order and handed to everyone in the room
   like any other; who has the document open sees it happen.
3. Such a command is run in the seat its pass names and is checked as that seat's writing is: the
   application signs a party's pass to fill that party's field, and cannot do through this way what
   that party could not. The actor it runs as is used this once and seated no longer afterwards.
4. Both are spoken over HTTP on an address of their own, which only the application's machines
   should reach: `POST /v1/docs/<document>/ask` and `/run`, bodies and answers in JSON, the pass in
   `Authorization: Bearer`. A refusal at the door is 401, a command refused 422, a question nobody
   answers 404, a request that cannot be read 400 — each with the reason in words.
5. What a question is answered with from this side has no places: nothing is laid out on the
   server.

## Enforced by

| Decision | Enforcing artifact |
| --- | --- |
| 1–4 | `the_application_asks_and_runs_commands_from_its_own_side` in `bindings/server/tests/rooms.rs`, over a real socket; `tools/mutants/api.py` |
| 1–4 | three checks in `cargo xtask sync-test`: a block read and a paragraph written by HTTP from another language, seen in two open browser pages |

## Not built yet

A document made, copied or taken away through this way, its PDF, its saved versions, several
commands as one transaction, a document read whole (as text, as what the old application's search
index wants), requests answered without a thread each, the application told when a document changes.
