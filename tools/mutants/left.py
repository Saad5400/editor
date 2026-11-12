"""Bugs planted in striking out the blocks of a clause that was left."""
CMD = 'cargo test -q -p ed-product-clm -p ed-clm-import --test pages --test import -- clause'
C = 'plugins/clause/src/lib.rs'
I = 'products/clm/import/src/lib.rs'
MUTANTS = [
 ('the blocks of a clause that was left are not told so', C, "    strike_body(tx, &id)?;\n    Ok(Applied::Yes)\n}\n\n/// Say on every block", "    Ok(Applied::Yes)\n}\n\n/// Say on every block"),
 ('a new wording of a clause that was left is not struck out', C, "    strike_body(tx, &id)?;\n    tx.place_caret(title, 0)?;", "    tx.place_caret(title, 0)?;"),
 ('the blocks stay struck out when the clause is taken', C, "    let said = gone.then_some(AttrValue::Bool(true));", "    let said = Some(AttrValue::Bool(true));"),
 ('the blocks of every clause are struck out', C, "let gone = blocks.iter().find(|node| is_title(node)).is_some_and(|title| left(title));", "let gone = true;"),
 ('made plain, the blocks stay struck out', C, "        tx.set_attr(block.id(), key(LEFT_OUT), None)?;\n", ''),
 ('the blocks say so and look as before', C, "            if (is_title(node) && left(node)) || body {", "            if is_title(node) && left(node) {"),
 ('the title of a clause that was left looks as before', C, "            if (is_title(node) && left(node)) || body {", "            if body {"),
 ('the old editor\'s left clause comes over unstruck', I, "                inner.attrs.push((clause::LEFT_OUT, AttrValue::Bool(true)));\n", ''),
 ('every old clause that was not taken comes over struck out', I, 'if !taken && attrs.get("optional").and_then(Value::as_bool) == Some(true) {', 'if !taken {'),
 ('every old clause that may be left comes over struck out', I, 'if !taken && attrs.get("optional").and_then(Value::as_bool) == Some(true) {', 'if attrs.get("optional").and_then(Value::as_bool) == Some(true) {'),
]
