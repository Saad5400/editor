"""Bugs planted in what was built for everyday use: looks set together, words erased whole, a picture's commands, cells of titles, the word under a click, the caret after a step taken back, what comes over."""
CMD = 'cargo test -q -p ed-product-clm --test pages -- text_is_given the_erase_keys a_picture_is_taken the_first_row && cargo test -q -p ed-engine find:: && cargo test -q -p ed-bind-wasm --test session && cargo test -q -p ed-clm-import --test import rows_split'
M = 'plugins/marks/src/lib.rs'
E = 'plugins/editing/src/lib.rs'
I = 'plugins/image/src/lib.rs'
T = 'plugins/table/src/lib.rs'
F = 'crates/engine/src/find.rs'
V = 'crates/engine/src/view.rs'
P = 'products/clm/import/src/lib.rs'
MUTANTS = [
 ('looks not named stay as they were', M, "        looks.push((key(name), value));", "        if value.is_some() {\n            looks.push((key(name), value));\n        }"),
 ('with nothing picked the looks are not carried', M, "        tx.carry(looks);\n        return Ok(Applied::Yes);", "        return Ok(Applied::Yes);"),
 ('a link is cleared with the looks', M, "pub const LOOKS: [&str; 10] = [BOLD, ITALIC, UNDERLINE, STRIKE, CODE, RAISE, FONT, SIZE, COLOR, HIGHLIGHT];", "pub const LOOKS: [&str; 10] = [BOLD, ITALIC, UNDERLINE, STRIKE, CODE, RAISE, FONT, SIZE, COLOR, LINK];"),
 ('a word erased back leaves the spaces before the caret', E, "    let bare = before.trim_end_matches(|c: char| c.is_whitespace() && c != '\\n');", "    let bare = before;"),
 ('a word erased back takes one sign of it', E, "    let word = bare.trim_end_matches(of_word);", "    let word = bare;"),
 ('a word erased on leaves the spaces after it', E, "    let rest = rest.trim_start_matches(|c: char| c.is_whitespace() && c != '\\n');", ""),
 ('a picture kept as it is shows another all the same', I, "    let Some((node, from, to)) = found.filter(|found| !kept(tx, *found)) else {\n        return Ok(Applied::NotApplicable);\n    };\n    let now = vec![", "    let Some((node, from, to)) = found else {\n        return Ok(Applied::NotApplicable);\n    };\n    let now = vec!["),
 ('another picture keeps the old size', I, "    let now = vec![(key(IMAGE), Some(src.clone())), (key(WIDTH), Some(width)), (key(HEIGHT), Some(height))];", "    let now = vec![(key(IMAGE), Some(src.clone()))];"),
 ('a picture taken out by its number is the first', I, "    let (node, at) = found.get(index).and_then(|picture| picture.at).ok_or_else(bad)?;", "    let (node, at) = found.first().filter(|_| index < found.len()).and_then(|picture| picture.at).ok_or_else(bad)?;"),
 ('a cell with its own colour is made grey', T, "            (true, None) => Some(Some(grey.clone())),", "            (true, _) => Some(Some(grey.clone())),"),
 ('any colour is taken off with the titles', T, "            (false, Some(fill)) if *fill == grey => Some(None),", "            (false, Some(_)) => Some(None),"),
 ('at a word\'s end the word after it is the one', F, "    let Some(index) = (if word(after) || !word(before) { after.or(before) } else { before }) else {", "    let Some(index) = after.or(before) else {"),
 ('a sign that is no letter is picked with its neighbours', F, "    if kind(clicked) == 2 {\n        return (start, end);\n    }", ""),
 ('picking on goes from the wrong end of the first word', V, "            let picked = if self.order(start, first).is_lt() {", "            let picked = if self.order(start, first).is_gt() {"),
 ('the block key goes to the block before from anywhere', V, "                    (Motion::BlockUp, Some(_)) if head.offset > 0 => Some(head.node),\n", ""),
 ('a row split off goes back though its cells differ', P, "            .filter(|origin| origin.len() == cells.len());", "            ;"),
 ('the smallest line height text says is taken', P, "        .reduce(f64::max)", "        .reduce(f64::min)"),
]
