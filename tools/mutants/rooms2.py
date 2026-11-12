"""Bugs planted in closing the rooms nobody is in and in the longest message a connection may send."""
CMD = 'cargo test -q -p ed-bind-server'
L = 'bindings/server/src/lib.rs'
V = 'bindings/server/src/serve.rs'
MUTANTS = [
 ('a room someone sits in is closed', L, "if Arc::strong_count(room) > 1 || !locked(room).peers.is_empty() {", "if Arc::strong_count(room) > 1 {"),
 ('an empty room is closed at the first sweep', L, "            if *quiet < QUIET {\n                return true;\n            }\n", ''),
 ('an empty room is never closed', L, "            let _ = locked(room).sequencer.checkpoint();\n            false", "            let _ = locked(room).sequencer.checkpoint();\n            true"),
 ('asked for, a room is still counted quiet', L, "            *quiet = 0;\n            return Ok(Arc::clone(room));", "            return Ok(Arc::clone(room));"),
 ('the sweep says it closed none', L, "        before.saturating_sub(rooms.len())", "        0"),
 ('a message of any length is read', V, "    let Ok(mut socket) = tungstenite::accept_with_config(stream, Some(limits)) else {", "    let Ok(mut socket) = tungstenite::accept_with_config(stream, None) else {"),
 ('the longest message is a small one', V, "pub const LONGEST_MESSAGE: usize = 8 << 20;", "pub const LONGEST_MESSAGE: usize = 8 << 10;"),
]
