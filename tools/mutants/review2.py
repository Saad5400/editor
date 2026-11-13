"""Bugs planted in what a second reading found: a font file's weights said backwards, a look with every suggestion answered, marks told where they are now, who wrote in a document, weights said by family, fields at the head of pages."""
CMD = ('cargo test -q -p ed-bind-wasm --test session && cargo test -q -p ed-bind-server --test rooms'
       ' && cargo test -q -p ed-clm-server a_font_file_of_many_weights && cargo test -q -p ed-clm-import a_field_in_the_text')
F = 'crates/text/src/font.rs'
W = 'bindings/wasm/src/lib.rs'
V = 'crates/engine/src/view.rs'
H = 'bindings/server/src/lib.rs'
S = 'products/clm/server/src/lib.rs'
I = 'products/clm/import/src/lib.rs'
MUTANTS = [
 ('weights said backwards are kept backwards', F, "        Some((one.min(other), whole(axis.default_value()), one.max(other)))", "        Some((one, whole(axis.default_value()), other))"),
 ('nothing is set right in the look', W, "        registry.normalise(&mut tx).map_err(|error| format!(\"{error:?}\"))?;\n", ""),
 ('a mark is told by its place among those shown', W, "        let which = |shown: usize| asked_as.and_then(|asked| asked.get(shown)).copied();", "        let which = |shown: usize| u32::try_from(shown).ok();"),
 ('every mark of the group is told', V, "                    && (from.offset..=to.offset).contains(&head.offset)\n", ""),
 ('a mark is told from the block\'s start', V, "                    && (from.offset..=to.offset).contains(&head.offset)", "                    && (0..=to.offset).contains(&head.offset)"),
 ('whoever sat is a writer', H, "        let writers = room.wrote.iter().map(|(actor, who)| (*actor, who.clone())).collect();", "        let writers = locked(&room.seated).iter().map(|(actor, (who, _))| (*actor, who.clone())).collect();"),
 ('work run for someone is nobody\'s writing', H, "            if done == Ok(true) {\n                room.wrote(actor, who);\n            }\n", ""),
 ('writing from the pages is nobody\'s', H, "            if let Some(who) = who {\n                room.wrote(actor, &who);\n            }\n", ""),
 ('a weight said for a family that is not here is passed over', S, "    if let Some((family, ..)) = said.iter().find(|(family, ..)| !of_many.contains(family)) {", "    if let Some((family, ..)) = said.iter().find(|_| false) {"),
 ('a family is told by its small letters alone', S, "            sound.then(|| (Fonts::key(family), plain, bold))", "            sound.then(|| (family.trim().to_lowercase(), plain, bold))"),
 ('a field at the head of pages floats from the text', I, "                \"variable\" if stood_over(child) && self.story.is_none() => {", "                \"variable\" if stood_over(child) => {"),
]
