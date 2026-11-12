"""Bugs planted in notes."""
CMD = 'cargo test -q -p ed-product-clm --test pages -- a_note_is_a_number the_set_of_plugins notes_brought content_brought a_table_brought'
N = 'plugins/note/src/lib.rs'
B = 'crates/inline/src/block.rs'
P = 'plugins/paste/src/lib.rs'
MUTANTS = [
 ('a note in a note is taken', N, "    if tx.doc().node(node).is_none_or(|here| of(&here).is_some()) {", "    if tx.doc().node(node).is_none() {"),
 ('a note said with words puts the caret into them', N, "            tx.place_caret(node, at.saturating_add(1))?;\n        }\n        None => tx.place_caret(para, 0)?,", "            tx.place_caret(para, 0)?;\n        }\n        None => tx.place_caret(para, 0)?,"),
 ('the numbers are not counted', N, "        if mark.number != Some(number) {", "        if false {"),
 ('the numbers count from nought', N, "        let number = i64::try_from(order.len()).unwrap_or(i64::MAX).saturating_add(1);", "        let number = i64::try_from(order.len()).unwrap_or(i64::MAX);"),
 ('a note whose sign is gone keeps its words', N, "        if !seen.contains(&id) {\n            tx.delete_node(node)?;\n        }", "        if false {\n            tx.delete_node(node)?;\n        }"),
 ('the words stand in the order they were written', N, "    if tail != wanted.as_slice() {", "    if false {"),
 ('a note has no number before its words', N, "                    first.then(|| {", "                    false.then(|| {"),
 ('every paragraph of a note has the number', N, "                    let first = before != Some(id);", "                    let first = true;"),
 ('a note is not taken away from inside its words', N, "    if let Some(id) = tx.doc().node(node).and_then(|here| of(&here).cloned()) {\n        return Ok(Some(id));\n    }\n", ""),
 ('the note after the caret is the one meant', N, "    let before = if from == to { from.saturating_sub(1) } else { from };", "    let before = from;"),
 ('words with a line break are taken', N, "        Some(AttrValue::Str(text)) if text.len() <= LONGEST && !text.chars().any(char::is_control) => {", "        Some(AttrValue::Str(text)) if text.len() <= LONGEST => {"),
 ('the sign is not drawn', B, "                    what: What::Boxed { text: Arc::new(line), fill: ed_display::Color(0) },\n                    width: across.max(least),", "                    what: What::Boxed { text: Arc::new(self.fitted(\"\", &inner, room).0), fill: ed_display::Color(0) },\n                    width: across.max(least),"),
 ('whoever asks is told the notes without their words', N, '            .with("text", AttrValue::Str(Arc::from(lines.join("\\n"))));', '            .with("text", AttrValue::Str(Arc::from("")));'),
 ('what is brought after a table goes on in a note', P, "tx.doc().node(*next).is_some_and(|node| note::of(&node).is_none())", "tx.doc().node(*next).is_some()"),
 ('a note that is brought is not put in', P, "const BRINGERS: [&str; 2] = [field::INSERT_FIELD, note::INSERT_NOTE];", "const BRINGERS: [&str; 2] = [field::INSERT_FIELD, field::INSERT_FIELD];"),
]
