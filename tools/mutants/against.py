"""Bugs planted in a version read against an earlier one: what was taken out put back, struck."""
CMD = 'cargo test -q -p ed-bind-wasm --test session -- a_version_read_against how_the_document_differs'
W = 'bindings/wasm/src/lib.rs'
MUTANTS = [
 ('what went from a block is not put back', W, "    for (node, at, gone) in inside {\n        write(&mut tx, node, at, gone);\n    }", "    let _ = inside;"),
 ('a block that went whole is part of the block before it', W, "let whole = |block: NodeId| !live.contains(&block) && went.get(&block).copied() == old.text_len(block);", "let whole = |_: NodeId| false;"),
 ('a block some of whose text went is taken for one that went whole', W, "let whole = |block: NodeId| !live.contains(&block) && went.get(&block).copied() == old.text_len(block);", "let whole = |block: NodeId| went.get(&block).copied() == old.text_len(block) || went.contains_key(&block);"),
 ('what went has no line through it', W, "differs.marked.push(Marked { from, to, color: Color(DELETED), struck: true });", "differs.marked.push(Marked { from, to, color: Color(DELETED), struck: false });"),
 ('what went is told nowhere', W, "                *place = Where::Char(from);\n", ''),
 ('a stroke stands where the text is back', W, "let mut differs = differences(&now, &old, false);", "let mut differs = differences(&now, &old, true);"),
 ('a block that went stands first', W, "let before = then.iter().take(at).rev().find(|other| {", "let before = then.iter().take(0).rev().find(|other| {"),
 ('a block put back says nothing of itself', W, "                let _ = tx.set_attr(new, attr, Some(value.clone()));\n", ''),
 ('what went is put back the first place first', W, "inside.sort_by_key(|found| std::cmp::Reverse((found.0, found.1, was(found.2))));", "inside.sort_by_key(|found| (found.0, found.1, was(found.2)));"),
 ('what went is put back plain', W, "tx.insert_text(node, at, &gone.text, TextProps::Set(gone.props.clone()))", "tx.insert_text(node, at, &gone.text, TextProps::Set(ed_model::Props::default()))"),
 ('a document opened alone tells of another', W, "            against: Vec::new(),", "            against: vec![(Args::new(), Where::Nowhere)],"),
 ('the differences are told where they were', W, "let records = self.against.iter().map(|(said, place)| place.told(doc, said.clone())).collect();", "let records = self.against.iter().map(|(said, _)| Where::Nowhere.told(doc, said.clone())).collect();"),
 ('no stroke where something was taken out', W, "let was = place.filter(|place| strokes && now.anchor_offset(place).is_some());", "let was = place.filter(|_| false);"),
 ('the text of a block that went is put at its start', W, "            let end = tx.doc().text_len(new).unwrap_or(0);\n            write(&mut tx, new, end, gone);", "            write(&mut tx, new, 0, gone);"),
]
