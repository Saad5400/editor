"""Bugs planted in what is copied as HTML and in putting brought content in."""
CMD = 'cargo test -q -p ed-product-clm -p ed-bind-wasm --test pages --test session -- brought content_that copied'
P = 'plugins/paste/src/lib.rs'
H = 'crates/html/src/lib.rs'
A = 'crates/api/src/prose.rs'
W = 'bindings/wasm/src/lib.rs'
MUTANTS = [
 ('what is picked stays when content is brought', P, "    if picked {\n        tx.run(editing::DELETE_BACKWARD, &Args::new())?;\n    }\n", ''),
 ('a block with text takes the kind of what is brought', P, "                    if tx.doc().text_len(node) == Some(0) {\n                        dress(tx, node, words)?;\n                    }\n", "                    dress(tx, node, words)?;\n"),
 ('an empty block keeps its kind', P, "                    if tx.doc().text_len(node) == Some(0) {\n                        dress(tx, node, words)?;\n                    }\n", ''),
 ('every block brought goes into the caret\'s block', P, "                tx.place_caret(target, at)?;\n                here = false;", "                tx.place_caret(target, at)?;"),
 ('a new block keeps the kind of the one it was cut from', P, "                    let new = tx.split(node, at)?;\n                    dress(tx, new, words)?;", "                    let new = tx.split(node, at)?;"),
 ('what is brought takes the looks beside it', P, "let looks = Props::default().with(&run.looks);", "let looks = tx.doc().inherited_at(target, at).unwrap_or_default().with(&run.looks);"),
 ('what is brought has no looks', P, "let looks = Props::default().with(&run.looks);", "let looks = Props::default();"),
 ('stretches are written one over the other', P, "                    at = at.saturating_add(units(&run.text));\n", ''),
 ('a title brought is a paragraph', P, "tx.set_kind(node, if words.level.is_some() { title } else { plain })?;", "tx.set_kind(node, plain)?;"),
 ('an item of a list brought is no item', P, "    tx.set_attr(node, key(list::LIST), listed)?;", "    tx.set_attr(node, key(list::LIST), None)?;"),
 ('the depth of an item is lost', P, "    tx.set_attr(node, key(list::LEVEL), depth.map(AttrValue::Int))?;", "    tx.set_attr(node, key(list::LEVEL), None)?;"),
 ('where a block stands is lost', P, "    tx.set_attr(node, key(paragraph::ALIGN), word(&words.align))?;", "    tx.set_attr(node, key(paragraph::ALIGN), None)?;"),
 ('which side a block starts at is lost', P, "    tx.set_attr(node, key(paragraph::DIRECTION), word(&words.dir))?;", "    tx.set_attr(node, key(paragraph::DIRECTION), None)?;"),
 ('what stood after the caret goes before the table', P, "                let tail =\n                    if at < tx.doc().text_len(node).unwrap_or(0) { Some(tx.split(node, at)?) } else { None };", "                let tail: Option<NodeId> = None;"),
 ('a picture brought is its address as words', P, "        return Ok(Run { text: Arc::from(image::OBJECT.to_string()), looks });", "        return Ok(Run { text: Arc::from(image::OBJECT.to_string()), looks: Vec::new() });"),
 ('a picture is brought whatever it says', 'plugins/image/src/lib.rs', "    if !is_source(src) || !side(width) || !side(height) {\n        return None;\n    }\n", ''),
 ('a picture is copied as nothing', H, '                Shown::Picture(src) if src.starts_with("fill:") => {}', '                Shown::Picture(src) if !src.is_empty() => {}'),
 ('every cell is written into the first', P, "                    tx.place_caret(*cell, 0)?;\n                    put(tx, inside)?;", "                    put(tx, inside)?;"),
 ('after a table the block that was there is written into', P, "                strange = tail.is_none();", "                strange = false;"),
 ('tables go as deep as one likes', P, "            if depth >= DEEPEST {\n                return Err(bad(&format!(\"{under}kind\")));\n            }\n", ''),
 ('text of any kind is taken', P, "Some(AttrValue::Str(text)) if !text.is_empty() && typable(text) => Arc::clone(text),", "Some(AttrValue::Str(text)) if !text.is_empty() => Arc::clone(text),"),
 ('a look that makes no sense is left out quietly', P, "            Some(_) => return Err(bad(&name)),\n        }\n    }\n    Ok(Run { text, looks })", "            Some(_) => {}\n        }\n    }\n    Ok(Run { text, looks })"),
 ('a title is copied as a paragraph', H, "                if let Some(level) = passage.title {", "                if let Some(level) = passage.title.filter(|_| false) {"),
 ('items of a list are copied as paragraphs', H, "                } else if let Some(label) = &passage.label {", "                } else if let Some(label) = passage.label.as_ref().filter(|_| false) {"),
 ('bold words are copied plain', H, '        ("b", look.bold && !start.bold),', '        ("b", false),'),
 ('signs are copied as they are', H, "    out.push_str(&safe(&stretch.text).replace('\\n', \"<br>\"));", "    out.push_str(&stretch.text.replace('\\n', \"<br>\"));"),
 ('a link is copied as words', H, "    if let Some(address) = &stretch.link {\n        let _ = write!(out, r#\"<a href=\"{}\">\"#, safe(address));\n    }\n", ''),
 ('a table is copied without its cells', H, "            pieces(out, &cell.pieces);\n", ''),
 ('a block is copied whole though part is picked', A, "                    found.push(Piece::Text(cut(self.passage(node, text, block, room), *from, *to)));", "                    found.push(Piece::Text(self.passage(node, text, block, room)));"),
 ('blocks that are not picked are copied', A, "                Some(None) => {}\n", "                Some(None) => found.push(Piece::Text(self.passage(node, text, block, room))),\n"),
 ('a block only touched at its start is copied', W, "        if spans.len() > 1 && spans.last().is_some_and(|(_, _, to)| *to == 0) {\n            spans.pop();\n        }\n", ''),
 ('a cell brought lies over its own place only', P, "                    if cell.cols == 1 && cell.rows == 1 {\n                        continue;\n                    }\n", "                    if true {\n                        continue;\n                    }\n"),
 ('a cell lies over columns only', P, "let down = cell.rows.saturating_sub(1).saturating_mul(width);", "let down = 0_usize;"),
 ('a cell lies over rows only', P, "let last = at.saturating_add(down).saturating_add(cell.cols.saturating_sub(1));", "let last = at.saturating_add(down);"),
 ('a cell may lie past the edge of its table', P, "(1, most.saturating_sub(at)), Some(1))?;", "(1, most), Some(1))?;"),
]
