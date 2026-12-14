# Third-party material

The editor's own code is under MIT OR Apache-2.0 (`LICENSE-MIT`, `LICENSE-APACHE`). These files in
the repository are other people's work and keep their own licences:

| Path | What | Licence | Licence file |
| --- | --- | --- | --- |
| `dictionaries/en_US.*` | Hunspell en_US dictionary (SCOWL), from LibreOffice/dictionaries | BSD/MIT-like | `dictionaries/en_US-README.txt` |
| `dictionaries/ar.*` | Ayaspell Arabic dictionary, from LibreOffice/dictionaries; served to the browser | GPL-2.0+ OR LGPL-2.1+ OR MPL-1.1+ | `dictionaries/ar-COPYING.txt`, `dictionaries/ar-AUTHORS.txt` |
| `fixtures/fonts/Amiri-Regular.ttf` | Amiri, tests only | SIL OFL 1.1 | `fixtures/fonts/Amiri-OFL.txt` |
| `fixtures/fonts/CrimsonText-Regular.ttf` | Crimson Text, tests only | SIL OFL 1.1 | `fixtures/fonts/CrimsonText-OFL.txt` |
| `fixtures/fonts/ReadexPro-Variable.ttf` | Readex Pro, tests only | SIL OFL 1.1 | `fixtures/fonts/ReadexPro-OFL.txt` |

The dictionaries are separate works read at run time, not compiled into the editor. Whoever ships
them ships their licence files beside them. Rust dependencies are listed in `Cargo.lock`, each
under its own licence; all are permissive except `spellbook` (MPL-2.0), used unmodified.
