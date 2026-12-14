# 0002 — Plugin layer

Status: accepted, 2026-11-11. Source: the design study (not published), file `06-rust-architecture.md` §3.2–3.4 and
`10-core-adjudication.md` §3.5, §3.18.

## Decisions

1. `ed-api` is the only crate a plugin depends on. It holds names and handles, schema rules, the registrar,
   the registry, the transaction builder (`Tx`) and the hook types. `ed-engine` holds the `Editor` that runs
   them.
2. A handle (`KindId`, `AttrKey`, `PropKey`, `RangeKind`) is the low 32 bits of a BLAKE3 hash of the wire
   name, with one hash domain per kind of thing. A document therefore needs no name table, two builds with
   different plugin sets agree on every handle, and a handle nobody registered is carried untouched.
3. Two names with one handle are a build error naming both (`RegisterError::HandleCollision`). The newer
   name is changed before it ships.
4. Specs are values, not associated constants, so tests can draw every name from a seed.
5. Plugins are registered dependencies first; among plugins that are ready, in listing order. Hooks run by
   stage, then plugin order, then registration order. All of it is deterministic.
6. A command builds a transaction on `Tx`, where every pushed operation is applied at once. Then, in order:
   normalisers until a round adds nothing (eight rounds at most), the schema on the nodes the transaction
   touched, the filters. Only then is anything applied to the session. `can` runs the same path and applies
   nothing.
7. A command is refused for a schema problem it adds, not for one that was already there. Problems carry
   counts so that adding to an existing problem is seen and reducing it is allowed.
8. In suggestion mode `Tx` wraps each operation in the open suggestion as it is pushed, so a command reads
   the state its suggested edits really produced.
9. The server repairs commits. `Sequencer::with_repair` runs the same normalisers over each accepted
   transaction (`Tx::at_commit`), and what they push is appended to the commit under a server-only actor.
   A replica whose own commit comes back longer than it was sent replays its view. A normaliser that is
   only meant for one side checks `Tx::is_commit`.
10. The server does not refuse a transaction on schema grounds. Two honest users can break a rule together;
    refusing the second one would punish them for arriving second.

## Enforced by

| Decision | Enforcing artifact |
| --- | --- |
| 1 | `LAYERS` in `tools/xtask/src/main.rs` |
| 2, 4 | `tools/testkit` (every name random); `a_kind_from_a_missing_plugin_is_left_alone` |
| 3 | `two_names_with_one_handle_are_refused` |
| 5 | `plugins_and_hooks_run_in_a_fixed_order`, `a_bad_plugin_set_is_refused_with_the_reason`, `any_plugin_can_be_left_out` |
| 6 | `commands_keep_the_rules`, `the_rules_stop_a_command_that_breaks_them` |
| 7 | `a_problem_left_by_someone_else_does_not_block_typing` |
| 8 | `in_suggestion_mode_commands_suggest` |
| 9 | `editors_with_plugins_converge` (the server's document has no problem after any commit), `the_server_repairs_what_two_users_break_together` |

All of these are in `crates/engine/tests/plugins.rs`.

## Deviations from the study, recorded

- The study's `NodeSpec` is a trait with an associated `NAME` constant and typed attributes from a derive
  macro. Values are used instead (decision 4); a derive for typed attributes can sit on top later.
- The study mints handles as registry indices and keeps the only by-name lookup in the wire decoder. Hashed
  handles (decision 2) remove that lookup and the table it would need in every document. The price is 32
  bits per handle on the wire instead of a small index, and decision 3.
- The registry lives in `ed-api`, not `ed-engine`: it is plain data built from what plugins register, and
  the server needs it without an editor.
- Content rules are a set of allowed child kinds and a minimum count, not an ordered expression. An ordered
  expression cannot be kept true under concurrent edits without a repair rule per position; none of the
  planned nodes needs one yet.

## Not built yet

Key bindings and input rules (they belong with the shell), codec registration, typed command
arguments with generated TypeScript, capabilities by type, undo as a plugin, a generic `replace` that fits a
slice, selections across several text nodes.
