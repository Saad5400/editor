"""Bugs planted in text set in columns."""
CMD = 'cargo test -q -p ed-product-clm -p ed-docx --test pages --test file -- the_text_of_a_page_is_set_in_columns up_and_down_go text_set_in_columns the_sheet_a_document'
G = 'crates/layout/src/pages.rs'
P = 'crates/layout/src/paint.rs'
L = 'crates/layout/src/layout.rs'
D = 'plugins/document/src/lib.rs'
A = 'crates/api/src/prose.rs'
X = 'crates/docx/src/lib.rs'
MUTANTS = [
 ('a page has one column whatever is said', G, "        for column in 0..count {", "        for column in 0..1 {"),
 ('every column starts where the page started', G, "            let from = if column == 0 { token_in.clone() } else { token_out.clone() };", "            let from = token_in.clone();"),
 ('columns stand on one another', G, "                        inline: Au(step.0.saturating_mul(i32::try_from(at).unwrap_or(0))),", "                        inline: Au::ZERO,"),
 ('the room between columns is not kept', G, "                let step = wide.plus(gap);", "                let step = wide;"),
 ('columns too narrow to read are made', G, "let count = (1..=asked).rev().find(|count| *count == 1 || fits(*count) >= narrowest).unwrap_or(1);", "let count = asked;"),
 ('a change of columns leaves the pages as they were', G, "        if geometry != self.geometry || columns != self.columns {", "        if geometry != self.geometry {"),
 ('the caret never goes on to the next column', P, "        let next = if down { here.checked_add(1) } else { here.checked_sub(1) }?;", "        let next = if down { None::<usize> } else { here.checked_sub(1) }?;"),
 ('the caret goes into the next column where it stood on the sheet', P, "    Some((all.iter().filter(inside).collect(), x.minus(from.x).plus(target.x)))", "    Some((all.iter().filter(inside).collect(), x))"),
 ('one column is stored as one', D, "                    Some(AttrValue::Int(1)) if name == COLUMNS => None,\n", ""),
 ('the document does not say its columns', D, "        r.columns(|doc| columns(doc.root()));\n", ""),
 ('the room between columns is always the usual', D, "    let gap = length(root, COLUMN_GAP, 0, MARGIN).unwrap_or(GAP);", "    let gap = GAP;"),
 ('the files give a block the whole page across', A, "            Au(whole.minus(Au(gap.0.saturating_mul(count.saturating_sub(1)))).0.div_euclid(count)).max(Au(1));", "            whole;"),
 ('Word is not told of columns', X, "    if count > 1 {\n        let _ = write!(xml, r#\"<w:cols", "    if count > 9 {\n        let _ = write!(xml, r#\"<w:cols"),
 ('a page is entered at its last column', P, "if first { (0..set.len()).collect() } else { (0..set.len()).rev().collect() };", "(0..set.len()).rev().collect();"),
]
