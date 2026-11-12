"""Bugs planted in picking the cells of a table from corner to corner."""
CMD = 'cargo test -q -p ed-product-clm -p ed-bind-wasm --test pages --test session pick'
T = 'plugins/table/src/lib.rs'
X = 'crates/api/src/tx.rs'
V = 'crates/engine/src/view.rs'
E = 'crates/engine/src/editor.rs'
MUTANTS = [
 ('the table says nothing of what is picked', T, "        r.picks(picks);\n", ''),
 ('one cell counts as cells picked', T, "if from.table.id() != to.table.id() || (from.row, from.col) == (to.row, to.col) {\n        return None;", "if from.table.id() != to.table.id() {\n        return None;"),
 ('two tables are picked as one', T, "if from.table.id() != to.table.id() || (from.row, from.col) == (to.row, to.col) {\n        return None;", "if (from.row, from.col) == (to.row, to.col) {\n        return None;"),
 ('a merged cell is picked in part', T, "            if slot.row <= bottom && last_row >= top && slot.col <= right && last_col >= left {\n                (top, bottom) = (top.min(slot.row), bottom.max(last_row));\n                (left, right) = (left.min(slot.col), right.max(last_col));\n            }\n", ''),
 ('the cells are picked without their text', T, "            picked.texts.extend(texts_under(doc, cell.id()));\n", ''),
 ('the cells are picked without their boxes', T, "            picked.boxes.push(cell.id());\n", ''),
 ('a column is picked as the table', T, "let (first_col, last_col) = if what == Pick::Column { (at.col, at.col) } else { (0, cols) };", "let (first_col, last_col) = (0, cols);"),
 ('a column is picked as a row of it', T, "let (first_row, last_row) = if what == Pick::Row { (at.row, at.row) } else { (0, rows) };", "let (first_row, last_row) = if what != Pick::Table { (at.row, at.row) } else { (0, rows) };"),
 ('a row starts at the caret\'s column', T, "let (first_col, last_col) = if what == Pick::Column { (at.col, at.col) } else { (0, cols) };", "let (first_col, last_col) = if what == Pick::Column { (at.col, at.col) } else { (at.col, cols) };"),
 ('commands do not follow what the plugins say is picked', X, "        if let Some(picked) = said {\n            let whole", "        if let Some(picked) = said.filter(|_| false) {\n            let whole"),
 ('picked cells are picked in part', X, "let whole = |node: NodeId| (node, 0, self.doc.text_len(node).unwrap_or(0));", "let whole = |node: NodeId| (node, 0, self.doc.text_len(node).unwrap_or(0).min(1));"),
 ('the editor does not hand its plugins to a command', E, "        .within(&self.registry);", "        ;"),
 ('what is copied is everything between', V, "            return texts.join(\"\\n\");\n", ''),
 ('the cells are not covered', V, "                if let Some(rect) = ed_layout::frame(shown, &geometry, node) {\n                    overlay.behind.push(Item::Fill { rect, color: behind });\n                }\n", ''),
]
