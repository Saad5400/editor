# Test fonts

Used by tests and measurements only; nothing here ships.

| File | Family | Licence | SHA-256 |
| --- | --- | --- | --- |
| `Amiri-Regular.ttf` | Amiri | SIL OFL 1.1 (`Amiri-OFL.txt`) | `ab391c4147d054c48976e98322ad0eefe1427aa0e0502a12a4c75d80a70cfcd7` |
| `CrimsonText-Regular.ttf` | Crimson Text | SIL OFL 1.1 (`CrimsonText-OFL.txt`) | `48e6c5d5ad1d01599d374ecb817e15890d1feb3b8a3a88e527d44c90389e1f06` |
| `ReadexPro-Variable.ttf` | Readex Pro, weights 160 to 700 in one file | SIL OFL 1.1 (`ReadexPro-OFL.txt`) | `268bba7e1e8f3b14d798b3fb0e40ebaa3fc39308c9ac0020e2faf6df181cc30e` |

All come from the `google/fonts` repository. The shaping digest in `crates/text/tests/text.rs` is tied to
these exact bytes.
