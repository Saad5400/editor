"""Bugs planted in undoing where the user may not write now, and in a caret whose block went."""
CMD = 'cargo test -q -p ed-bind-wasm --test session -- a_step_that a_caret_whose letters_typed commands_take_their'
S = 'crates/engine/src/session.rs'
E = 'crates/engine/src/editor.rs'
MUTANTS = [
 ('a step refused on undoing is lost', S, "            self.undo.push(entry);\n            return None;", "            return None;"),
 ('a step refused on doing again is lost', S, "            self.redo.push(entry);\n            return None;", "            return None;"),
 ('a step refused on undoing can be done again', S, "            self.undo.push(entry);\n            return None;", "            self.redo.push(entry);\n            return None;"),
 ('a step that no longer applies is kept for ever', S, "        if ops.is_empty() {\n            return Ok(None);\n        }\n        let txn = self.replica.local(ops).map_err(|_| Refused)?;", "        if ops.is_empty() {\n            return Err(Refused);\n        }\n        let txn = self.replica.local(ops).map_err(|_| Refused)?;"),
 ('a caret stays in a block that was taken away', E, "            self.selection = nearest(&after, &selection);", "            let _ = nearest(&after, &selection);"),
 ('a caret whose block went is no caret', E, "            self.selection = nearest(&after, &selection);", "            self.selection = None;"),
 ('the caret goes to the first block of all', E, "start(node).and_then(|anchor| doc.position(&anchor)).is_some_and(|place| place < was)", "start(node).and_then(|anchor| doc.position(&anchor)).is_some_and(|_| false)"),
 ('only the end that is held is looked at', E, "self.selection.filter(|found| lost(&found.anchor) || lost(&found.head))", "self.selection.filter(|found| lost(&found.anchor) && !lost(&found.head))"),
]
