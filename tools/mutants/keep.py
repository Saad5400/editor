"""Bugs planted in making a document out of another and taking one away."""
CMD = 'cargo test -q -p ed-bind-server -p ed-product-clm --test rooms --test pages'
H = 'bindings/server/src/lib.rs'
A = 'bindings/server/src/api.rs'
S = 'products/clm/src/lib.rs'
MUTANTS = [
 ('any seat keeps documents', H, '            (Some(door), Some((_, seat))) if !(door.keeps)(&seat) => {', '            (Some(_), Some((_, seat))) if seat.is_empty() => {'),
 ('no pass is needed to keep documents', H, '        let admitted = self.admitted(doc, pass).map_err(Refusal::Door)?;\n        match (&self.door, admitted) {', '        let admitted = self.admitted(doc, pass).ok().flatten();\n        match (&self.door, admitted) {'),
 ('a copy is made over a document that is stored', H, '''        if self.dir.join(doc).exists() {\n            return Err(Refusal::Room(format!("{doc} is stored already")));\n        }\n        let source''', '''        let source'''),
 ('a copy is made out of nothing', H, '''        if !named(from) || !self.dir.join(from).is_dir() {\n            return Err(Refusal::Room("no such document to copy".to_owned()));\n        }\n''', ''),
 ('the other is read under a name that is no document\'s', H, '        if !named(from) || !self.dir.join(from).is_dir() {', '        if !self.dir.join(from).is_dir() {'),
 ('the copy is an empty document', H, '            (source.sequencer.state().clone(), source.next_actor)', '            (self.blank.clone(), source.next_actor)'),
 ('the copy\'s actors are numbered from the start', H, '''        std::fs::write(self.dir.join(doc).join("actors"), next_actor.to_le_bytes())\n            .map_err(|error| Refusal::Room(error.to_string()))''', '''        let _ = next_actor;\n        Ok(())'''),
 ('a document is taken away with people in it', H, '''            if !locked(room).peers.is_empty() {\n                return Err(Refusal::Room("people are in the document".to_owned()));\n            }\n''', ''),
 ('the room of a document taken away stays', H, '            rooms.remove(doc);\n        }\n        let place', '        }\n        let place'),
 ('nothing taken away is said to be taken', H, '        if !place.exists() {\n            return Ok(false);\n        }\n', ''),
 ('the document stays stored', H, 'std::fs::remove_dir_all(&place).map(|()| true).map_err(|error| Refusal::Room(error.to_string()))', 'Ok(true)'),
 ('a copy is made by any method', A, '        (["", "v1", "docs", doc], "PUT") => {', '        (["", "v1", "docs", doc], "PUT" | "GET") => {'),
 ('the document to copy is not read', A, '.and_then(Value::as_str).unwrap_or("").to_owned()', '.and_then(Value::as_str).map_or("", |_| "model").to_owned()'),
 ('a refusal to keep at the door is a refusal in the room', A, '        Err(Refusal::Door(reason)) => (401, json!({ "error": reason })),\n        Err(Refusal::Room(reason)) => (422, json!({ "error": reason })),\n    }\n}', '        Err(Refusal::Door(reason) | Refusal::Room(reason)) => (422, json!({ "error": reason })),\n    }\n}'),
 ('an editor keeps documents', S, 'Seat::named(name) == Some(Seat::Writer(Role::Owner))', 'matches!(Seat::named(name), Some(Seat::Writer(Role::Owner | Role::Editor)))'),
 ('every seat keeps documents', S, 'Seat::named(name) == Some(Seat::Writer(Role::Owner))', 'Seat::named(name).is_some()'),
]
