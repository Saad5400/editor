"""Bugs planted in how tall lines are, the room around blocks and tables, and what the import says of them."""
CMD = 'cargo test -q -p ed-product-clm -p ed-clm-import --test pages --test import -- line_height_and_spacing a_table_says_the_room blocks_stand what_a_block_says tables_and_pictures'
I = 'crates/inline/src/para.rs'
L = 'crates/text/src/line.rs'
F = 'crates/layout/src/flow.rs'
P = 'plugins/paragraph/src/lib.rs'
T = 'plugins/table/src/lib.rs'
TL = 'plugins/table/src/layout.rs'
N = 'products/clm/import/src/lib.rs'
MUTANTS = [
 ('a share of the size is taken for hundredths', I, "saturating_mul(i64::from(thousandths)).div_euclid(1000);\n                Au(i32::try_from(asked)", "saturating_mul(i64::from(thousandths)).div_euclid(100);\n                Au(i32::try_from(asked)"),
 ('the least height of a line is not kept', I, "let height = height.max(LEAST).max(self.style.least);", "let height = height.max(LEAST);"),
 ('larger text on a line does not make it taller', L, "                size = size.max(item.size);\n", ''),
 ('the first block stands at the top whatever it asks', F, "            None if leads => rules.space_before,\n", ''),
 ('a share of the size is not read from the block', P, "        style.leading = Leading::OfSize(u32::try_from(share).unwrap_or(1000));\n", ''),
 ('the least height is not read from the block', P, "        style.least = least;\n", ''),
 ('a block does not say the size of its text', P, "            if let Some(size) = text_size(node) {\n                style.size = size;\n            }\n", ''),
 ('saying a share of the size leaves the other ways', P, "        if least.is_none() || !said.is_empty() {", "        if false {"),
 ('saying the least takes the way lines are counted away', P, "        if least.is_none() || !said.is_empty() {", "        if true {"),
 ('two ways said at once are taken', P, "        [(arg, ..), ..] => return Err(CommandError::BadArg(Arc::from(*arg))),", "        [first, ..] => Some((first.1, AttrValue::Int(1000))),"),
 ('a table has the usual room in its cells whatever it says', T, "    length_of(node, PAD_DOWN).unwrap_or(layout::PAD_V)", "    layout::PAD_V"),
 ('a table has the usual room above it whatever it says', TL, "            space_before: said(crate::SPACE_BEFORE),", "            space_before: self.space,"),
 ('a table has the usual room under it whatever it says', TL, "            space_after: said(crate::SPACE_AFTER),", "            space_after: self.space,"),
 ('the prose of a table says the usual room', T, "        pad_down: pad_of(node),", "        pad_down: layout::PAD_V,"),
 ('a room that is none is taken', T, "            Some(AttrValue::Int(length)) if (0..=MOST_ROOM).contains(length) => {\n                changes.push((attr, Some(AttrValue::Int(*length))));", "            Some(AttrValue::Int(length)) => {\n                changes.push((attr, Some(AttrValue::Int(*length))));"),
 ('what comes over has no room between its blocks', N, "            if let Some(before) = before {\n                self.gap = Some(before.above(own));", "            if let Some(before) = before {\n                self.gap = Some(0.0 * before.above(own));"),
 ('two rooms are added, not the larger taken', N, "let fallen = if self.tight { self.bottom } else { self.bottom.max(next.top) };", "let fallen = if self.tight { self.bottom } else { self.bottom + next.top };"),
 ('what follows a title asks for its own room', N, "let fallen = if self.tight { self.bottom } else { self.bottom.max(next.top) };", "let fallen = self.bottom.max(next.top);"),
 ('a clause has no frame of its own', N, '        "clause" => Margins { top: 0.0, bottom: 12.0, tight: false, lead: 12.0, trail: 33.0 },', '        "clause" => plain(16.0, 16.0, false),'),
 ('a title that came over is bold', N, "    let look = [(prop_key(&Name::new(marks::BOLD), true), Some(AttrValue::Bool(false)))];\n    setting.text = setting.text.with(&look);", "    let _ = marks::BOLD;"),
 ('a title that came over has the lines of a paragraph', N, "        setting.attrs.retain(|(name, _)| *name != paragraph::LINE_OF_SIZE);\n        setting.attrs.push((paragraph::LINE_OF_SIZE, AttrValue::Int(share)));\n    }\n    if setting.strut", "    }\n    if setting.strut"),
 ('a title that came over is as large as a paragraph', N, "    if setting.strut.is_some() {\n        setting.strut = Some(size);\n    }", ""),
 ('text in a cell that came over is as large as on the page', N, "                let mut setting = Setting::in_cell();", "                let mut setting = Setting::of_page();"),
 ('a table that came over has the usual room in its cells', N, "        self.set(grid, table::PAD_DOWN, AttrValue::Int(units(11.0)))?;\n", ''),
 ('the body of a clause stands right under its title', N, "        self.gap = Some(16.0);\n        let mut titles", "        let mut titles"),
 ('the items of a list stand right under one another', N, "                if !(first_item && first_block) {\n                    self.gap = Some(16.0);\n                }\n", ''),
 ('a line height the old block said is a share of the font', N, "            setting.attrs.push((paragraph::LINE_OF_SIZE, AttrValue::Int(share)));\n        }\n        // The size and the font", "            setting.attrs.push((paragraph::LINE_PERCENT, AttrValue::Int(share / 10)));\n        }\n        // The size and the font"),
]
