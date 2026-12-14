# 0061 — Spelling

Status: accepted, 2026-11-13. Source: the pages are canvases (ADR 0006), so the browser's own
spelling sees none of their words — something every user of the old editor had for nothing;
`docs/archive/remaining.md`.

## Decisions

1. Words are checked against Hunspell's dictionaries — the format LibreOffice, Firefox and
   Chrome use, so there is a dictionary for any language — by `spellbook`, a library in Rust
   that reads them (MPL-2.0; the workspace's first dependency that is not for tests, a file
   format or the web). Arabic needs this: a word carries what is joined to it (و، ب، ال، ـه…),
   and only a dictionary with rules knows such words; a list of words would not.
2. It is a small program of its own (`bindings/spell`, `ed-spell-wasm`, about 350 kB), built
   beside the editor's by `cargo xtask web` into `shell/spell-pkg` and fetched only where
   spelling is asked for. The editor's own program does not grow, and no engine code knows
   of dictionaries.
3. The dictionaries that come with the editor are Arabic (Ayaspell) and American English
   (`dictionaries/`, with their own licences); an application may hand others. They are
   fetched by the page — Arabic is seven megabytes — once spelling is asked for, and the pages
   do not wait for them.
4. `shell/spell.js` looks at the words of the pages in the window a while after a change and
   when the window moves, asks each dictionary once about each word it has not met, and has
   the engine draw a line under the others (`Engine.underline`: a marked group that lays no
   colour over its text, `Marked::under`). Nothing of it is the document's or seen by others.
   A single letter, a word all in capitals and a word of a script no dictionary here is for
   are let be.
5. Where the ready menus are on, the other button of the mouse on such a word picks it and
   offers first what it may have been meant to be — one chosen is typed in its place — and to
   leave the word alone from now on (`ignore`, told to the application by `onIgnore` so that
   it can keep such words).

## Not done

Words added to a dictionary of the user's own that the editor keeps; grammar; the language
said for a stretch of text (a word is looked up by the script it is written in); spelling on
the server.
