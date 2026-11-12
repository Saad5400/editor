"""Bugs planted in making a row or a column once more and moving it a place."""
CMD = 'cargo test -q -p ed-product-clm --test pages -- a_row_and_a_column'
T = 'plugins/table/src/lib.rs'
MUTANTS = [
 ('the copy holds nothing', T, "        copy_blocks(tx, &from, cell_child_id(grid, row, col))?;\n", ''),
 ('the copy looks like no cell', T, "                if let Some(value) = value.filter(|_| attr != key(HIDDEN)) {\n                    tx.set_attr(made, attr, Some(value.clone()))?;\n                }\n", ''),
 ('the text of the copy has no looks', T, "            tx.insert_text(copy, end, run.text(), TextProps::Set(run.props().clone()))?;\n            end = end.saturating_add(u64::try_from(run.text().encode_utf16().count()).unwrap_or(0));\n        }\n    }\n    Ok(())\n}\n\n/// A line like the caret's", "            tx.insert_text(copy, end, run.text(), TextProps::Inherit)?;\n            end = end.saturating_add(u64::try_from(run.text().encode_utf16().count()).unwrap_or(0));\n        }\n    }\n    Ok(())\n}\n\n/// A line like the caret's"),
 ('a row with a cell that lies over others is made again', T, "    if !whole {\n        return Ok(None);\n    }\n", ''),
 ("the copy stands before the caret's line", T, "    Ok(if copy_line(tx, &at, axis, Some(own_at))?.is_some() { Applied::Yes } else { Applied::NotApplicable })", "    Ok(if copy_line(tx, &at, axis, own_at.checked_sub(1))?.is_some() { Applied::Yes } else { Applied::NotApplicable })"),
 ('a moved line is there twice', T, "    tx.push(Op::Delete { op, elems })?;\n    let grid = at.table.id();\n    let stays", "    let grid = at.table.id();\n    let stays"),
 ('the first line is moved back', T, "            0 => return Ok(Applied::NotApplicable),\n            1 => None,", "            0 | 1 => None,"),
 ('the last line is moved on', T, "    } else if own_at.saturating_add(1) < own.len() {\n        Some(own_at.saturating_add(1))\n    } else {\n        return Ok(Applied::NotApplicable);\n    };", "    } else {\n        Some(own_at.saturating_add(1))\n    };"),
 ('a line moved back goes two places', T, "            at => at.checked_sub(2),", "            at => at.checked_sub(3),"),
 ('the caret is left behind', T, "        tx.place_caret(cell_child_id(grid, row, col), 0)?;\n    }\n    Ok(Applied::Yes)\n}\n\nfn delete", "    }\n    Ok(Applied::Yes)\n}\n\nfn delete"),
]
