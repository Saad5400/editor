"""Bugs planted in undoing where the user may not write now, and in a caret whose block went."""
CMD = 'cargo test -q -p ed-bind-wasm --test session -- a_step_that a_caret_whose letters_typed commands_take_their'
S = 'crates/engine/src/session.rs'
E = 'crates/engine/src/editor.rs'
MUTANTS = [
 ('a step refused is lost', S, "                    if undo { &mut self.undo } else { &mut self.redo }.push(entry);\n                    return None;", "                    return None;"),
 ('a step refused lets the steps under it be taken back', S, "                    if undo { &mut self.undo } else { &mut self.redo }.push(entry);\n                    return None;", "                    if undo { &mut self.redo } else { &mut self.undo }.push(entry);"),
 ('a step that no longer applies stops the steps before it', S, "                Ok(None) => {}", "                Ok(None) => return None,"),
 ('a step that no longer applies is kept for ever', S, "        if ops.is_empty() {\n            return Ok(None);\n        }", "        if ops.is_empty() {\n            return Err(Refused);\n        }"),
 ('a caret stays in a block that was taken away', E, "            self.selection = nearest(&after, &selection);", "            let _ = nearest(&after, &selection);"),
 ('a caret whose block went is no caret', E, "            self.selection = nearest(&after, &selection);", "            self.selection = None;"),
 ('the caret goes to the first block of all', E, "start(node).and_then(|anchor| doc.position(&anchor)).is_some_and(|place| place < was)", "start(node).and_then(|anchor| doc.position(&anchor)).is_some_and(|_| false)"),
 ('only the end that is held is looked at', E, "self.selection.filter(|found| lost(&found.anchor) || lost(&found.head))", "self.selection.filter(|found| lost(&found.anchor) && !lost(&found.head))"),
]
