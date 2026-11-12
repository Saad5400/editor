"""Bugs planted in a table that starts at the other side than its page."""
CMD = 'cargo test -q -p ed-product-clm -p ed-clm-import --test pages --test import -- a_table_may_start the_side_the_pages cells_of_a_row a_part_of_a_table'
Y = 'plugins/table/src/layout.rs'
T = 'plugins/table/src/lib.rs'
A = 'crates/api/src/prose.rs'
I = 'products/clm/import/src/lib.rs'
MUTANTS = [
 ('no table is turned', Y, "            flipped: crate::flipped(node),", "            flipped: false,"),
 ('every table is turned', Y, "            flipped: crate::flipped(node),", "            flipped: true,"),
 ('a turned cell stands a column too far', Y, "self.offset(self.widths.len()).minus(self.offset(c.saturating_add(span)))", "self.offset(self.widths.len()).minus(self.offset(c.saturating_add(1)))"),
 ('a whole cell is not turned', Y, "        let x = table.start(slot.col, slot.cols);", "        let x = table.offset(slot.col);"),
 ('the lines down are not put in order', Y, "        edges.sort_unstable();\n", ""),
 ('the lines across are not joined', Y, "        stretches.sort_unstable();\n", ""),
 ('any word turns a table', T, "Some(AttrValue::Str(side)) if &**side == OTHER => Some(AttrValue::Str(Arc::clone(side))),\n        Some(_) => return Err(CommandError::BadArg(Arc::from(\"value\"))),\n    };\n    let Some(at) = here(tx).filter(|at| flipped", "Some(AttrValue::Str(side)) => Some(AttrValue::Str(Arc::clone(side))),\n        Some(_) => return Err(CommandError::BadArg(Arc::from(\"value\"))),\n    };\n    let Some(at) = here(tx).filter(|at| flipped"),
 ('said again it is done again', T, "    let Some(at) = here(tx).filter(|at| flipped(&at.table) != value.is_some()) else {", "    let Some(at) = here(tx) else {"),
 ('the files are not told', T, "        rtl: flipped(node),", "        rtl: false,"),
 ('whoever asks is not told', T, "            said = said.with(\"side\", AttrValue::Str(Arc::from(OTHER)));\n", ""),
 ('the files read a turned table as its page', A, "let grid = Grid { rtl: self.rtl != grid.rtl, ..grid };", "let grid = Grid { rtl: self.rtl, ..grid };"),
 ('what comes over does not say its side', I, "            self.set(grid, table::SIDE, word(table::OTHER))?;\n", ""),
 ('every table that comes over is turned', I, "        if other {\n            self.set(grid, table::SIDE", "        if true {\n            self.set(grid, table::SIDE"),
]
