# 0001 — Architecture

Status: accepted, 2026-11-11. Source: the design study (not published), file `06-rust-architecture.md` §3 and
`10-core-adjudication.md` §3.

## Decisions

1. The whole engine is Rust. The same code runs in the browser (wasm) and on the server (native).
2. The core names no node type. Every feature is a plugin crate that depends only on `ed-api`.
3. Dependency direction is enforced by the Cargo graph and by `cargo xtask arch-check`.
4. The document is a persistent tree of `Arc` nodes; child sequences are B-trees with a summary per subtree.
5. Every element has a stable id `(actor, 48-bit counter)`, characters included, as run-length ranges.
6. Edits are id-addressed operations ordered by one server sequencer. No library CRDT.
7. Committed state is immutable; a failed transaction is dropped, never repaired.
8. Non-test code cannot panic: the lint table in `Cargo.toml` denies the constructs that do.

## Enforced by

| Decision | Enforcing artifact |
| --- | --- |
| 3 | `tools/xtask/src/main.rs` (`LAYERS`), its tests |
| 4 | `crates/model/src/seq.rs` property test `behaves_like_a_vec`, `untouched_subtrees_are_shared` |
| 5 | `crates/base/src/id.rs` and `range.rs` property tests |
| 8 | `[workspace.lints]`, `clippy.toml` |

Decisions 1, 2, 6 and 7 have no enforcing artifact yet; they get one when `ed-api`, operations and the
sequencer exist.

## Deviations from the study, recorded

- `Seq` insert, remove and splice are built from `split_at` and `concat` instead of dedicated descents. One
  code path to verify; cost is O(log² n) worst case. Revisit with measurements.
- Order keys use 32-bit digits with a bounded step at the open ends, so appends and prepends both stay at one
  digit for about 500,000 insertions.
