"""Bugs planted in the look a caret carries, the look shown to a toolbar, picking by repeated clicks and
the page keys."""
CMD = 'cargo test -q -p ed-bind-wasm -p ed-product-clm --test session --test pages'
R = 'crates/model/src/read.rs'
X = 'crates/api/src/tx.rs'
E = 'crates/engine/src/editor.rs'
V = 'crates/engine/src/view.rs'
M = 'plugins/marks/src/lib.rs'
G = 'plugins/editing/src/lib.rs'
B = 'bindings/wasm/src/lib.rs'
MUTANTS = [
 ('the look of a place is that of the text after it', R, '            if offset <= end {\n                return Some(run.props().inherited());', '            if offset < end {\n                return Some(run.props().inherited());'),
 ('a place past the end has a look', R, '        (offset <= end).then(Props::default)', '        Some(Props::default())'),
 ('the look of a place includes what is not handed on', R, 'return Some(run.props().inherited());', 'return Some(run.props().clone());'),
 ('deleted text gives its look', R, 'for run in runs.iter().filter(|run| run.is_live()) {\n            end = end', 'for run in runs.iter() {\n            end = end'),
 ('a transaction forgets what the caret carried', X, '        self.carried = carried.to_vec();\n', ''),
 ('what a command carries is not handed on', X, '            carry: self.carry,\n', '            carry: None,\n'),
 ('typing is told the look with something picked', X, 'let props = (from == to).then(|| self.doc.inherited_at(node, from))??;', 'let props = self.doc.inherited_at(node, from)?;'),
 ('typing is told the look without what is carried', X, 'Some((node, from, props.with(&self.carried)))', 'Some((node, from, props))'),
 ('moving the caret keeps what it carried', E, '        if selection != self.selection {\n            self.carried.clear();\n        }\n', ''),
 ('putting the caret where it is lets go of what it carried', E, '        if selection != self.selection {\n            self.carried.clear();\n        }\n', '        self.carried.clear();\n'),
 ('a command is not told what the caret carries', E, '        .carrying(&self.carried);', '        .carrying(&[]);'),
 ('a command that only carries cannot be run', E, 'let does = !built.ops.is_empty() || built.selection != self.selection || carries;', 'let does = !built.ops.is_empty() || built.selection != self.selection;'),
 ('a command that did nothing lets go of what is carried', E, 'if picked { Vec::new() } else { self.carried.clone() }', 'Vec::new()'),
 ('a command that only picks keeps what is carried', E, 'if picked { Vec::new() } else { self.carried.clone() }', 'self.carried.clone()'),
 ('a change of what is carried is not said', E, 'let moved = picked || carry != self.carried;', 'let moved = picked;'),
 ('what a command carries is dropped', E, '            self.selection = built.selection;\n            self.carried = carry;', '            self.selection = built.selection;'),
 ('a change of the document keeps what was carried', E, '        self.carried = built.carry.unwrap_or_default();\n', ''),
 ('undo keeps what was carried', E, '        let txn = self.session.undo()?;\n        self.carried.clear();', '        let txn = self.session.undo()?;'),
 ('a second look replaces the first', M, 'let mut carried: Vec<_> = tx.carried().iter().filter(|(carried, _)| *carried != key).cloned().collect();', 'let mut carried: Vec<_> = Vec::new();'),
 ('a look chosen twice is carried twice', M, '.filter(|(carried, _)| *carried != key)', ''),
 ('a look chosen with nothing picked is always on', M, 'return Ok(carry(tx, key, |props| (!on(props, name)).then_some(AttrValue::Bool(true))));', 'return Ok(carry(tx, key, |_| Some(AttrValue::Bool(true))));'),
 ('a value chosen with nothing picked is dropped', M, 'return Ok(carry(tx, key(name), |_| value));', 'return Ok(carry(tx, key(name), |_| None));'),
 ('typed text ignores what the caret carries', G, "        carried => TextProps::Set(tx.doc().inherited_at(node, at).unwrap_or_default().with(carried)),", "        _ => TextProps::Inherit,"),
 ('typed text has only what the caret carries', G, 'TextProps::Set(tx.doc().inherited_at(node, at).unwrap_or_default().with(carried))', 'TextProps::Set(ed_api::model::Props::default().with(carried))'),
 ('a new block starts plain', G, '                tx.carry(look.iter().map(|(key, value)| (key, Some(value.clone()))).collect());\n', ''),
 ('a new block forgets what the caret carried', G, 'let look = tx.doc().inherited_at(node, at).unwrap_or_default().with(tx.carried());', 'let look = tx.doc().inherited_at(node, at).unwrap_or_default();'),
 ('a block with text carries a look too', G, '            if tx.doc().text_len(new) == Some(0) {', '            if tx.doc().text_len(new).is_some() {'),
 ('page down goes up', V, 'let beside = if down { page.checked_add(1)? } else { page.checked_sub(1)? };\n        while self.pages.pages().len() <= beside && !self.pages.run(1) {}\n        let geometry = self.pages.geometry();\n        let middle', 'let beside = if down { page.checked_sub(1)? } else { page.checked_add(1)? };\n        while self.pages.pages().len() <= beside && !self.pages.run(1) {}\n        let geometry = self.pages.geometry();\n        let middle'),
 ('a page step lands at the top of the page', V, 'ed_layout::hit(self.pages.pages().get(beside)?, &geometry, x, middle)', 'ed_layout::hit(self.pages.pages().get(beside)?, &geometry, x, Au::ZERO)'),
 ('a page step forgets where it set out from', V, "            Motion::PageUp | Motion::PageDown => {\n                self.goal = goal;", "            Motion::PageUp | Motion::PageDown => {"),
 ('past the last page a page key does nothing', V, 'self.page_step(head, down).or_else(|| self.doc_edge(down))', 'self.page_step(head, down)'),
 ('a word runs to the start of the next', V, '            to = last_solid;\n', ''),
 ('a word starts where the click was', V, 'from = within(self.in_text(end, Step::WordLeft), 0);', 'from = at.offset;'),
 ('white space is part of a word', V, 'if unit > from && unit <= to && !c.is_whitespace() {', 'if unit > from && unit <= to {'),
 ('a word is cut at the first letter', V, 'if unit > from && unit <= to && !c.is_whitespace() {', 'if unit > from && unit <= to && !c.is_whitespace() && last_solid == from {'),
 ('a block is picked as a word', V, '        if what == Pick::Word {', '        if what != Pick::Block || true {'),
 ('a picked word has no start', V, '        self.select(start, false) && self.select(end, true)\n    }\n\n    fn doc_edge', '        self.select(end, false) && self.select(end, true)\n    }\n\n    fn doc_edge'),
 ('the look has no attributes', V, '            look.attrs = node.attrs().filter_map(|(key, value, _)| Some((key, value?.clone()))).collect();\n', ''),
 ('the look at a caret leaves out what it carries', V, 'all.push(typed.with(self.editor.carried()));', 'all.push(typed);'),
 ('the look of picked text is that of its block', V, 'let from = if node == first.node { first.offset } else { 0 };\n                let to = if node == last.node { last.offset } else { doc.text_len(node).unwrap_or(0) };\n                for range', 'let from = 0;\n                let to = if node == last.node { last.offset } else { doc.text_len(node).unwrap_or(0) };\n                for range'),
 ('the look of picked text stops at its first block', V, '                if node == last.node {\n                    break;\n                }\n            }\n        }\n        let keys', '                break;\n            }\n        }\n        let keys'),
 ('a look some text has is said of all', V, 'match value.filter(|value| all.iter().all(|props| props.get(key) == Some(value))) {', 'match value {'),
 ('a look only later text has is left out', V, 'let keys: BTreeSet<PropKey> = all.iter().flat_map(|props| props.iter().map(|(key, _)| key)).collect();', 'let keys: BTreeSet<PropKey> = all.first().iter().flat_map(|props| props.iter().map(|(key, _)| key)).collect();'),
 ('page up is page down', B, '        10 => Motion::PageUp,\n        11 => Motion::PageDown,', '        11 => Motion::PageUp,\n        10 => Motion::PageDown,'),
 ('a word is a block', B, '                    0 => Pick::Word,\n                    1 => Pick::Block,', '                    1 => Pick::Word,\n                    0 => Pick::Block,'),
 ('redo is said for undo', B, 'out.word(u32::from(history.can_undo()) | u32::from(history.can_redo()) << 1);', 'out.word(u32::from(history.can_redo()) | u32::from(history.can_undo()) << 1);'),
 ('a number in the look loses its high half', B, 'out.word(u32::try_from(bits >> 32).unwrap_or(0));', 'out.word(0);'),
 ('the mixed looks are left out', B, 'let mixed: Vec<_> = look.mixed.iter().filter_map(|key| Some(schema.prop(*key)?.0)).collect();', 'let mixed: Vec<&Name> = Vec::new();'),
]
