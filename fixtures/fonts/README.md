# Test fonts

Used by tests and measurements only; nothing here ships.

| File | Family | Licence | SHA-256 |
| --- | --- | --- | --- |
| `Amiri-Regular.ttf` | Amiri | SIL OFL 1.1 (`Amiri-OFL.txt`) | `ab391c4147d054c48976e98322ad0eefe1427aa0e0502a12a4c75d80a70cfcd7` |
| `CrimsonText-Regular.ttf` | Crimson Text | SIL OFL 1.1 (`CrimsonText-OFL.txt`) | `48e6c5d5ad1d01599d374ecb817e15890d1feb3b8a3a88e527d44c90389e1f06` |

Both come from the `google/fonts` repository. The shaping digest in `crates/text/tests/text.rs` is tied to
these exact bytes.
