# Status

Updated 2026-11-11. Stage numbers are those of the methodology.

## Stage 1 — core

| Part of study file 10 | State | Proved by |
| --- | --- | --- |
| §3.1 tree, text runs, tombstones in place | built, without grids, inline atoms, stories, parts | `crates/model/tests/oracle.rs` |
| §3.2 ids, UUID form | built; `ext_ids`, fork, derived ids missing | `crates/base` property tests |
| §3.3 element index with order keys | built | `Document::check`, called after every operation in the tests |
| §3.4 anchors | `Elem` and `Start` resolve inside `apply`; no public `anchor_at`, no `Pos` | oracle test |
| §3.6 operations | `InsertText`, `InsertNode`, `Delete`, `Restore`, `Split`, `Merge`, `Move`, `SetAttr`. Missing: `SetProps`, `SetPropsOn`, `SetKind`, grid operations, ranges, parts, suggestions, `Exec` | oracle test, 18 planted bugs caught |
| §3.7 split, merge, tombstoned blocks | built | oracle test, `undoing_a_merge_restores_the_same_block_in_its_slot` |
| §3.8 server commit | atomic commit, refusal records, idempotent resubmit, policy hook. Missing: `Exec`, commit-time normalising, hashes, horizon, durable log | `crates/engine/tests/sim.rs` |
| §3.9–3.10 client replica, echo rule | built. Missing: derived change set, offline queue, `Reset` | `replicas_converge`, 8 planted bugs caught |
| §3.11 undo, §3.12 suggestions, §3.13 ranges, §3.14 compaction, §3.15 history, §3.16 locks | not started | — |

Invariants of §4 that hold under test today: 1, 2, 3, 5 (through the reference model), 8, 9, 10, 12, 13, 14, 17,
18, 21, 23, 26.

## Findings that correct the study

- Invariant 17 holds only when the split anchor is `Before(next character)` and the insert anchor is
  `After(previous character)`, which is the client rule in the probe. An insert anchored `Before(d)` against a
  split anchored `Before(d)` is order-dependent; the study's table row 2′ says otherwise and was never run for
  that pairing.
- A merge record's `boundary` depends on commit order when text is typed at the start of the right block
  concurrently. The visible result is the same; the stored record differs. Harmless under one server order.
- Two replicas can hold the same content with different run fragmentation. Any state hash must hash per character
  and ignore run boundaries and order keys. `Document::dump` does this for tests.

## Stage 0 — still open

Toy schema with random names (needs `ed-api`), `cargo deny`, 32-bit and wasm test runs, mutation testing in CI,
and the items that need Saad: device checks, production queries, contract sample, merging #1166.
