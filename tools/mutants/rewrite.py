"""Bugs planted in writing, adding and removing blocks by name."""
CMD = 'cargo test -q -p ed-product-clm --test pages'
P = 'plugins/paragraph/src/lib.rs'
MUTANTS = [
 ('the whole block is written anew', P, 'old.chars().zip(new.chars()).take_while(|(a, b)| a == b).map(|(a, _)| a.len_utf8()).sum();', '0;'),
 ('nothing in common at the end is kept', P, '        .take_while(|(a, b)| a == b)\n        .map(|(a, _)| a.len_utf8())\n        .sum();\n    let middle', '        .take_while(|(a, b)| a == b && false)\n        .map(|(a, _)| a.len_utf8())\n        .sum();\n    let middle'),
 ('a field may be written in', P, "(!c.is_control() || c == '\\t' || c == '\\n') && c != OBJECT)", "(!c.is_control() || c == '\\t' || c == '\\n'))"),
 ('signs that steer may be written', P, "(!c.is_control() || c == '\\t' || c == '\\n') && c != OBJECT)", "c != OBJECT)"),
 ('a tab may not be written', P, "(!c.is_control() || c == '\\t' || c == '\\n') && c != OBJECT)", "(!c.is_control() || c == '\\n') && c != OBJECT)"),
 ('what is written is not checked', P, '    if !writable(&written) {\n        return Err(bad());\n    }\n', ''),
 ('the new words take the look before them', P, '        let props = match look {', '        let props = match look.filter(|_| false) {'),
 ('the old middle stays', P, '    tx.delete_text(node, from, to)?;\n    if !written.is_empty() {', '    if !written.is_empty() {'),
 ('the new middle goes after the old one\'s end', P, '        tx.insert_text(node, from, &written, props)?;', '        tx.insert_text(node, to, &written, props)?;'),
 ('the middle is counted in bytes', P, '    let to = from.saturating_add(units(&gone));', '    let to = from.saturating_add(u64::try_from(gone.len()).unwrap_or(0));'),
 ('the start is counted in bytes', P, '    let from = units(old.get(..same_start).unwrap_or(""));', '    let from = u64::try_from(same_start).unwrap_or(0);'),
 ('the new block goes first in the document', P, 'NodePos::After(after))?;\n    if !text.is_empty() {', 'NodePos::FirstIn(tx.doc().root().id()))?;\n    if !text.is_empty() {'),
 ('the new block has no words', P, '    if !text.is_empty() {\n        tx.insert_text(block, 0, text, TextProps::Inherit)?;\n    }\n', ''),
 ('the new block has no name', P, '    if let Some(name) = name {\n        tx.set_attr(block, key(REF), Some(AttrValue::Str(Arc::clone(name))))?;\n    }\n', ''),
 ('a name that is taken is given again', P, 'Some(AttrValue::Str(name)) if nameable(name) && find(tx.doc(), name).is_none() => Some(name),', 'Some(AttrValue::Str(name)) if nameable(name) => Some(name),'),
 ('what is no name names the new block', P, 'Some(AttrValue::Str(name)) if nameable(name) && find(tx.doc(), name).is_none() => Some(name),', 'Some(AttrValue::Str(name)) if find(tx.doc(), name).is_none() => Some(name),'),
 ('words that hold an object are added', P, '        Some(AttrValue::Str(text)) if writable(text) => text,', '        Some(AttrValue::Str(text)) => text,'),
 ('the block named is not taken away', P, '    let node = named(tx, args, "ref")?;\n    tx.delete_node(node)?;', '    let _ = named(tx, args, "ref")?;'),
 ('a name nobody has is no fault', P, 'find(tx.doc(), args.str(arg)?).ok_or_else(|| CommandError::BadArg(Arc::from(arg)))', 'find(tx.doc(), args.str(arg)?).or_else(|| ed_api::text_nodes(tx.doc()).first().copied()).ok_or_else(|| CommandError::BadArg(Arc::from(arg)))'),
]
