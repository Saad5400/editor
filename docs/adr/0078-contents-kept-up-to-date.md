# 0078 — A list of contents kept up to date

Status: accepted, 2026-12-15. Source: the plan for page layout (section ١); ADR 0074 left a Word
file's contents, and the editor's own, brought up to date only when asked.

## Decisions

1. A while (0.8 s) after the user's own change, where the document has the lines `contents()`
   names (`contents-0`, …), the browser writes them again from the titles and the pages they are
   on, as `contents()` does when asked. Nothing is done where they already say so.
2. What it writes is part of the step of the change that caused it (`amend`): one step back takes
   both, and no step of its own is left to take back. After an undo or a redo nothing is written,
   so what can be done again stays.
3. Only the user who changed the document writes it: a change from the server does not, nor does
   a user who composes (the writing waits), suggests or only reads.
4. `view.contents()` stays what an application calls before it prints or sends the document.

## Enforced by

| Decision | Enforcing artifact |
| --- | --- |
| 1, 2 | "the list of titles is brought up to date by itself after a change, and taken back with it" in `tools/web/test.py` |

## Not built yet

- The server's printer (`editor-cli print`) does not write them again: a list edited without
  pages being made in a browser keeps the pages it last said.
- Two users who change titles at once may both write the same line.
