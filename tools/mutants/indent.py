"""Bugs planted in the tab key that pushes a block in and out."""
CMD = 'cargo test -q -p ed-product-clm --test pages -- the_tab_key the_set_of_plugins'
P = 'products/clm/src/lib.rs'
MUTANTS = [
 ('inside a line the key pushes the block in', P, "        if by > 0 && !several && (at != 0 || spans.iter().any(|(_, from, to)| to > from)) {\n            return Ok(Applied::NotApplicable);\n        }\n", ''),
 ("with several blocks picked only the caret's goes", P, "        let blocks = if several { tx.blocks() } else { vec![node] };", "        let blocks = vec![node];"),
 ('a block goes in further than seven steps', P, "let next = steps.saturating_add(by).clamp(0, DEEPEST).saturating_mul(step);", "let next = steps.saturating_add(by).max(0).saturating_mul(step);"),
 ('a block goes out past the edge', P, "let next = steps.saturating_add(by).clamp(0, DEEPEST).saturating_mul(step);", "let next = steps.saturating_add(by).min(DEEPEST).saturating_mul(step);"),
 ('at the edge the setting stays as nought', P, "Some(next).filter(|next| *next > 0).map(AttrValue::Int)", "Some(next).map(AttrValue::Int)"),
 ('at its deepest a block takes a tab at its start', P, "        Ok(if moved || by > 0 { Applied::Yes } else { Applied::NotApplicable })", "        Ok(if moved { Applied::Yes } else { Applied::NotApplicable })"),
 ('a block set in by hand goes a whole step further', P, "            let steps = if by > 0 {\n                now.div_euclid(step)\n            } else {", "            let steps = if by > 10 {\n                now.div_euclid(step)\n            } else {"),
 ('shift with the key pushes in', P, "            r.before(&Name::new(editing::BACK_TAB), |tx, _| shift(tx, -1));", "            r.before(&Name::new(editing::BACK_TAB), |tx, _| shift(tx, 1));"),
 ("the plugin is not among the product's", P, "        paste::plugin(),\n        indent::plugin(),", "        paste::plugin(),"),
]
