"""Bugs planted in: ends of pages left off the first page, the colour of a field that is waited
for, blocks moved among their neighbours."""
CMD = 'cargo test -q -p ed-product-clm -p ed-docx --test pages --test file'
O = 'plugins/document/src/lib.rs'
F = 'plugins/field/src/lib.rs'
P = 'plugins/paragraph/src/lib.rs'
LI = 'plugins/list/src/lib.rs'
DL = 'crates/docx/src/lib.rs'
MUTANTS = [
 ('the first page shows what says it is left off it', O, "    if sheet.number == 1 && story(sheet.doc, head).is_some_and(|node| skips_first(&node)) {\n        return None;\n    }\n", ''),
 ('what is left off the first page is left off every page', O, 'if sheet.number == 1 && story(sheet.doc, head).is_some_and(|node| skips_first(&node)) {', 'if story(sheet.doc, head).is_some_and(|node| skips_first(&node)) {'),
 ('the foot is left off where the head says so', O, 'if sheet.number == 1 && story(sheet.doc, head).is_some_and(|node| skips_first(&node)) {', 'if sheet.number == 1 && story(sheet.doc, true).is_some_and(|node| skips_first(&node)) {'),
 ('prose does not say an end is left off the first page', O, '            let skip_first = skips_first(&node);', '            let skip_first = false;'),
 ('said again, leaving off is a change', O, 'if let Some(value) = value.filter(|value| node.attr(key) != value.as_ref()) {', 'if let Some(value) = value {'),
 ('the edge is set under the name of leaving off', O, 'for (name, value) in [(STORY_SKIP_FIRST, skip), (STORY_EDGE, edge)] {', 'for (name, value) in [(STORY_SKIP_FIRST, skip), (STORY_SKIP_FIRST, edge)] {'),
 ('what is no yes or no is taken for no', O, 'Some(_) => return Err(CommandError::BadArg(Arc::from(STORY_SKIP_FIRST))),', 'Some(_) => Some(None),'),
 ("the Word file has no title's page", DL, '    if title_page {\n        body.xml.push_str("<w:titlePg/>");\n    }\n', ''),
 ("the end that stays is not on the title's page", DL, '        if title_page && !skips(&prose.foot) {', '        if false {'),
 ("every Word file has a title's page", DL, 'let title_page = skips(&prose.head) || skips(&prose.foot);', 'let title_page = true;'),
 ('a field that must be filled looks like any empty one', F, 'Shown::Boxed { text: name, fill: if must { WAITED_FOR } else { EMPTY } }', 'Shown::Boxed { text: name, fill: EMPTY }'),
 ('every empty field looks waited for', F, 'Shown::Boxed { text: name, fill: if must { WAITED_FOR } else { EMPTY } }', 'Shown::Boxed { text: name, fill: WAITED_FOR }'),
 ('only signatures are waited for', F, 'let must = drawn || matches!(props.get(key(REQUIRED)), Some(AttrValue::Bool(true)));\n            Shown::Boxed', 'let must = drawn;\n            Shown::Boxed'),
 ('a block moved down goes up', P, 'r.command(&Name::new(MOVE_BLOCK_DOWN), |tx, _| move_blocks(tx, true))?;', 'r.command(&Name::new(MOVE_BLOCK_DOWN), |tx, _| move_blocks(tx, false))?;'),
 ('what is not shown is a neighbour', P, '        .filter(|node| node.is_live() && !ed_api::is_hidden(node))\n        .map(|node| node.id())\n        .collect();\n    let place', '        .filter(|node| node.is_live())\n        .map(|node| node.id())\n        .collect();\n    let place'),
 ('moved down past the first place, a block lands at the very start', P, 'let pos = at.before.map_or(NodePos::FirstIn(at.holder), NodePos::After);', 'let pos = NodePos::FirstIn(at.holder);'),
 ('moved up, the neighbour goes after the first of what is picked', P, 'at.before.map(|before| (before, NodePos::After(at.last)))', 'at.before.map(|before| (before, NodePos::After(at.first)))'),
 ('the neighbour after is the one after the first picked', P, '        after: at(to.checked_add(1)),', '        after: at(from.checked_add(1)),'),
 ("a list's count goes with the item that moves", LI, '                    if ahead != behind {\n                        tx.set_attr(leading, key(START), behind)?;\n                        tx.set_attr(other, key(START), ahead)?;\n                    }', ''),
]
