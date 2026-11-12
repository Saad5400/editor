"""Bugs planted in saved versions for the application."""
CMD = 'cargo test -q -p ed-bind-server --test rooms'
H = 'bindings/server/src/lib.rs'
A = 'bindings/server/src/api.rs'
MUTANTS = [
 ('versions are listed without a pass', H, '        self.admitted(doc, pass).map_err(Refusal::Door)?;\n        let room = self.room(doc).map_err(Refusal::Room)?;\n        let room = locked(&room);\n        let saved = |version', '        let room = self.room(doc).map_err(Refusal::Room)?;\n        let room = locked(&room);\n        let saved = |version'),
 ('a version is saved without a pass', H, '        self.admitted(doc, pass).map_err(Refusal::Door)?;\n        if name.is_some_and(', '        if name.is_some_and('),
 ('a name of nothing names a version', H, 'name.is_some_and(|name| name.is_empty() || name.len() > 256 || name.chars().any(char::is_control))', 'name.is_some_and(|name| name.len() > 256 || name.chars().any(char::is_control))'),
 ('a name of any length names a version', H, 'name.is_some_and(|name| name.is_empty() || name.len() > 256 || name.chars().any(char::is_control))', 'name.is_some_and(|name| name.is_empty() || name.chars().any(char::is_control))'),
 ('a name of two lines names a version', H, 'name.is_some_and(|name| name.is_empty() || name.len() > 256 || name.chars().any(char::is_control))', 'name.is_some_and(|name| name.is_empty() || name.len() > 256)'),
 ('a version is saved at no time', H, '        let time = self.door.as_ref().map_or(0, |door| (door.now)());', '        let time = 0;'),
 ('a version saved is told without its name', H, 'Saved { seq: version.seq, name: name.map(str::to_owned), time: version.time }', 'Saved { seq: version.seq, name: None, time: version.time }'),
 ('the names of versions are not listed', H, '            name: version.name.as_ref().map(ToString::to_string),', '            name: None,'),
 ('going back needs no pass', H, '        self.admitted(doc, pass).map_err(Refusal::Door)?;\n        let old = self.version(doc, seq)?;', '        let old = self.version(doc, seq)?;'),
 ('going back to where the document is says it changed', H, '                if ops.is_empty() {\n                    return Ok(false);\n                }\n', ''),
 ('a version that is not there is an empty document', H, '        found.ok_or_else(|| Refusal::Room("no such version".to_owned()))', '        Ok(found.unwrap_or_else(|| self.blank.clone()))'),
 ('the file of a version is of the document now', H, '        let state = if let Some(seq) = version {\n            self.version(doc, seq)?\n        } else {', '        let state = if let Some(_) = version.filter(|_| false) {\n            self.blank.clone()\n        } else {'),
 ('any question after the path is taken', A, '            None if query.is_empty() => None,', '            None => None,'),
 ('a version that is no number is the document now', A, '''            _ => return (400, Answer::Said(json!({ "error": "a version is asked for by its number" }))),''', '''            _ => None,'''),
 ('versions are saved by asking for them', A, '        (["", "v1", "docs", doc, "versions"], "POST") => {', '        (["", "v1", "docs", doc, "versions"], "PATCH") => {'),
 ('going back without a number goes to the first commit', A, '            None => (400, json!({ "error": "a version is restored by its number" })),', '            None => kept(hub.restore(doc, &asked.pass, 0).map(|changed| json!({ "changed": changed }))),'),
 ('the time of a version is not told', A, 'json!({ "seq": saved.seq, "name": saved.name, "time": saved.time })', 'json!({ "seq": saved.seq, "name": saved.name, "time": 0 })'),
]
