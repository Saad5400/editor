"""Bugs planted in reading blocks by name and in the marks the application lays over text."""
CMD = 'cargo test -q -p ed-bind-wasm --test session'
P = 'plugins/paragraph/src/lib.rs'
V = 'crates/engine/src/view.rs'
W = 'bindings/wasm/src/lib.rs'
MUTANTS = [
 ('the name asked for is not looked at', P, '        if only.is_some_and(|only| name.as_ref() != Some(only)) {\n            continue;\n        }\n', ''),
 ('a block without a name answers to any', P, 'if only.is_some_and(|only| name.as_ref() != Some(only)) {', 'if only.is_some_and(|only| name.as_ref().is_some_and(|name| name != only)) {'),
 ('the name is not told', P, '        if let Some(name) = name {\n            said = said.with("ref", AttrValue::Str(name));\n        }\n', ''),
 ('the text is told empty', P, 'AttrValue::Str(Arc::from(doc.text(node).unwrap_or_default()))', 'AttrValue::Str(Arc::from(""))'),
 ('a block says no place', P, '        found.push(Told { said, at: Some((node, 0)) });', '        found.push(Told { said, at: None });'),
 ('the blocks answer nothing', P, '        r.answer(&Name::new(BLOCKS), told)?;\n', ''),
 ('what is no object has no place', W, 'pages.object(node, offset).or_else(caret)', 'pages.object(node, offset)'),
 ('the kind is not told', W, '''            if let Some(kind) = kind {\n                said = said.with("kind", AttrValue::Str(Arc::from(kind.as_str())));\n            }\n''', ''),
 ('a group is added to what it showed', V, '            self.marked.insert(Arc::from(group), marked);', '            self.marked.entry(Arc::from(group)).or_default().extend(marked);'),
 ('no stretches leave the group', V, '        if marked.is_empty() {\n            self.marked.remove(group);\n        } else {', '        if marked.is_empty() {\n        } else {'),
 ('a mark is drawn with a caret', V, '                overlay.behind.items.extend(stretch.behind.items);\n            }\n        }\n        for other', '                overlay.behind.items.extend(stretch.behind.items);\n                overlay.behind.items.extend(stretch.front.items);\n            }\n        }\n        for other'),
 ('marks are not drawn', V, '                overlay.behind.items.extend(stretch.behind.items);\n            }\n        }\n        for other', '            }\n        }\n        for other'),
 ('a stretch past the end is not shown', W, 'let (from, to) = (u64::from(from).min(end), u64::from(to).min(end));', 'let (from, to) = (u64::from(from), u64::from(to));'),
 ('a stretch that holds nothing is counted', W, 'if let Some((from, to)) = ends.filter(|_| from < to) {', 'if let Some((from, to)) = ends {'),
 ('text typed at the start of a mark is taken in', W, 'doc.anchor_at(node, from, Side::Before).zip(doc.anchor_at(node, to, Side::After))', 'doc.anchor_at(node, from, Side::After).zip(doc.anchor_at(node, to, Side::After))'),
 ('the colour said is not used for marks', W, 'marked.push(Marked { from, to, color: Color(color) });', 'marked.push(Marked { from, to, color: Color(0) });'),
 ('a block that is not there ends the request', W, '''            let Some((node, _)) = found.first().and_then(|block| block.at) else {\n                continue;\n            };''', '''            let Some((node, _)) = found.first().and_then(|block| block.at) else {\n                break;\n            };'''),
 ('a request cut short shows what was read', W, '''                input.str().zip(input.word()).zip(input.word().zip(input.word()))\n            else {\n                return 0;\n            };''', '''                input.str().zip(input.word()).zip(input.word().zip(input.word()))\n            else {\n                break;\n            };'''),
 ('the count shown is the count asked', W, '        let shown = u32::try_from(marked.len()).unwrap_or(u32::MAX);', '        let shown = count;'),
]
