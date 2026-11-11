"""Bugs planted in undo steps that grow: letters typed one after another undone together."""
CMD = 'cargo test -q -p ed-bind-wasm -p ed-product-clm -p ed-engine --test session --test pages --test sim'
N = 'crates/engine/src/session.rs'
E = 'crates/engine/src/editor.rs'
G = 'plugins/editing/src/lib.rs'
B = 'bindings/wasm/src/lib.rs'
MUTANTS = [
 ('a change that goes on is a step of its own', N, '            Some(step) => step.extend(entries),', '            Some(_) => self.undo.push(entries),'),
 ('a change that goes on replaces the step before', N, '            Some(step) => step.extend(entries),', '            Some(step) => *step = entries,'),
 ('every change goes on from the step before', E, 'let made = if on && kind == self.step {', 'let made = if kind.is_some() {'),
 ('a change goes on from a step of another kind', E, 'let made = if on && kind == self.step {', 'let made = if on && self.step.is_some() {'),
 ('a change that starts a run goes on from the one before', E, 'let made = if on && kind == self.step {', 'let made = if kind == self.step {'),
 ('the kind of the last step is forgotten', E, '        self.step = kind;\n', ''),
 ('a move of the caret does not end the run', E, '            self.carried.clear();\n            self.step = None;\n        }\n        self.selection = selection;', '            self.carried.clear();\n        }\n        self.selection = selection;'),
 ('a pause does not end the run', E, '    pub fn break_step(&mut self) {\n        self.step = None;\n    }', '    pub fn break_step(&mut self) {}'),
 ('undo does not end the run', E, '        let txn = self.session.undo()?;\n        self.carried.clear();\n        self.step = None;', '        let txn = self.session.undo()?;\n        self.carried.clear();'),
 ('typing never goes on', G, '        tx.step("type", true);\n    }\n    let props', '        tx.step("type", false);\n    }\n    let props'),
 ('a line break is typed text', G, 'r.command(&Name::new(INSERT_LINE_BREAK), |tx, _| insert(tx, "\\n", false))?;', 'r.command(&Name::new(INSERT_LINE_BREAK), |tx, _| insert(tx, "\\n", true))?;'),
 ('a tab is typed text', G, 'r.command(&Name::new(TAB), |tx, _| insert(tx, "\\t", false))?;', 'r.command(&Name::new(TAB), |tx, _| insert(tx, "\\t", true))?;'),
 ('erasing backwards is typing', G, '        tx.step("erase-back", true);', '        tx.step("type", true);'),
 ('erasing backwards is a step each time', G, '        tx.step("erase-back", true);\n', ''),
 ('erasing forwards goes with erasing backwards', G, '        tx.step("erase-on", true);', '        tx.step("erase-back", true);'),
 ('a pause is not heard', B, '                self.view.edit(Editor::break_step);\n', ''),
]
