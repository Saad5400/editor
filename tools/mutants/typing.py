"""Bugs planted in signs typed around words, the erase key in titles, and the paragraph after a table."""
CMD = 'cargo test -q -p ed-product-clm --test pages -- signs_typed the_erase_key_makes a_table_that_ends a_marker_and commands_about_clauses a_table_is_made a_table_in_a_cell'
M = 'plugins/marks/src/lib.rs'
H = 'plugins/heading/src/lib.rs'
C = 'plugins/clause/src/lib.rs'
T = 'plugins/table/src/lib.rs'
MUTANTS = [
 ('text put in whole is looked at for signs', M, "        if typed.len() != mark.len_utf8() || !starts || !hugged || words.contains([mark, OBJECT]) {", "        if !starts || !hugged || words.contains([mark, OBJECT]) {"),
 ('a sign need not start a word', M, "        if typed.len() != mark.len_utf8() || !starts || !hugged || words.contains([mark, OBJECT]) {", "        if typed.len() != mark.len_utf8() || !hugged || words.contains([mark, OBJECT]) {"),
 ('signs need not hug the words', M, "        if typed.len() != mark.len_utf8() || !starts || !hugged || words.contains([mark, OBJECT]) {", "        if typed.len() != mark.len_utf8() || !starts || words.contains([mark, OBJECT]) {"),
 ('words may hold the sign', M, "        if typed.len() != mark.len_utf8() || !starts || !hugged || words.contains([mark, OBJECT]) {", "        if typed.len() != mark.len_utf8() || !starts || !hugged {"),
 ('the look goes on into what is typed next', M, "        tx.carry(vec![(key(name), None)]);\n        return Ok(Applied::Yes);", "        return Ok(Applied::Yes);"),
 ('the opening sign stays', M, "        tx.delete_text(node, first, first.saturating_add(sign_wide))?;\n", ""),
 ('what was typed of the closing sign stays', M, "        if last < from {\n            tx.delete_text(node, last, from)?;\n        }\n", ""),
 ('the words take no look', M, "            vec![(key(name), Some(AttrValue::Bool(true)))],\n        )?;\n        tx.delete_text(node, first", "            vec![(key(name), None)],\n        )?;\n        tx.delete_text(node, first"),
 ('an opening bracket does not start a word', M, 'c.is_whitespace() || "([{\\"\'«،".contains(c)', 'c.is_whitespace()'),
 ('the erase key leaves a title a title', H, "    tx.set_kind(block, plain)?;\n    tx.set_attr(block, level_key(), None)?;", "    tx.set_attr(block, level_key(), None)?;"),
 ('a title made a paragraph keeps its level', H, "    tx.set_kind(block, plain)?;\n    tx.set_attr(block, level_key(), None)?;", "    tx.set_kind(block, plain)?;"),
 ('a title made a paragraph keeps its number', H, "    tx.set_attr(block, attr_key(&Name::new(NUMBERED)), None)?;\n    Ok(Applied::Yes)\n}", "    Ok(Applied::Yes)\n}"),
 ('the erase key anywhere in a title makes it a paragraph', H, "    let Some((block, 0, 0)) = tx.span() else {", "    let Some((block, _, _)) = tx.span() else {"),
 ('the erase key takes a clause whose title has words', C, "tx.doc().node(node).filter(|found| is_title(found) && empty(found))", "tx.doc().node(node).filter(|found| is_title(found))"),
 ('a clause with words goes whole', C, "    if bare { remove(tx, &said) } else { unwrap(tx, &said) }", "    remove(tx, &said)"),
 ('an empty clause is left as empty blocks', C, "    if bare { remove(tx, &said) } else { unwrap(tx, &said) }", "    unwrap(tx, &said)"),
 ('no paragraph follows a table that ends the document', T, "        r.normaliser(0, followed);\n", ""),
 ('a paragraph follows any block that ends the document', T, "    let ends = last(tx.doc()).filter(|found| found.kind() == table);", "    let ends = last(tx.doc());"),
 ('a change elsewhere gives a table that already ended the document its paragraph', T, "ends.filter(|now| ended.as_ref().is_none_or(|was| was.id() != now.id()))", "ends"),
]
