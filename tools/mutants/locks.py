"""Bugs planted in a table's line colour, its lock, and a picture's lock."""
CMD = 'cargo test -q -p ed-product-clm -p ed-clm-import -p ed-docx --test pages --test import --test file -- a_table_s_lines a_picture_that_is_kept cells_merged pictures_kept a_table_whose_rows a_picture_may_float a_contract_that_is_pdf'
T = 'plugins/table/src/lib.rs'
Y = 'plugins/table/src/layout.rs'
G = 'plugins/image/src/lib.rs'
D = 'crates/docx/src/part.rs'
I = 'products/clm/import/src/lib.rs'
MUTANTS = [
 ('lines are black whatever is said', Y, "            color: crate::line_color(node),", "            color: Color::BLACK,"),
 ('a command about colour alone changes which lines are drawn', T, "    let only_color = color.is_some() && args.get(\"value\").is_none();", "    let only_color = false;"),
 ('the colour is said again though it is the same', T, "    if let Some(color) = color.filter(|color| at.table.attr(key(LINE_COLOR)) != color.as_ref()) {", "    if let Some(color) = color {"),
 ('a colour that is none is taken', T, "        Some(AttrValue::Int(color)) if u32::try_from(*color).is_ok() => Some(Some(AttrValue::Int(*color))),", "        Some(AttrValue::Int(color)) => Some(Some(AttrValue::Int(*color))),"),
 ('the files are not told the colour', T, "        line: Some(line_color(node)).filter(|color| *color != Color::BLACK),", "        line: None,"),
 ('Word is told black', D, 'grid.line.map_or_else(|| "000000".to_owned(), hex)', '"000000".to_owned()'),
 ('a locked table is made wider', T, "    // A table that keeps its sizes is not made wider or narrower.\n    let Some(at) = here(tx).filter(|at| !locked(&at.table)) else {", "    let Some(at) = here(tx) else {"),
 ('whoever asks is not told the table is locked', T, '            said = said.with("locked", AttrValue::Bool(true));\n', ""),
 ('a table locked again is locked again', T, "    let Some(at) = here(tx).filter(|at| locked(&at.table) != value.is_some()) else {", "    let Some(at) = here(tx) else {"),
 ('a kept picture is made larger', G, "    let Some((node, from, to)) = found.filter(|found| !kept(tx, *found)) else {", "    let Some((node, from, to)) = found else {"),
 ('a kept picture is moved', G, "    if kept(tx, (node, from, to)) {\n        return Ok(Applied::NotApplicable);\n    }\n", ""),
 ('whoever asks is not told the picture is kept', G, '                    said = said.with("locked", AttrValue::Bool(true));\n', ""),
 ('what comes over forgets the colour of its lines', I, "            self.set(grid, table::LINE_COLOR, AttrValue::Int(line))?;\n", ""),
 ('what comes over forgets its table was locked', I, "            self.set(grid, table::LOCKED, AttrValue::Bool(true))?;\n", ""),
 ('a page of a contract that is a PDF may be moved', I, "            (key(image::LOCKED), Some(AttrValue::Bool(true))),\n        ]);\n        let id0 = self.fresh(1)?;\n        let text = Arc::from(image::OBJECT.to_string());\n        self.apply(&Op::InsertText { id0, at: Anchor::Start(block)", "        ]);\n        let id0 = self.fresh(1)?;\n        let text = Arc::from(image::OBJECT.to_string());\n        self.apply(&Op::InsertText { id0, at: Anchor::Start(block)"),
]
