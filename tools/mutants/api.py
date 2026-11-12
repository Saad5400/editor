"""Bugs planted in the application's own way in."""
CMD = 'cargo test -q -p ed-bind-server --test rooms'
H = 'bindings/server/src/lib.rs'
A = 'bindings/server/src/api.rs'
MUTANTS = [
 ('asking needs no pass', H, '        self.admitted(doc, pass).map_err(Refusal::Door)?;\n        let room = self.room(doc).map_err(Refusal::Room)?;\n        let room = locked(&room);', '        let room = self.room(doc).map_err(Refusal::Room)?;\n        let room = locked(&room);'),
 ('running needs no pass', H, '        let admitted = self.admitted(doc, pass).map_err(Refusal::Door)?;\n        let room = self.room(doc).map_err(Refusal::Room)?;\n        let mut room = locked(&room);\n        let actor', '        let admitted: Option<(String, String)> = None;\n        let room = self.room(doc).map_err(Refusal::Room)?;\n        let mut room = locked(&room);\n        let actor'),
 ('a command is run in no seat', H, '        if let Some((who, seat)) = &admitted {\n            room.seat(actor, who, Some(seat)).map_err(Refusal::Room)?;\n        }\n        let done', '        let done'),
 ('the actor of a command stays seated', H, '        if let Some((who, _)) = &admitted {\n            room.seat(actor, who, None).map_err(Refusal::Room)?;\n        }\n', ''),
 ('a command is run under no policy', H, "            Some(door) => Arc::new(Gate { allows: door.allows, seated: Arc::clone(&room.seated) }),\n            None => Arc::new(AllowAll),\n        };\n        let state", "            Some(_) | None => Arc::new(AllowAll),\n        };\n        let state"),
 ('a command with nothing to do is said to change', H, '            Ran::NotApplicable | Ran::Selected => return Ok(false),', '            Ran::NotApplicable | Ran::Selected => return Ok(true),'),
 ('what a command changes is handed to nobody', H, '        for peer in room.peers.values() {\n            let _ = peer.sender.send(out.0.clone());\n        }\n        Ok(true)', '        Ok(true)'),
 ('a name that is no document\'s is asked about', H, '''        if !named(doc) {\n            return Err(Refusal::Room("a document's name is letters, digits, - and _".to_owned()));\n        }\n        self.admitted(doc, pass).map_err(Refusal::Door)?;''', '''        self.admitted(doc, pass).map_err(Refusal::Door)?;'''),
 ('a refusal at the door is a refusal of the command', A, '        Refusal::Door(reason) => (401, json!({ "error": reason })),', '        Refusal::Door(reason) => (otherwise, json!({ "error": reason })),'),
 ('a command refused is a request that cannot be read', A, '            Err(reason) => refused(reason, 422),', '            Err(reason) => refused(reason, 400),'),
 ('a question nobody answers is answered with nothing', A, '            Ok(None) => wrong(404, "a question nobody answers"),', '            Ok(None) => (200, json!({ "records": [] })),'),
 ('any method is taken', A, '    if asked.method != "POST" {\n        return wrong(405, "only POST is taken");\n    }\n', ''),
 ('a longer path is taken', A, '    let ["", "v1", "docs", doc, what] = parts.as_slice() else {', '    let ["", "v1", "docs", doc, what, ..] = parts.as_slice() else {'),
 ('any version is taken', A, '    let ["", "v1", "docs", doc, what] = parts.as_slice() else {', '    let ["", _, "docs", doc, what] = parts.as_slice() else {'),
 ('a list is an argument', A, '            Value::Array(_) | Value::Object(_) => return None,', '            Value::Array(_) | Value::Object(_) => AttrValue::Null,'),
 ('a number with a fraction is an argument', A, '            Value::Number(number) => AttrValue::Int(number.as_i64()?),', '            Value::Number(number) => AttrValue::Int(number.as_i64().unwrap_or(0)),'),
 ('arguments that are no object are none', A, '        Some(_) => return None,\n    };\n    for (name, value) in pairs {', '        Some(_) => &empty,\n    };\n    for (name, value) in pairs {'),
 ('the pass is not read from the request', A, 'pass = value.strip_prefix("Bearer ").unwrap_or("").trim().as_bytes().to_vec();', 'pass = Vec::new();'),
 ('a body of any length is read', A, 'length = value.parse().ok().filter(|length| *length <= LONGEST_BODY)?;', 'length = value.parse().ok()?;'),
 ('yes is told as nothing', A, '            AttrValue::Bool(yes) => Value::Bool(*yes),\n            AttrValue::Int', '            AttrValue::Bool(_) => Value::Null,\n            AttrValue::Int'),
 ('run without a command is asked', A, '        ("run", _, None) => wrong(400, "no command"),', '        ("run", _, None) => (200, json!({ "changed": false })),'),
]
