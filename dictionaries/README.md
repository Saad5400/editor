# Dictionaries

The words spelling is checked against (`shell/spell.js`), as Hunspell keeps them: a language's
rules (`.aff`) and its words (`.dic`). They are other people's work, copied as they are from
<https://github.com/LibreOffice/dictionaries> on 2026-11-13, and keep their own licences:

- `en_US.*` — the SCOWL word lists and the Hunspell en_US dictionary: BSD/MIT-like terms (see
  `en/README_en_US.txt` in that repository).
- `ar.*` — the Ayaspell Arabic dictionary: GPL 2.0 / LGPL 2.1 / MPL 1.1, any of the three (see
  `ar/README_ar.txt` there).

An application may hand the editor other files, of any language Hunspell has a dictionary of.
