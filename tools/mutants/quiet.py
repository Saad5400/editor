"""Bugs planted in an editor that keeps plugins quiet."""
CMD = 'cargo test -q -p ed-bind-wasm --test session -- an_editor_that_keeps commands_take_their letters_typed'
R = 'crates/api/src/registry.rs'
X = 'crates/api/src/tx.rs'
E = 'crates/engine/src/editor.rs'
W = 'bindings/wasm/src/lib.rs'
MUTANTS = [
 ('a quiet plugin still gets its first chance', R, "                    if !tx.hushes(owner) && first(tx, args)? == crate::Applied::Yes {", "                    if first(tx, args)? == crate::Applied::Yes {"),
 ('every plugin loses its first chance', R, "                    if !tx.hushes(owner) && first(tx, args)? == crate::Applied::Yes {", "                    if tx.hushes(owner) && first(tx, args)? == crate::Applied::Yes {"),
 ('a quiet plugin\'s command is run', E, "        if self.registry.owner_of(name).is_some_and(|owner| self.quiet.contains(owner)) {\n            return Err(CommandError::Unknown(name.clone()));\n        }\n", ""),
 ('the transaction is not told who is quiet', E, "        .within(&self.registry)\n        .hushed(&self.quiet);", "        .within(&self.registry);"),
 ('nobody is ever quiet', W, "        self.view.edit(|editor| editor.keep_quiet(names));", "        let _ = names;"),
 ('quiet once is quiet for ever', E, "    pub fn keep_quiet(&mut self, plugins: Vec<Name>) {\n        self.quiet = plugins;", "    pub fn keep_quiet(&mut self, plugins: Vec<Name>) {\n        self.quiet.extend(plugins);"),
]
