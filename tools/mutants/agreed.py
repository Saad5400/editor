"""Bugs planted in leaving the clauses that were left out of the file to sign."""
CMD = 'cargo test -q -p ed-clm-server'
S = 'products/clm/server/src/lib.rs'
MUTANTS = [
 ('the file to sign has the clauses that were left', S, "            agreed = without_left(doc, registry);\n            &agreed", "            agreed = doc.clone();\n            &agreed"),
 ('every file is without them', S, "        let doc = if wanted.clean {\n            agreed = without_left(doc, registry);", "        let doc = if true {\n            agreed = without_left(doc, registry);"),
 ('a clause not answered yet is left out', S, 'said("optional") && told.said.get("accepted") == Some(&AttrValue::Bool(false))', 'said("optional") && told.said.get("accepted") != Some(&AttrValue::Bool(true))'),
 ('a clause that may not be left is left out', S, 'said("optional") && told.said.get("accepted") == Some(&AttrValue::Bool(false))', 'told.said.get("accepted") == Some(&AttrValue::Bool(false))'),
 ('a clause that was taken is left out', S, 'said("optional") && told.said.get("accepted") == Some(&AttrValue::Bool(false))', 'said("optional")'),
 ('only the first left clause goes', S, "    for id in left {", "    for id in left.into_iter().take(0) {"),
]
