"""Bugs planted in giving a seat while its holder is in the room."""
CMD = 'cargo test -q -p ed-bind-server'
L = 'bindings/server/src/lib.rs'
W = 'bindings/wasm/src/lib.rs'
R = 'crates/engine/src/replica.rs'
MUTANTS = [
 ('anyone gives seats', L, "    pub fn reseat(&self, doc: &str, pass: &[u8], who: Option<&str>, seat: &str) -> Result<usize, Refusal> {\n        self.keeper(doc, pass)?;", "    pub fn reseat(&self, doc: &str, pass: &[u8], who: Option<&str>, seat: &str) -> Result<usize, Refusal> {"),
 ('a seat nobody knows is given', L, '        if !(door.known)(seat) {\n            return Err(Refusal::Room("a seat nobody knows".to_owned()));\n        }\n', ''),
 ('a document there is none of is made to seat people', L, '        if !self.dir.join(doc).is_dir() {\n            return Err(Refusal::Room("no such document".to_owned()));\n        }\n        let room = self.room(doc).map_err(Refusal::Room)?;\n        let mut room = locked(&room);\n        let moved', '        let room = self.room(doc).map_err(Refusal::Room)?;\n        let mut room = locked(&room);\n        let moved'),
 ('everyone is given the seat whoever is named', L, ".filter(|(_, (named, held))| who.is_none_or(|who| who == named) && held != seat)", ".filter(|(_, (_, held))| held != seat)"),
 ('who holds the seat already is given it again', L, ".filter(|(_, (named, held))| who.is_none_or(|who| who == named) && held != seat)", ".filter(|(_, (named, _))| who.is_none_or(|who| who == named))"),
 ('the seat is said and not given', L, "            room.seat(*actor, named, Some(seat)).map_err(Refusal::Room)?;\n        }\n        let mut told", "        }\n        let mut told"),
 ('those in the room are not told', L, "            let _ = peer.sender.send(told.0.clone());\n        }\n        Ok(moved.len())", "        }\n        Ok(moved.len())"),
 ('everyone in the room is told', L, "for peer in room.peers.values().filter(|peer| moved.iter().any(|(actor, _)| *actor == peer.actor)) {", "for peer in room.peers.values() {"),
 ('how many were given the seat is not said', L, "        Ok(moved.len())", "        Ok(0)"),
 ('a session told of another seat allows what it did', R, "        self.policy = policy;\n", "        drop(policy);\n"),
]
