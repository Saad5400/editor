"""Bugs planted in commands over what is picked across several blocks."""
CMD = 'cargo test -q -p ed-product-clm -p ed-bind-wasm --test pages --test session'
X = 'crates/api/src/tx.rs'
M = 'plugins/marks/src/lib.rs'
Q = 'plugins/paragraph/src/lib.rs'
H = 'plugins/heading/src/lib.rs'
T = 'plugins/list/src/lib.rs'
MUTANTS = [
 ('what is picked backwards is read forwards', X, 'let (first, last) = if forwards { (anchor, head) } else { (head, anchor) };\n        let mut spans', 'let (first, last) = (anchor, head);\n        let mut spans'),
 ('the first block is picked from its start', X, 'let from = if node == first.container { first.offset } else { 0 };\n            let to = if node == last.container { last.offset } else { self.doc.text_len(node).unwrap_or(0) };\n            spans.push', 'let from = 0;\n            let to = if node == last.container { last.offset } else { self.doc.text_len(node).unwrap_or(0) };\n            spans.push'),
 ('the last block is picked to its end', X, 'let to = if node == last.container { last.offset } else { self.doc.text_len(node).unwrap_or(0) };\n            spans.push', 'let to = self.doc.text_len(node).unwrap_or(0);\n            spans.push'),
 ('what is picked runs on to the end of the document', X, '            spans.push((node, from, to));\n            if node == last.container {\n                break;\n            }', '            spans.push((node, from, to));'),
 ('blocks before the first are picked too', X, 'text_nodes(&self.doc).into_iter().skip_while(|node| *node != first.container)', 'text_nodes(&self.doc).into_iter()'),
 ('a block touched at its start is one of the blocks', X, '        if spans.len() > 1 && spans.last().is_some_and(|(_, _, to)| *to == 0) {\n            spans.pop();\n        }\n', ''),
 ('the last block is never one of the blocks', X, 'if spans.len() > 1 && spans.last().is_some_and(|(_, _, to)| *to == 0) {', 'if spans.len() > 1 {'),
 ('a caret at the start of a block has no block', X, 'if spans.len() > 1 && spans.last().is_some_and(|(_, _, to)| *to == 0) {', 'if spans.last().is_some_and(|(_, _, to)| *to == 0) {'),
 ('a look goes on the first stretch only', M, '    for (node, from, to) in spans {\n        tx.set_props(node, from, to, vec![(key, (!all).then_some(AttrValue::Bool(true)))])?;\n    }', '    for (node, from, to) in spans.into_iter().take(1) {\n        tx.set_props(node, from, to, vec![(key, (!all).then_some(AttrValue::Bool(true)))])?;\n    }'),
 ('a look is on when any stretch has it', M, '    let all = spans.iter().all(has);', '    let all = spans.iter().any(has);'),
 ('a value goes on the last stretch only', M, '    for (node, from, to) in spans {\n        tx.set_props(node, from, to, vec![(key(name), value.clone())])?;\n    }', '    for (node, from, to) in spans.into_iter().rev().take(1) {\n        tx.set_props(node, from, to, vec![(key(name), value.clone())])?;\n    }'),
 ('an empty stretch counts as picked text', M, '    tx.spans().into_iter().filter(|(_, from, to)| to > from).collect()', '    tx.spans()'),
 ('a word is set on the first block only', Q, '    for node in &blocks {\n        tx.set_attr(*node, key(name), value.clone())?;\n    }', '    for node in blocks.iter().take(1) {\n        tx.set_attr(*node, key(name), value.clone())?;\n    }'),
 ('settings go on the last block only', Q, '    for node in &blocks {\n        for (key, value) in &changes {', '    for node in blocks.iter().rev().take(1) {\n        for (key, value) in &changes {'),
 ('only the first setting is set', Q, '        for (key, value) in &changes {\n            tx.set_attr(*node, *key, value.clone())?;\n        }', '        for (key, value) in changes.iter().take(1) {\n            tx.set_attr(*node, *key, value.clone())?;\n        }'),
 ('a line height goes on the first block only', Q, '            for node in &blocks {\n                tx.set_attr(*node, key(LINE_PERCENT), percent.clone())?;', '            for node in blocks.iter().take(1) {\n                tx.set_attr(*node, key(LINE_PERCENT), percent.clone())?;'),
 ('a title is made of the first block only', H, '            for block in &blocks {\n                tx.set_kind(', '            for block in blocks.iter().take(1) {\n                tx.set_kind('),
 ('a block of another kind stops the others', H, 'let blocks: Vec<NodeId> = tx.blocks().into_iter().filter(ours).collect();', 'let blocks: Vec<NodeId> = tx.blocks().into_iter().take_while(ours).collect();'),
 ('a kind some have is taken from all', T, 'if blocks.iter().all(|node| kind(node) == Some(asked)) {', 'if blocks.iter().any(|node| kind(node) == Some(asked)) {'),
 ('a kind is taken from the first block only', T, '        for node in &blocks {\n            leave(tx, node.id())?;\n        }', '        for node in blocks.iter().take(1) {\n            leave(tx, node.id())?;\n        }'),
 ('every block picked is told where to start', T, "        tx.set_attr(first.id(), key(START), Some(AttrValue::Int(1)))?;\n    }\n    for node in &blocks {\n        tx.set_attr(node.id(), key(LIST), Some(AttrValue::Str(Arc::from(asked))))?;", "        tx.set_attr(first.id(), key(START), Some(AttrValue::Int(1)))?;\n    }\n    for node in &blocks {\n        tx.set_attr(node.id(), key(START), Some(AttrValue::Int(1)))?;\n        tx.set_attr(node.id(), key(LIST), Some(AttrValue::Str(Arc::from(asked))))?;"),
 ('a list is made of the first block only', T, '    for node in &blocks {\n        tx.set_attr(node.id(), key(LIST), Some(AttrValue::Str(Arc::from(asked))))?;', '    for node in blocks.iter().take(1) {\n        tx.set_attr(node.id(), key(LIST), Some(AttrValue::Str(Arc::from(asked))))?;'),
 ('only the first item moves a level', T, 'for node in blocks(tx).iter().filter(|node| kind(node).is_some()) {\n        moved |= shift_one(tx, node, by)?;', 'for node in blocks(tx).iter().filter(|node| kind(node).is_some()).take(1) {\n        moved |= shift_one(tx, node, by)?;'),
 ('blocks that are no items move a level', T, 'for node in blocks(tx).iter().filter(|node| kind(node).is_some()) {\n        moved |= shift_one(tx, node, by)?;', 'for node in blocks(tx).iter() {\n        moved |= shift_one(tx, node, by)?;'),
 ('the count starts again at the last item picked', T, 'let Some(node) = blocks(tx).into_iter().find(|node| kind(node).is_some()) else {', 'let Some(node) = blocks(tx).into_iter().rfind(|node| kind(node).is_some()) else {'),
]
