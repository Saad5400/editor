"""Bugs planted in the names blocks are known by, and in what an old block says for all its text."""
CMD = 'cargo test -q -p ed-product-clm -p ed-clm-import --test pages --test import'
P = 'plugins/paragraph/src/lib.rs'
I = 'products/clm/import/src/lib.rs'
MUTANTS = [
 ('any block answers to any name', P, 'matches!(node.attr(key(REF)), Some(AttrValue::Str(said)) if &**said == name)', 'matches!(node.attr(key(REF)), Some(AttrValue::Str(_)))'),
 ('the last block of a name is meant', P, '    ed_api::text_nodes(doc).into_iter().find(named)', '    ed_api::text_nodes(doc).into_iter().rfind(named)'),
 ('both halves of a block keep its name', P, '        r.stays_at_split(&Name::new(REF));\n', ''),
 ('an empty name is a name', P, 'if !name.is_empty() && name.len() <= 128 && !name.chars().any(char::is_control) =>', 'if name.len() <= 128 && !name.chars().any(char::is_control) =>'),
 ('a name may be of any length', P, 'if !name.is_empty() && name.len() <= 128 && !name.chars().any(char::is_control) =>', 'if !name.is_empty() && !name.chars().any(char::is_control) =>'),
 ('a name may hold a control character', P, 'if !name.is_empty() && name.len() <= 128 && !name.chars().any(char::is_control) =>', 'if !name.is_empty() && name.len() <= 128 =>'),
 ('a name said again is a change', P, '            if known == value {\n                return Ok(Applied::NotApplicable);\n            }\n', ''),
 ('two blocks may share a name', P, '                && find(tx.doc(), name).is_some()', '                && false'),
 ('a name is not kept', P, '            tx.set_attr(block, key(REF), value)?;\n', ''),
 ('the height of lines is lost', I, '                setting.attrs.push((paragraph::LINE_PERCENT, AttrValue::Int(percent)));\n', ''),
 ('the height a font asks for is said', I, '            if percent != 100 {\n                setting.attrs.push', '            if true {\n                setting.attrs.push'),
 ('a height of lines out of range is kept', I, '.filter(|percent| (25.0..=1000.0).contains(percent))', ''),
 ('the height of lines is taken as a percent already', I, 'lines.map(|lines| (lines * 100.0).round())', 'lines.map(f64::round)'),
 ('the size a block says is lost', I, '            look.push((prop_key(&Name::new(marks::SIZE), true), Some(length(size))));\n', ''),
 ('the font a block says is lost', I, '            look.push((prop_key(&Name::new(marks::FONT), true), Some(word(&family))));\n', ''),
 ('an empty font is a font', I, '        if let Some(family) = family.filter(|family| !family.is_empty()) {\n            look.push', '        if let Some(family) = family {\n            look.push'),
 ('a block keeps every font it lists', I, "let family = text(\"fontFamily\").and_then(|families| families.split(',').next());\n        let family = family.map(|family| family.trim().trim_matches(['\"', '\\'']).to_lowercase());\n        if let Some(family) = family.filter(|family| !family.is_empty()) {\n            look.push", "let family = text(\"fontFamily\");\n        let family = family.map(|family| family.trim().trim_matches(['\"', '\\'']).to_lowercase());\n        if let Some(family) = family.filter(|family| !family.is_empty()) {\n            look.push"),
 ('what a block says for its text is not used', I, '(shown, self.look(child.get("marks"), base))', '(shown, self.look(child.get("marks"), &Props::default()))'),
 ('what a stretch says gives way to its block', I, '        base.with(&changes)\n    }', '        Props::default().with(&changes).with(&base.iter().map(|(key, value)| (key, Some(value.clone()))).collect::<Vec<_>>())\n    }'),
 ('the name of an old block is lost', I, '            setting.attrs.push((paragraph::REF, word(said)));\n', ''),
 ('a name met twice is given twice', I, '        if fits && self.names.insert(said.to_owned()) {', '        if fits {'),
 ('an overlong name is kept', I, 'let fits = !said.is_empty() && said.len() <= 128 && !said.chars().any(char::is_control);', 'let fits = !said.is_empty() && !said.chars().any(char::is_control);'),
]
