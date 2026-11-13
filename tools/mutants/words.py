"""Bugs planted in two documents read against each other by their words, in a PDF contract's pages each at its own size, and in quotes found over fields."""
CMD = ('cargo test -q -p ed-bind-wasm --test session && cargo test -q -p ed-clm-server --test print a_contract_that_is_a_pdf'
       ' && cargo test -q -p ed-clm-import --test import')
W = 'bindings/wasm/src/lib.rs'
S = 'products/clm/server/src/lib.rs'
C = 'plugins/comment/src/lib.rs'
I = 'products/clm/import/src/lib.rs'
MUTANTS = [
 ('documents that share nothing are read by their ids', W, "        if unrelated(&now, &old) {", "        if false {"),
 ('every pair of documents is read by words', W, "    !blocks.is_empty() && ed_api::text_nodes(now).iter().all(|block| old.node(*block).is_none())", "    !blocks.is_empty()"),
 ('blocks with other words are read word by word', W, "    kept > 0 && kept.saturating_mul(2) >= words(&gone).min(words(&come))", "    true"),
 ('what came is told before what went', W, "                        if !out.is_empty() && tx.insert_text(block, at, &out, TextProps::Inherit).is_ok() {\n                            let end = at.saturating_add(units(&out));\n                            lay(&tx, block, at, end, \"deleted\", &out);\n                            at = end;\n                        }\n", ""),
 ('a word both have is counted twice', W, "                        at = at.saturating_add(come.get(to_c).map_or(0, |piece| units(piece)));", "                        at = at.saturating_add(come.get(to_c).map_or(0, |piece| units(piece)).saturating_mul(2));"),
 ('a block only the earlier one had is left out', W, "                        .and_then(|(text, kind)| Some((text, tx.insert_node(kind, pos).ok()?)));", "                        .and_then(|(text, kind)| Some((text, tx.insert_node(kind, pos).ok()?)))\n                        .filter(|_| false);"),
 ('every page is as large as the sheet', S, "            if let Some((from, by, as_large)) = own_size(list, &own) {", "            if let Some((from, by, as_large)) = own_size(list, &own).filter(|_| false) {"),
 ('a page turned a quarter keeps its sides', I, "        Some(if (turned - 90.0).abs() < 1.0 { (tall, wide) } else { (wide, tall) })", "        Some((wide, tall))"),
 ('the cover is counted among the pages of the file', S, "        for (list, size) in lists.iter_mut().zip(&mut sizes).skip(covered) {", "        for (list, size) in lists.iter_mut().zip(&mut sizes) {"),
 ('a quote is not looked for over fields', C, "    if stands.is_empty() {\n        let (words, stood) = plain(text);", "    if false {\n        let (words, stood) = plain(text);"),
 ('the words around a quote count for nothing', C, "            shared(head.trim_end(), before, true).saturating_add(shared(tail.trim_start(), after, false));", "            0_usize;"),
 ('two imports of other words share their ids', I, "        counter: first_counter(json),", "        counter: 2,"),
]
