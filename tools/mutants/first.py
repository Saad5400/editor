"""Bugs planted in the head and the foot the first page has of its own."""
CMD = 'cargo test -q -p ed-docx -p ed-product-clm --test file --test pages -- the_first_page_has the_head_of_pages page'
D = 'plugins/document/src/lib.rs'
A = 'crates/api/src/prose.rs'
X = 'crates/docx/src/lib.rs'
MUTANTS = [
 ('the first page shows the head of the others', D, "    first_story(sheet.doc, head).or_else(|| every.filter(|node| !skips_first(node)))", "    every.filter(|node| !skips_first(node))"),
 ("every page shows the first page's head", D, "    if sheet.number != 1 {\n        return every;\n    }\n", ''),
 ('the first page shows a head that says it is left off', D, "    first_story(sheet.doc, head).or_else(|| every.filter(|node| !skips_first(node)))", "    first_story(sheet.doc, head).or(every)"),
 ('the room is that of the head of every page only', D, "        let all = [story(sheet.doc, head), first_story(sheet.doc, head)];", "        let all = [story(sheet.doc, head), None];"),
 ("the head of every page is found as the first page's", D, ".find(|child| child.is_live() && child.kind() == kind && first_only(child) == first)", ".find(|child| child.is_live() && child.kind() == kind)"),
 ('blocks made for the first page are for every page', D, "            if first {\n                tx.set_attr(made, attr_key(&Name::new(STORY_FIRST)), Some(AttrValue::Bool(true)))?;\n            }\n", ''),
 ('a second one is made for the first page', D, "            if story_of(tx.doc(), head, first).is_some() {\n                return Ok(Applied::NotApplicable);\n            }\n", ''),
 ('anything is taken as every page', D, '        Some(_) => Err(CommandError::BadArg(Arc::from("first"))),', '        Some(_) => Ok(false),'),
 ("prose tells the first page's head among the others", A, "            if ended.first_only {\n                end.first.get_or_insert_with(Vec::new).extend(pieces);\n            } else {", "            if false {\n                end.first.get_or_insert_with(Vec::new).extend(pieces);\n            } else {"),
 ("the first page's head is told as left off", D, "            let skip_first = !first_only && skips_first(&node);", "            let skip_first = first_only || skips_first(&node);"),
 ('the Word file has no part for the first page', X, '        if first_head {\n            out.push_str(r#"<w:headerReference w:type="first" r:id="rIdHeadFirst"/>"#);\n        } else if', '        if false {\n            out.push_str(r#"<w:headerReference w:type="first" r:id="rIdHeadFirst"/>"#);\n        } else if'),
 ("a first page with words of its own is no title's page", X, "let title_page = skips(&prose.head) || skips(&prose.foot) || first_head || first_foot;", "let title_page = skips(&prose.head) || skips(&prose.foot);"),
]
