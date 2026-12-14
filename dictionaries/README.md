# Dictionaries

The words spelling is checked against (`shell/spell.js`), as Hunspell keeps them: a language's
rules (`.aff`) and its words (`.dic`). They are other people's work, copied as they are from
<https://github.com/LibreOffice/dictionaries> on 2026-11-13, and keep their own licences:

- `en_US.*` — the SCOWL word lists and the Hunspell en_US dictionary: BSD/MIT-like terms, in
  `en_US-README.txt` (that repository's `en/README_en_US.txt`).
- `ar.*` — the Ayaspell Arabic dictionary: GPL 2.0 / LGPL 2.1 / MPL 1.1, any of the three, in
  `ar-COPYING.txt` and `ar-AUTHORS.txt` (that repository's `ar/COPYING.txt` and `ar/AUTHORS.txt`).

They are not under this repository's MIT OR Apache-2.0 licence. Ship each licence file with its words.

An application may hand the editor other files, of any language Hunspell has a dictionary of.
