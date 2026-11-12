"""Bugs planted in the numbers of titles."""
CMD = 'cargo test -q -p ed-product-clm --test pages title'
H = 'plugins/heading/src/lib.rs'
MUTANTS = [
 ('every title is numbered', H, "        let level = level(node).filter(|_| numbered(node))?;\n        let (upto", "        let level = level(node)?;\n        let (upto"),
 ('a level does not start again under the next title above', H, "        below.fill(0);\n", ''),
 ('a level never counted is written as nought', H, "for count in upto.iter().filter(|count| **count > 0) {", "for count in upto.iter() {"),
 ('only the title\\'s own count is written', H, "for count in upto.iter().filter(|count| **count > 0) {", "for count in upto.iter().skip(level.saturating_sub(1)).filter(|count| **count > 0) {"),
 ('a number has no room', H, "                style.indent_start = style.indent_start.plus(room);\n", ''),
 ('every level has the first level\\'s room', H, "let room = NUMBER_ROOM.plus(Au(NUMBER_STEP.0.saturating_mul(steps)));", "let room = NUMBER_ROOM;"),
 ('a title without a number has room for one', H, "if let Some(level) = level(node).filter(|_| numbered(node)) {\n                let steps", "if let Some(level) = level(node) {\n                let steps"),
 ('a paragraph keeps a title\\'s number', H, "                if level.is_none() {\n                    tx.set_attr(*block, attr_key(&Name::new(NUMBERED)), None)?;\n                }\n", ''),
 ('what is so already is done again', H, "found.kind() == heading && numbered(&found) != on", "found.kind() == heading"),
 ('a paragraph is numbered', H, "found.kind() == heading && numbered(&found) != on", "numbered(&found) != on"),
 ('no takes the number as yes does', H, "on.then_some(AttrValue::Bool(true)))?;", "Some(AttrValue::Bool(true)))?;"),
 ('anything is taken as no', H, '                _ => return Err(CommandError::BadArg(Arc::from("value"))),', '                _ => false,'),
 ('a title without words is in the outline', 'crates/api/src/prose.rs', "            if text.trim().is_empty() {\n                continue;\n            }\n            let word", "            let word"),
 ('the outline tells no numbers', 'crates/api/src/prose.rs', '                said = said.with("number", word(number));\n', ''),
 ('the outline is about no place', 'crates/api/src/prose.rs', "found.push(crate::Told { said, at: Some((id, 0)), of: None });", "found.push(crate::Told { said, at: None, of: None });"),
 ('any question is answered with the outline', 'crates/api/src/registry.rs', "(*name == Name::new(crate::TITLES)).then(|| self.titles(doc))", "Some(self.titles(doc))"),
]
