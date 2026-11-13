"""Bugs planted in what a fourth reading found: where old floats land, typing rules at the key that ends a paragraph, the block a quote is found in, a removed block's place in a compare."""
CMD = ('cargo test -q -p ed-clm-import --test import && cargo test -q -p ed-product-clm --test pages a_marker_and_a_space'
       ' && cargo test -q -p ed-product-clm --test pages three_dashes && cargo test -q -p ed-bind-wasm --test session')
I = 'products/clm/import/src/lib.rs'
H = 'plugins/heading/src/lib.rs'
L = 'plugins/list/src/lib.rs'
R = 'plugins/rule/src/lib.rs'
C = 'plugins/comment/src/lib.rs'
MUTANTS = [
 ('a place in the gap is below its page', I, "    let down = (y - step * number as f64).min(page.1 - 1.0);", "    let down = y - step * number as f64;"),
 ('a said height of a page is passed over', I, "    (side(\"width\", usual.0), side(\"height\", usual.1))", "    usual"),
 ('a float set on the page before is not counted', I, "            Some((*block, held(across), held(y.saturating_sub(top)), *on != page))", "            Some((*block, held(across), held(y.saturating_sub(top)), false))"),
 ('a clause that may be left is floated from', I, "            let above = on_page().rfind(|(block, _, frame)| i64::from(frame.y.0) <= y && !may_go(block));", "            let above = on_page().rfind(|(_, _, frame)| i64::from(frame.y.0) <= y);"),
 ('a title is made where words follow its marks', H, "            if !alone {\n                return Ok(Applied::NotApplicable);\n            }\n            by_marker", "            let _ = alone;\n            by_marker"),
 ('a list is made where words follow its marker', L, "            if !alone {\n                return Ok(Applied::NotApplicable);\n            }\n            start_by_typing", "            let _ = alone;\n            start_by_typing"),
 ('three stars are a rule without a space', R, "                (from, to) == (3, 3) && matches!(text.as_str(), \"***\" | \"___\")", "                (from, to) == (3, 3) && matches!(text.as_str(), \"***\" | \"___\" | \"**_\")"),
 ('the words around a quote do not choose its block', C, "        held.iter().copied().find(beside).or_else(|| held.first().copied())", "        held.first().copied()"),
]
