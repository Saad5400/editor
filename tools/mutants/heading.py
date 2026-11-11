"""Bugs planted in titles and in the kind of block that follows a kind."""
CMD = 'cargo test -q -p ed-bind-wasm -p ed-product-clm --test session --test pages'
H = 'plugins/heading/src/lib.rs'
G = 'plugins/editing/src/lib.rs'
S = 'crates/api/src/schema.rs'
R = 'crates/api/src/registry.rs'
V = 'crates/engine/src/view.rs'
B = 'bindings/wasm/src/lib.rs'
MUTANTS = [
 ('a level below the first is the last', H, 'usize::try_from((*level).clamp(1, LEVELS)).ok()', 'usize::try_from((*level).clamp(LEVELS, LEVELS)).ok()'),
 ('a level out of range has no size', H, 'usize::try_from((*level).clamp(1, LEVELS)).ok()', 'usize::try_from(*level).ok()'),
 ('every title is the largest', H, 'let size = level(node).and_then(|level| SIZES.get(level.checked_sub(1)?));', 'let size = level(node).and_then(|_| SIZES.first());'),
 ('levels are counted from nought', H, 'SIZES.get(level.checked_sub(1)?)', 'SIZES.get(level)'),
 ('a title is not bold', H, 'let text = TextStyle { bold: true, ..TextStyle::default() };', 'let text = TextStyle::default();'),
 ('a title does not keep with what follows', H, 'let keep = Keep { with_next: true, ..Keep::default() };', 'let keep = Keep::default();'),
 ('no space above a title', H, 'space_before: Au::points(12), space_after: Au::points(6)', 'space_before: Au::ZERO, space_after: Au::points(6)'),
 ('no space below a title', H, 'space_before: Au::points(12), space_after: Au::points(6)', 'space_before: Au::points(12), space_after: Au::ZERO'),
 ('the block after a title is a title', H, '        r.followed_by(&node, &Name::new(paragraph::NODE));\n', ''),
 ('a seventh level is taken', H, 'Some(AttrValue::Int(level)) if (1..=LEVELS).contains(level) => Some(*level),', 'Some(AttrValue::Int(level)) if (1..=LEVELS + 1).contains(level) => Some(*level),'),
 ('a level of the wrong kind means none', H, "                Some(_) => return Err(CommandError::BadArg(Arc::from(\"level\"))),", '                Some(_) => None,'),
 ('any block becomes a title', H, '            if found.kind() != heading && found.kind() != plain {\n                return Ok(Applied::NotApplicable);\n            }\n', ''),
 ('a title stays a title when its level goes', H, 'tx.set_kind(block, if level.is_some() { heading } else { plain })?;', 'tx.set_kind(block, heading)?;'),
 ('the level stays when a title goes', H, 'tx.set_attr(block, level_key(), level.map(AttrValue::Int))?;', 'if level.is_some() {\n                tx.set_attr(block, level_key(), level.map(AttrValue::Int))?;\n            }'),
 ('the block split off keeps its kind', G, '    tx.set_kind(new, next)?;\n', ''),
 ('the block split off keeps what its kind may not carry', G, '    for key in gone {\n        tx.set_attr(new, key, None)?;\n    }\n', ''),
 ('the block split off loses every attribute', G, '.filter(|(key, value, _)| value.is_some_and(|value| !schema.admits_attr(next, *key, value)))', '.filter(|(_, value, _)| value.is_some())'),
 ('a block with text follows too', G, "            if tx.doc().text_len(new) == Some(0) {\n                follow(tx, node, new)?;", "            {\n                follow(tx, node, new)?;"),
 ('the later word about what follows stands', R, 'schema.followers.entry(kind_id(name)).or_insert_with(|| kind_id(next));', 'schema.followers.insert(kind_id(name), kind_id(next));'),
 ('a kind nobody registered may follow', R, '            for name in [name, next] {\n                if !self.nodes.contains_key(&kind_id(name)) {', '            for name in [name] {\n                if !self.nodes.contains_key(&kind_id(name)) {'),
 ('an attribute nobody registered is refused', S, 'self.attrs.get(&key).is_none_or(|rule| rule.admits(kind, value))', 'self.attrs.get(&key).is_some_and(|rule| rule.admits(kind, value))'),
 ('the look does not say the kind', V, '            look.kind = Some(node.kind());\n', ''),
 ('the kind is left out of the look', B, 'out.bytes(kind.map_or("", Name::as_str).as_bytes());', 'out.bytes(&[]);'),
]
