# 0054 — Editors that offer less

Status: accepted, 2026-11-12. Source: the old editor's seven sets of extensions — a full one, and smaller ones for a saved message, a clause's keeper, what a clause is for, a preview — against this editor's one set of plugins.

## Decisions

1. There is one set of plugins and one kind of document. An editor that offers less **keeps some
   plugins quiet** (`Editor::keep_quiet`, `Engine.keep_quiet`, `mount(host, { profile })` or
   `{ without: [names] }`): their commands are unknown there (`can` says no, a toolbar greys
   them), they get no first chance at another plugin's command — nothing typed makes a title
   where titles are quiet — and a command run inside another (`Tx::run`) is refused the same.
2. A quiet plugin still **shows** what a document holds of its own, keeps it sound (its
   normalisers run) and writes it into files. A message written in a small editor opens in the
   full one, and a contract opened in a small one is all there.
3. What comes from outside is made fit in the shell before it is put in (`tamed` in `clip.js`):
   a table as the blocks of its cells one after another, a title, an item or a quote as a
   paragraph, a field and a picture as nothing. So pasting and a Word file work in a small
   editor instead of being refused whole.
4. Three are named (`PROFILES` in `mount.js`): `text` — text with titles, lists, quotes and
   links —, `plain` — paragraphs with their looks — and `pages` — nothing is written at all, and
   fields are put on what is there, filled and taken away: a contract that is the pages of a
   PDF, whose pages the import marks as kept where they are. An application names any other by
   its plugins.

## Not done

A server that refuses what a small editor's user sends by another way (a seat says who may
write, not which kinds of thing); a small editor that hides, not greys, what it does not offer
in the ready toolbar (give the toolbar its own `items`).
