"""Bugs planted in rows of a table that stay on one page."""
CMD = 'cargo test -q -p ed-product-clm -p ed-docx -p ed-clm-import --test pages --test file --test import -- a_table_that_says_so a_table_whose_rows_stay_whole a_table_brought_says tables the_rows_at_a_table'
T = 'plugins/table/src/lib.rs'
Y = 'plugins/table/src/layout.rs'
D = 'crates/docx/src/part.rs'
P = 'plugins/paste/src/lib.rs'
I = 'products/clm/import/src/lib.rs'
MUTANTS = [
 ('no table keeps its rows whole', Y, "        } else if self.whole && self.down(r, 1) > room && together <= full {", "        } else if false && self.down(r, 1) > room && together <= full {"),
 ('every table keeps its rows whole', Y, "        } else if self.whole && self.down(r, 1) > room && together <= full {", "        } else if self.down(r, 1) > room && together <= full {"),
 ('a row no page holds starts the next page too', Y, "        } else if self.whole && self.down(r, 1) > room && together <= full {", "        } else if self.whole && self.down(r, 1) > room {"),
 ('the layout does not read the setting', Y, "            whole: crate::whole_of(node),", "            whole: false,"),
 ('false is said as true', T, "        None | Some(AttrValue::Null | AttrValue::Bool(false)) => None,", "        None | Some(AttrValue::Null) => None,\n        Some(AttrValue::Bool(false)) => Some(AttrValue::Bool(true)),"),
 ('any value is taken', T, "        Some(AttrValue::Bool(true)) => Some(AttrValue::Bool(true)),\n        Some(_) => return Err(CommandError::BadArg(Arc::from(\"value\"))),\n    };\n    let Some(at) = here(tx).filter(|at| whole_of", "        Some(_) => Some(AttrValue::Bool(true)),\n    };\n    let Some(at) = here(tx).filter(|at| whole_of"),
 ('said again it is done again', T, "    let Some(at) = here(tx).filter(|at| whole_of(&at.table) != value.is_some()) else {", "    let Some(at) = here(tx) else {"),
 ('the files are not told', T, "        whole: whole_of(node),", "        whole: false,"),
 ('Word is not told', D, 'let mut about = String::from(if grid.whole { "<w:cantSplit/>" } else { "" });', 'let mut about = String::new();'),
 ('Word is always told', D, 'let mut about = String::from(if grid.whole { "<w:cantSplit/>" } else { "" });', 'let mut about = String::from("<w:cantSplit/>");'),
 ('what is pasted does not say it', P, "        tx.run(table::SET_ROWS_WHOLE, &Args::new().with(\"value\", AttrValue::Bool(true)))?;\n", ""),
 ('what is pasted may say anything', P, "                Some(_) => return Err(CommandError::BadArg(Arc::from(name))),\n            };\n            found.push(Block::Table", "                Some(_) => true,\n            };\n            found.push(Block::Table"),
 ('what comes over does not say it', I, "        self.set(grid, table::ROWS_WHOLE, AttrValue::Bool(true))?;\n", ""),
]
