"""Bugs planted in the door of a room: passes, seats, who each actor is."""
CMD = 'cargo test -q -p ed-bind-server -p ed-bind-wasm -p ed-product-clm --test rooms --test session --test pages'
P = 'bindings/server/src/pass.rs'
H = 'bindings/server/src/lib.rs'
S = 'products/clm/src/lib.rs'
W = 'bindings/wasm/src/lib.rs'
MUTANTS = [
 ('a signature is not looked at', P, '''    signer.verify_slice(&signature).map_err(|_| "a pass nobody signed")?;\n''', ''),
 ('the signature is of other words', P, '    signer.update(&words);\n    // Compared', '    signer.update(b"v1");\n    // Compared'),
 ('a pass is good after its second', P, '    if now > expires {', '    if now > expires.saturating_add(1) {'),
 ('a pass is over at its second', P, '    if now > expires {', '    if now >= expires {'),
 ('a pass is good for ever', P, '''    if now > expires {\n        return Err("a pass that is no longer good");\n    }\n''', ''),
 ('any version is read', P, '''    if *version != "v1" {\n        return Err("a pass of another version");\n    }\n''', ''),
 ('a pass may be any length', P, '.filter(|text| text.len() <= LONGEST)', ''),
 ('more lines than five are read', P, '    let [version, doc, who, seat, expires] = lines.as_slice() else {', '    let [version, doc, who, seat, expires, ..] = lines.as_slice() else {'),
 ('the seat read is who', P, 'Ok(Pass { doc: (*doc).to_owned(), who: (*who).to_owned(), seat: (*seat).to_owned(), expires })', 'Ok(Pass { doc: (*doc).to_owned(), who: (*who).to_owned(), seat: (*who).to_owned(), expires })'),
 ('a name with a line break is written', P, "let sound = |part: &str| !part.is_empty() && !part.chars().any(char::is_control);", "let sound = |part: &str| !part.is_empty();"),
 ('nothing for a name is written', P, "let sound = |part: &str| !part.is_empty() && !part.chars().any(char::is_control);", "let sound = |part: &str| !part.chars().any(char::is_control);"),
 ('who is not checked when written', P, 'if !(sound(&pass.doc) && sound(&pass.who) && sound(&pass.seat)) {', 'if !(sound(&pass.doc) && sound(&pass.seat)) {'),
 ('bits left over are read', P, '    (held < 6 && spare == 0).then_some(out)', '    (held < 6).then_some(out)'),
 ('a letter left over is read', P, '    (held < 6 && spare == 0).then_some(out)', '    (spare == 0).then_some(out)'),
 ('a pass for another document is taken', H, '''        if pass.doc != doc {\n            return Err("a pass for another document".to_owned());\n        }\n''', ''),
 ('any seat is taken', H, '''        if !(door.known)(&pass.seat) {\n            return Err("a pass for a seat nobody knows".to_owned());\n        }\n''', ''),
 ('a seat allows everything', H, 'seat.is_some_and(|seat| (self.allows)(&seat, actor, op, state))', 'seat.is_some()'),
 ('a room with a door has no policy', H, 'Some(door) => Arc::new(Gate { allows: door.allows, seated: Arc::clone(&seated) }),', 'Some(_) => Arc::new(AllowAll),'),
 ('anyone comes back as any actor', H, '''            if was.as_ref() != Some(who) {\n                return Err("that actor is someone else".to_owned());\n            }\n''', ''),
 ('an actor nobody was may be claimed', H, '            if was.as_ref() != Some(who) {', '            if was.as_ref().is_some_and(|was| was != who) {'),
 ('the seat is not kept', H, '                room.seat(actor, who, seat)?;\n', ''),
 ('seats are forgotten when the server stops', H, 'let seated: Seated = Arc::new(Mutex::new(stored_seats(&seats)));', 'let seated: Seated = Arc::new(Mutex::new(BTreeMap::new()));'),
 ('seats are not written down', H, '        if let Err(error) = std::fs::write(&self.seats, lines.concat()) {', '        if let Err(error) = std::fs::write(&self.seats, "") {'),
 ('the welcome names no seat', H, '        out.bytes(seat.as_bytes());\n', '        out.bytes(b"");\n'),
 ('the pass of a message is not read', H, '                let pass = input.bytes().unwrap_or(&[]);', '                let pass: &[u8] = &[];'),
 ('the door looks at the room first', H, '''        let admitted = self.admitted(doc, pass)?;\n        let room = self.room(doc)?;''', '''        let room = self.room(doc)?;\n        let admitted = self.admitted(doc, pass)?;'''),
 ('an owner is an editor', S, '"owner" => Self::Writer(Role::Owner),', '"owner" => Self::Writer(Role::Editor),'),
 ('a reader is an editor', S, '"reader" => Self::Writer(Role::Reader),', '"reader" => Self::Writer(Role::Editor),'),
 ('a suggester is an editor', S, '"suggester" => Self::Writer(Role::Suggester),', '"suggester" => Self::Writer(Role::Editor),'),
 ('a party with no name is a party', S, '.filter(|party| !party.is_empty())?', '?'),
 ('a seat nobody knows allows everything', S, 'Seat::named(name).is_some_and(|seat| seat.allows(actor, op, state))', 'Seat::named(name).is_none_or(|seat| seat.allows(actor, op, state))'),
 ('everyone sits in the others\' seat', S, 'self.seated.get(&actor).unwrap_or(&self.others).allows(actor, op, state)', 'self.others.allows(actor, op, state)'),
 ('no seat named is a reader', S, '    if name.is_empty() {\n        return Arc::new(AllowAll);\n    }\n', ''),
 ('a seat nobody knows is opened as everything', S, 'Seat::named(name).unwrap_or(Seat::Writer(Role::Reader))', 'Seat::named(name).unwrap_or(Seat::Writer(Role::Owner))'),
 ('the editor is opened in no seat', W, 'let replica = Replica::new(ActorId::new(actor), doc, seq, may);', 'let replica = Replica::new(ActorId::new(actor), doc, seq, Arc::new(AllowAll));'),
 ('a party does what a writer does', S, '            Self::Party(party) => field::fills(op, state, party),', '            Self::Party(_) => true,'),
]
