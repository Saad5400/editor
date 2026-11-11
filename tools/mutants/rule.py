"""Bugs planted in rules across the page: the rule plugin, the line in a block of text, old rules made into rules."""
CMD = 'cargo test -q -p ed-product-clm -p ed-clm-import --test pages --test import'
R = 'plugins/rule/src/lib.rs'
A = 'crates/inline/src/para.rs'
M = 'products/clm/import/src/lib.rs'
MUTANTS = [
 ('a rule said to be none is one', R, '    node.attr(key()) == Some(&AttrValue::Bool(true))', '    node.attr(key()).is_some()'),
 ('a paragraph with text becomes the rule', R, 'let empty = here.kind() == plain && tx.doc().text_len(here.id()) == Some(0);', 'let empty = here.kind() == plain;'),
 ('an empty title becomes the rule', R, 'let empty = here.kind() == plain && tx.doc().text_len(here.id()) == Some(0);', 'let empty = tx.doc().text_len(here.id()) == Some(0);'),
 ('an empty paragraph is left before the rule', R, 'let empty = here.kind() == plain && tx.doc().text_len(here.id()) == Some(0);', 'let empty = false;'),
 ('a rule does not say it is one', R, '    tx.set_attr(rule, key(), Some(AttrValue::Bool(true)))?;\n', ''),
 ('no paragraph follows a new rule', R, '    let after = tx.insert_node(plain, NodePos::After(rule))?;\n', '    let after = rule;\n'),
 ('the paragraph after a new rule goes before it', R, 'let after = tx.insert_node(plain, NodePos::After(rule))?;', 'let after = tx.insert_node(plain, NodePos::After(here.id()))?;'),
 ('the caret stays where it was', R, '    tx.place_caret(after, 0)?;\n', ''),
 ('a rule written into stays a rule', R, '        r.normaliser(0, mend);\n', ''),
 ('an empty rule is made a paragraph', R, 'let written = tx.doc().text_len(node).is_some_and(|length| length > 0);', 'let written = true;'),
 ('the block split off a rule is a rule', R, '        r.stays_at_split(&Name::new(RULE));\n', ''),
 ('a rule has no line', R, '                style.ruled = Some(COLOR);\n', ''),
 ('every block has a line', R, '            if is_rule(node) {\n                style.ruled', '            if true {\n                style.ruled'),
 ('the line is not drawn', A, '            list.push(Item::Fill { rect, color });\n        }\n        for row in', '        }\n        for row in'),
 ('the line is at the top of the block', A, 'y: at.y.plus(Au(half(first.height.minus(RULE).0))),', 'y: at.y,'),
 ('the line is as wide as nothing', A, '                width: at.width,\n                height: RULE,', '                width: Au::ZERO,\n                height: RULE,'),
 ('the line is as thick as the line of text', A, '                width: at.width,\n                height: RULE,', '                width: at.width,\n                height: first.height,'),
 ('a block forgets that it is ruled', A, 'lead, ruled: style.ruled }', 'lead, ruled: None }'),
 ('old rules are left out', M, '                    ruled.attrs.push((rule::RULE, AttrValue::Bool(true)));\n', ''),
]
