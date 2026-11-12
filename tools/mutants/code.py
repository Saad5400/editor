"""Bugs planted in text made code."""
CMD = 'cargo test -q -p ed-product-clm -p ed-clm-import --test pages --test import -- text_made_code what_has_no_like_here'
M = 'plugins/marks/src/lib.rs'
P = 'plugins/paste/src/lib.rs'
N = 'products/clm/import/src/lib.rs'
MUTANTS = [
 ('code is in the family of the text around it', M, "        style.families.insert(0, Arc::from(CODE_FAMILY));\n", ''),
 ('code has nothing behind it', M, "        style.highlight = Some(ed_api::display::Color(CODE_BEHIND));\n", ''),
 ('the grey of code has the last word', M, "    if on(props, CODE) {\n        style.families.insert(0, Arc::from(CODE_FAMILY));\n        style.highlight = Some(ed_api::display::Color(CODE_BEHIND));\n    }\n", "    if on(props, CODE) {\n        style.families.insert(0, Arc::from(CODE_FAMILY));\n    }\n", ),
 ('code brought is plain', P, "        marks::CODE,\n", ''),
 ('code may be said with anything', M, "BOLD | ITALIC | UNDERLINE | STRIKE | CODE => matches!(value, AttrValue::Bool(true)),", "BOLD | ITALIC | UNDERLINE | STRIKE => matches!(value, AttrValue::Bool(true)),\n        CODE => true,"),
 ('code of the old editor is plain', N, '                "code" => put(marks::CODE, AttrValue::Bool(true)),\n', ''),
 ('a block of code of the old editor is plain', N, "self.inline(id, node.get(\"content\"), &base.text.clone().with(&[code]))?;", "let _ = code;\n                    self.inline(id, node.get(\"content\"), &base.text)?;"),
]
