"""Bugs planted in telling files what kind of list a block is an item of."""
CMD = 'cargo test -q -p ed-docx -p ed-bind-wasm --test file --test session -- list copied'
D = 'crates/docx/src/part.rs'
H = 'crates/html/src/lib.rs'
L = 'plugins/list/src/lib.rs'
A = 'crates/api/src/prose.rs'
MUTANTS = [
 ('every item starts a list of its own', D, "            && (dots || item.number == expected);", "            && false;"),
 ('a list that starts again counts on', D, "            && (dots || item.number == expected);", "            && true;"),
 ('a list of another kind counts on', D, "let goes_on = self.lists.last().is_some_and(|(counted, _)| *counted == item.counted)", "let goes_on = self.lists.last().is_some()"),
 ('a list that starts later starts at one', D, "let start = (!dots && item.number != 1).then_some((item.depth.min(8), item.number));", "let start: Option<(u8, u64)> = None;"),
 ('an item does not end the counting under it', D, "                core::cmp::Ordering::Greater => *next = 1,", "                core::cmp::Ordering::Greater => {}"),
 ('the next item is expected with the same number', D, "core::cmp::Ordering::Equal => *next = item.number.saturating_add(1),", "core::cmp::Ordering::Equal => *next = item.number,"),
 ('levelled numbers are handed to Word', D, "        Counted::Levels => None,", "        Counted::Levels => Some(\"decimal\"),"),
 ('a title is an item of a list', D, "let listed = passage.list.filter(|_| passage.title.is_none()).and_then(|item| {", "let listed = passage.list.and_then(|item| {"),
 ("the number is written out beside Word's own", D, "        self.words(part, passage, listed.is_none());", "        self.words(part, passage, true);"),
 ('the paragraph does not say its list', D, '            let _ = write!(out, r#"<w:numPr><w:ilvl w:val="{depth}"/><w:numId w:val="{list}"/></w:numPr>"#);\n', ''),
 ("every depth counts with the first depth's number", D, '                _ => format!("%{}.", depth.saturating_add(1)),', '                _ => "%1.".to_owned(),'),
 ('a list in a list is copied beside it', H, "                    let depth = usize::from(item.depth).saturating_add(1);", "                    let depth = 1;"),
 ('a list of another kind is copied as the one before', H, "                    if open.len() == depth && open.last() != Some(&item.counted) {\n                        close(out, &mut open, depth.saturating_sub(1));\n                    }\n", ''),
 ('letters are copied as numbers', L, "            ALPHA => Counted::Letters,\n", ''),
 ('the plugin says nothing of lists to files', L, "        r.lists(listed);\n", ''),
 ('part of an item is copied as an item', A, "        passage.label = None;\n        passage.list = None;", "        passage.label = None;"),
]
