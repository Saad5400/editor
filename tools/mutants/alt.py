"""Bugs planted in the words that say what a picture shows."""
CMD = 'cargo test -q -p ed-docx -p ed-clm-import -p ed-product-clm --test file --test import --test pages picture'
I = 'plugins/image/src/lib.rs'
D = 'crates/docx/src/part.rs'
M = 'products/clm/import/src/lib.rs'
MUTANTS = [
 ('the words do not reach the page', I, "                Some(AttrValue::Str(said)) if !said.is_empty() => Some(Arc::clone(said)),\n                _ => None,\n            },\n        });", "                _ => None,\n            },\n        });"),
 ('the words are not told', I, '                    said = said.with("alt", AttrValue::Str(Arc::clone(alt)));\n', ''),
 ('a picture is put in without its words', I, "        .with(&[(key(ALT), alt)]);", "        .with(&[(key(ALT), None)]);"),
 ('words of any length', I, "said.len() <= LONGEST_ALT && !said.chars().any(char::is_control) => {", "!said.chars().any(char::is_control) => {"),
 ('words over several lines', I, "said.len() <= LONGEST_ALT && !said.chars().any(char::is_control) => {", "said.len() <= LONGEST_ALT => {"),
 ('an empty word is kept as words', I, "        Some(AttrValue::Str(said)) if said.is_empty() => Ok(None),\n", ''),
 ('more than the picture is described', I, "let (node, from, to) = tx.span().filter(|(_, from, to)| to.saturating_sub(*from) == 1)?;", "let (node, from, to) = tx.span()?;"),
 ('a letter is described', I, "    is_picture.then_some((node, from, to))", "    Some((node, from, to))"),
 ('the Word file keeps no words', D, 'object.said.as_ref().map_or_else(String::new, |said| format!(r#" descr="{}""#, safe(said)))', 'String::new()'),
 ('signs in the words are written as they are', D, 'format!(r#" descr="{}""#, safe(said))', 'format!(r#" descr="{}""#, said)'),
 ('the old words do not come over', M, "            (key(image::ALT), said.map(word)),\n", ''),
 ('old words over several lines come over', M, "!said.is_empty() && said.len() <= 1000 && !said.chars().any(char::is_control)", "!said.is_empty() && said.len() <= 1000"),
 ('old words come over with the room around them', M, 'attrs.get("alt").and_then(Value::as_str).map_or("", str::trim)', 'attrs.get("alt").and_then(Value::as_str).unwrap_or("")'),
]
