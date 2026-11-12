"""Bugs planted in text that is replaced while it is composed."""
CMD = 'cargo test -q -p ed-product-clm --test pages'
E = 'plugins/editing/src/lib.rs'
MUTANTS = [
 ('replace is not looked at', E, '            if replace > 0 {\n                return recompose(tx, text, replace);\n            }\n', ''),
 ('fewer than none may be replaced', E, 'Some(AttrValue::Int(units)) if *units >= 0 => u64', 'Some(AttrValue::Int(units)) => u64'),
 ('what is no number replaces nothing', E, '                Some(_) => return Err(CommandError::BadArg(Arc::from("replace"))),', '                Some(_) => 0,'),
 ('signs that steer may be composed', E, '    if !text.is_empty() && !typable(text) {\n        return Err(bad("text"));\n    }\n', ''),
 ('no text cannot take the composed away', E, '    if !text.is_empty() && !typable(text) {', '    if !typable(text) {'),
 ('picked text is composed over', E, 'let start = to.checked_sub(replace).filter(|_| from == to).ok_or_else(|| bad("replace"))?;', 'let start = to.checked_sub(replace).ok_or_else(|| bad("replace"))?;'),
 ('more than stands before the caret is replaced', E, 'let start = to.checked_sub(replace).filter(|_| from == to).ok_or_else(|| bad("replace"))?;', 'let start = Some(to.saturating_sub(replace)).filter(|_| from == to).ok_or_else(|| bad("replace"))?;'),
 ('a sign is cut in two', E, '    if !whole {\n        return Err(bad("replace"));\n    }\n', ''),
 ('composing is a step of its own', E, '    tx.step("type", true);\n    let look', '    let look'),
 ('the new text takes the look before it', E, '    let look = tx.doc().inherited_at(node, to).unwrap_or_default();', '    let look = tx.doc().inherited_at(node, start).unwrap_or_default();'),
 ('what was composed stays', E, '    tx.delete_text(node, start, to)?;\n    if !text.is_empty() {', '    if !text.is_empty() {'),
 ('the new text goes after what was composed', E, 'tx.insert_text(node, start, text, TextProps::Set(look.with(tx.carried())))?;', 'tx.insert_text(node, to, text, TextProps::Set(look.with(tx.carried())))?;'),
 ('the caret stays before the new text', E, '    tx.place_caret(node, start.saturating_add(units(text)))?;\n    Ok(Applied::Yes)\n}\n\n/// Characters', '    tx.place_caret(node, start)?;\n    Ok(Applied::Yes)\n}\n\n/// Characters'),
]
