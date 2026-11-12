"""Bugs planted in making a document a PDF file on the server."""
CMD = 'cargo test -q -p ed-bind-server -p ed-clm-server --test rooms --test print'
H = 'bindings/server/src/lib.rs'
A = 'bindings/server/src/api.rs'
P = 'products/clm/server/src/lib.rs'
MUTANTS = [
 ('a file is handed over without a pass', H, '        self.admitted(doc, pass).map_err(Refusal::Door)?;\n        let Some(printer) = &self.printer else {', '        let Some(printer) = &self.printer else {'),
 ('a name that is no document\'s is printed', H, '''        if !named(doc) {\n            return Err(Refusal::Room("a document's name is letters, digits, - and _".to_owned()));\n        }\n        self.admitted(doc, pass).map_err(Refusal::Door)?;\n        let Some(printer)''', '''        self.admitted(doc, pass).map_err(Refusal::Door)?;\n        let Some(printer)'''),
 ('the printer is handed an empty document', H, '        let state = locked(&room).sequencer.state().clone();\n        printer(&state, &self.registry)', '        let state = self.blank.clone();\n        printer(&state, &self.registry)'),
 ('the printer given is not kept', H, '        self.printer = Some(printer);\n', ''),
 ('a file is asked for by any method', A, 'if let (["", "v1", "docs", doc, "pdf"], "GET") = (parts.as_slice(), asked.method.as_str()) {', 'if let (["", "v1", "docs", doc, "pdf"], _) = (parts.as_slice(), asked.method.as_str()) {'),
 ('a server with no printer answers an empty file', A, '            Ok(None) => (404, Answer::Said(json!({ "error": "this server makes no files to print" }))),', '            Ok(None) => (200, Answer::File(Vec::new())),'),
 ('no pass for a file is a file that cannot be made', A, '            Err(Refusal::Door(reason)) => (401, Answer::Said(json!({ "error": reason }))),\n            Err(Refusal::Room(reason)) => (422', '            Err(Refusal::Door(reason)) => (422, Answer::Said(json!({ "error": reason }))),\n            Err(Refusal::Room(reason)) => (422'),
 ('a file is said to be JSON', A, '        Answer::File(file) => ("application/pdf", file),', '        Answer::File(file) => ("application/json", file),'),
 ('a file with another ending is a font', P, 'if !["ttf", "otf"].contains(&kind.to_lowercase().as_str()) {\n        return None;\n    }\n', ''),
 ('a font\'s ending must be small letters', P, 'if !["ttf", "otf"].contains(&kind.to_lowercase().as_str()) {', 'if !["ttf", "otf"].contains(&kind) {'),
 ('a family keeps its capital letters', P, "let mut parts = stem.split('-').map(str::to_lowercase);", "let mut parts = stem.split('-').map(str::to_owned);"),
 ('a file with no family is a font', P, '.filter(|family| !family.is_empty())?;', '?;'),
 ('bold is italic', P, '            "bold" => bold = true,', '            "bold" => italic = true,'),
 ('italic is not read', P, '            "italic" => italic = true,', '            "italic" => {}'),
 ('any word after the family is passed over', P, '            _ => return None,\n        }\n    }\n    Some((family, bold, italic))', '            _ => {}\n        }\n    }\n    Some((family, bold, italic))'),
 ('a directory without fonts makes a printer', P, '    if families.is_empty() {\n        return Err(format!("no fonts in {}", dir.display()));\n    }\n', ''),
 ('a file that is no font is passed over', P, '.ok_or_else(|| format!("{} is no font", path.display()))?;', '.unwrap_or_else(|| unreachable!());'),
 ('a document that cannot be laid out is printed', P, '        if !pages.run(usize::MAX) || pages.gave_up() {', '        if false {'),
]
