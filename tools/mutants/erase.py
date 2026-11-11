"""Bugs planted in erasing what is picked across any blocks."""
CMD = 'cargo test -q -p ed-product-clm --test pages'
G = 'plugins/editing/src/lib.rs'
MUTANTS = [
 ('a table between goes with all that is inside it', G, '    if matches!(node.body(), Body::Inline(_)) {\n        tx.delete_node(node.id())?;\n        return Ok(());\n    }\n', '    if true {\n        tx.delete_node(node.id())?;\n        return Ok(());\n    }\n'),
 ('a block of text between stays', G, '    for node in &between {\n        drop_node(tx, node)?;\n    }\n', ''),
 ('the first block picked goes whole', G, '            if inside {\n                between.push(Arc::clone(child));\n            }\n            inside |= Some(child.id()) == from;', '            inside |= Some(child.id()) == from;\n            if inside {\n                between.push(Arc::clone(child));\n            }'),
 ('the last block picked goes whole', G, '            if Some(child.id()) == to {\n                break;\n            }\n            if inside {', '            if inside {'),
 ('text in a block that goes whole is erased first', G, '        if !goes_whole && end > start {', '        if end > start {'),
 ('only the first stretch is erased', G, '        if !goes_whole && end > start {\n            tx.delete_text(*node, *start, *end)?;\n        }\n    }', '        if !goes_whole && end > start {\n            tx.delete_text(*node, *start, *end)?;\n        }\n        break;\n    }'),
 ('the two ends are never joined', G, '    if from == Some(first.0) && to == Some(last.0) {\n        tx.join(last.0)?;\n    }\n', ''),
 ('the two ends are joined wherever they are', G, '    if from == Some(first.0) && to == Some(last.0) {', '    if true {'),
 ('ends are joined when only the first is beside', G, '    if from == Some(first.0) && to == Some(last.0) {', '    if from == Some(first.0) {'),
 ('the caret goes to the end of what was picked', G, '    tx.place_caret(first.0, first.1)?;\n    Ok(Some(caret))\n}', '    tx.place_caret(last.0, 0)?;\n    Ok(Some(caret))\n}'),
 ('the holder is the root whatever the ends share', G, 'let holder = up_first.iter().find(|id| up_last.contains(id)).copied();', 'let holder = up_first.last().copied();'),
]
