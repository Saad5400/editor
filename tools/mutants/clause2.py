"""Bugs planted in a clause shown without its title and in what explains a clause."""
CMD = 'cargo test -q -p ed-product-clm --test pages a_clause -p ed-clm-import'
C = 'plugins/clause/src/lib.rs'
A = 'crates/api/src/tx.rs'
I = 'products/clm/import/src/lib.rs'
MUTANTS = [
 ('a hidden title is not found', C, "    ed_api::text_nodes_and(doc, &is_title)", "    ed_api::text_nodes(doc)"),
 ('everything hidden is found as text', A, "if !node.is_live() || (is_hidden(&node) && !also(&node)) {", "if !node.is_live() {"),
 ('hidden again is done again', C, "Some(*hide).filter(|hide| *hide != ed_api::is_hidden(&title))", "Some(*hide)"),
 ('a word for hidden is taken as no', C, '        Some(_) => return Err(CommandError::BadArg(Arc::from("hidden"))),', '        Some(_) => None,'),
 ('the caret stays in the hidden title', C, "        if hide && inside {\n            tx.place_caret(body, 0)?;\n        }\n", ''),
 ('a caret elsewhere is taken to the body', C, "        if hide && inside {", "        if hide {"),
 ('a clause that is only its title hides it', C, "let Some(body) = body.filter(|_| hide).map(|body| body.id()).or((!hide).then_some(title.id())) else {", "let Some(body) = body.map(|body| body.id()).or(Some(title.id())) else {"),
 ('the title is not shown again', C, "tx.set_attr(title.id(), key(ed_api::HIDDEN), hide.then_some(AttrValue::Bool(true)))?;", "tx.set_attr(title.id(), key(ed_api::HIDDEN), Some(AttrValue::Bool(true)))?;"),
 ('hidden is not told', C, '        if ed_api::is_hidden(title) {\n            said = said.with("hidden", AttrValue::Bool(true));\n        }\n', ''),
 ('made plain, the title stays hidden', C, "            tx.set_attr(block.id(), key(ed_api::HIDDEN), None)?;\n", ''),
 ('the explanation is not told', C, '("group", GROUP), ("variant", VARIANT), ("explanation", EXPLANATION)]', '("group", GROUP), ("variant", VARIANT)]'),
 ('an explanation of any length', C, '("explanation", EXPLANATION, LONGEST_EXPLANATION),', '("explanation", EXPLANATION, LONGEST_DATA),'),
 ('the old hidden title comes over shown', I, '            title.attrs.push((ed_api::HIDDEN, AttrValue::Bool(true)));\n', ''),
 ('every old title comes over hidden', I, 'if attrs.get("isTitleHidden").and_then(Value::as_bool) == Some(true) {', 'if attrs.get("isTitleHidden").and_then(Value::as_bool).is_some() {'),
]
