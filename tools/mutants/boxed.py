"""Bugs planted in a field's words that go on over lines in its box, and in the server's backdrop and cover."""
CMD = 'cargo test -q -p ed-product-clm -p ed-clm-server --test pages --test print -- a_field_too_long a_field_is a_picture_behind a_contract_is_handed fields_'
B = 'crates/inline/src/block.rs'
P = 'crates/inline/src/para.rs'
S = 'products/clm/server/src/lib.rs'
MUTANTS = [
 ('a long value stays on one line', B, "        if wide <= room {\n            return (line, wide);\n        }", "        if true {\n            return (line, wide);\n        }"),
 ('a box is as tall as its first line', B, "                    .rows\n                    .last()\n                    .filter(|_| !text.is_empty())", "                    .rows\n                    .first()\n                    .filter(|_| !text.is_empty())"),
 ('only the first line of a box is drawn', P, "                for row in &text.rows {", "                for row in text.rows.iter().take(1) {"),
 ('the lines of a box are drawn on one another', P, "                        rect.y.plus(down).plus(row.top).plus(row.baseline),", "                        rect.y.plus(down).plus(row.baseline),"),
 ('the picture behind the pages is left out', S, "            list.items.insert(0, behind.clone());\n", ""),
 ('a picture not sent along is left out in silence', S, "        if !has(src) {\n            return Err(format!(\"the picture {src} was not sent along\"));\n        }\n", ""),
 ('the cover is no page', S, "        lists.insert(0, ed_api::display::List { items: vec![whole(src)?], texts: Vec::new() });\n", "        let _ = whole(src)?;\n"),
 ('the words alone are HTML', S, "        FileKind::Text => Some(ed_html::plain(&registry.prose(doc, a4()).body).into_bytes()),", "        FileKind::Text => Some(ed_html::write(&registry.prose(doc, a4()).body).into_bytes()),"),
 ('a reader is sent what makes a field a field again', S, "        FileKind::Html => Some(ed_html::read(&registry.prose(doc, a4()).body).into_bytes()),", "        FileKind::Html => Some(ed_html::write(&registry.prose(doc, a4()).body).into_bytes()),"),
 ('a box has as many lines as its words need', B, "        if broken.rows.len() > BOX_LINES {", "        if broken.rows.len() > 100_000 {"),
 ('words that are cut end without the sign of a cut', B, "                cut.push(CUT);\n                let tried = set(&cut);\n                if tried.rows.len() <= BOX_LINES {", "                let tried = set(&cut);\n                if tried.rows.len() <= BOX_LINES {"),
 ('words are cut a line too late', B, "                if tried.rows.len() <= BOX_LINES {", "                if tried.rows.len() <= BOX_LINES + 1 {"),
]
