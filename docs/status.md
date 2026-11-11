# Status

Updated 2026-11-11. Stage numbers are those of the methodology.

## Stage 1 — core

| Part of study file 10 | State | Proved by |
| --- | --- | --- |
| §3.1 tree, text runs, tombstones in place, grids | built. Grids: rows and columns with ids, cells by (row, column) created on first write with derived ids, regions for merged cells. Missing: inline atoms, stories, parts, line attributes, `MoveLine`; grid totals are recomputed over all cells on each change inside the grid | `crates/model/tests/oracle.rs` and six table tests, 13 planted bugs caught |
| §3.2 ids, UUID form | built; `ext_ids`, fork, derived ids missing | `crates/base` property tests |
| §3.3 element index with order keys | built | `Document::check`, called after every operation in the tests |
| §3.4 anchors | `Elem` and `Start` anchors; `anchor_at` and `anchor_offset` convert to and from UTF-16 offsets in a text container. Missing: whole-story `Pos`, selection | oracle test, 5 planted bugs caught |
| §3.6 operations | `InsertText`, `InsertNode`, `Delete`, `Restore`, `Split`, `Merge`, `Move`, `SetAttr`. `SetProps`, `SetPropsOn`, text properties with inheritance. Missing: `SetKind`, grid operations, ranges, parts, suggestions, `Exec` | oracle test, 29 planted bugs caught |
| §3.7 split, merge, tombstoned blocks | built | oracle test, `undoing_a_merge_restores_the_same_block_in_its_slot` |
| §3.8 server commit | atomic commit, refusal records, idempotent resubmit, policy hook. Missing: `Exec`, commit-time normalising, hashes, horizon, durable log | `crates/engine/tests/sim.rs` |
| §3.9–3.10 client replica, echo rule | built. Missing: derived change set, offline queue, `Reset` | `replicas_converge`, 8 planted bugs caught |
| §3.11 undo and redo by id | built in `ed-engine::Session` (moves to a history plugin once `ed-api` exists). Missing: grouping, IME, undo floor, selection, purge fallback | `undo_everything_then_redo_everything` and targeted tests, 14 of 15 planted bugs caught (the survivor only skips a redundant write) |
| §3.13 anchored ranges | built: `PutRange`, `SetRangeData`, delete and restore by id, undo. Ends must be character anchors. Missing: the derived cache of resolved positions, per-kind policy for collapsed ranges | oracle test, `an_id_names_one_thing_only`, `two_changes_to_a_comment_undo_one_at_a_time`, 8 planted bugs caught |
| §3.14 purge of old deleted content | built: every deletion and merge is stamped with its commit number; `Purge { horizon }` is a log entry every replica applies. Ranges on purged text move to the nearest survivor and are marked detached. Missing: snapshots, durable log, `Reset` for clients behind the horizon, undo of something already purged (it is skipped), region corners block purging of their lines | `purge_changes_nothing_a_reader_can_see`, three targeted tests, purges inside `replicas_converge`; 15 of 16 planted bugs caught (the survivor is a tie rule with no visible effect yet) |
| §3.12 suggestions, §3.15 history, §3.16 locks | not started | — |

Invariants of §4 that hold under test today: 1, 2, 3, 5 (through the reference model), 6 (within one container), 8, 9, 10, 12, 13, 14, 17,
18, 19, 20, 21, 22, 23, 24, 25 (two cases), 26, 33 (in the corrected form below).

## Measured

`cargo run --release -p ed-engine --example keystroke` — model only, no layout, node size 4 (the test setting, so
pessimistic), one machine, informational:

| Document | Local edit | Server commit | Own echo | Split + undo |
| --- | --- | --- | --- | --- |
| 3,000 paragraphs, 621,000 characters | 6.7 µs | 3.2 µs | 2.7 µs | 28 µs |
| 12,000 paragraphs, 2,484,000 characters | 6.4 µs | 3.0 µs | 2.5 µs | 30 µs |

## Findings that correct the study

- Invariant 17 holds only when the split anchor is `Before(next character)` and the insert anchor is
  `After(previous character)`, which is the client rule in the probe. An insert anchored `Before(d)` against a
  split anchored `Before(d)` is order-dependent; the study's table row 2′ says otherwise and was never run for
  that pairing.
- A merge record's `boundary` depends on commit order when text is typed at the start of the right block
  concurrently. The visible result is the same; the stored record differs. Harmless under one server order.
- Two replicas can hold the same content with different run fragmentation. Any state hash must hash per character
  and ignore run boundaries and order keys. `Document::dump` does this for tests.

- Undo found four things the study did not say:
  - Moving a block back must target its exact previous sibling, deleted or not; "previous live sibling" puts it
    on the wrong side of a deleted neighbour that is later restored. The live sibling is still what decides
    whether the block is "still where we put it".
  - Undo of a split must check that the block it was split from is still the previous live sibling, or the
    merge lands in an unrelated block.
  - Two changes to one attribute undone in a row: the second sees the first undo as the writer. The session
    tracks which of its own writes restore an earlier one.
  - A user edit must never reuse the id of a merged-away block; only undo and redo may. With reuse by users,
    undo-all cannot be made exact.
- Splitting a deleted block creates a live block holding the tail. This is the same in both commit orders. A
  command that deletes a block must therefore also delete its characters by id.

- Derived ids use 111 bits of an in-house mixing function. It is not a vetted hash; replace it before anything
  outside tests depends on it being collision-free against a hostile client.
- Restoring a merged-cell region that would overlap a live one is refused, so undo of "unmerge" can fail when
  someone merged overlapping cells in between. The study did not cover this.

- An honest client can be refused: two people merging overlapping cells at once. The second merge is refused
  and anything built on it fails with it. The shell must tell that user; the study's "no refusals for honest
  clients" does not hold for regions.

- **Purge cannot be a server-only step.** The study has the server purge at snapshot time while connected
  clients keep their tombstones. An edit that lands next to purged content (for example an insert at the start
  of a merged-away block) then comes out differently on the server and on those clients. Purge is now an entry
  in the log, applied by every replica at the same point, and what is purgeable is decided from commit numbers
  stored in the state. Invariant 33 as written ("purging does not change the outcome of any later transaction")
  is false; what holds is: purging changes nothing visible, moves no surviving anchor, and all replicas agree.
- A block merged into a block that is purged has to be purged with it, whatever the age of the merge.

## Stage 0 — still open

Toy schema with random names (needs `ed-api`), `cargo deny`, 32-bit and wasm test runs, mutation testing in CI,
and the items that need Saad: device checks, production queries, contract sample, merging #1166.
