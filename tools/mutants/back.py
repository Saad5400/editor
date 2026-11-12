"""Bugs planted in coming back after the connection is cut."""
CMD = 'cargo test -q -p ed-bind-server --test rooms'
H = 'bindings/server/src/lib.rs'
W = 'bindings/wasm/src/lib.rs'
R = 'crates/engine/src/replica.rs'
MUTANTS = [
 ('a new actor comes back', H, '''        if actor == 0 {\n            return Err("nobody comes back as a new actor".to_owned());\n        }\n''', ''),
 ('commits never made are believed', H, '''            if seq > room.sequencer.seq() {\n                room.peers.remove(&peer);\n                return Err("commits the server never made".to_owned());\n            }\n''', ''),
 ('who is turned back keeps a place in the room', H, '''                room.peers.remove(&peer);\n                return Err("commits the server never made".to_owned());''', '''                return Err("commits the server never made".to_owned());'''),
 ('everything is handed over again', H, 'if let Some(missed) = room.sequencer.log_since(seq) {', 'if let Some(missed) = room.sequencer.log_since(room.sequencer.base()) {'),
 ('nothing missed is handed over', H, 'if let Some(missed) = room.sequencer.log_since(seq) {', 'if let Some(missed) = room.sequencer.log_since(room.sequencer.seq()) {'),
 ('the whole document is always handed over', H, 'if let Some(missed) = room.sequencer.log_since(seq) {', 'if let Some(missed) = room.sequencer.log_since(seq).filter(|_| false) {'),
 ('the last taken is told as none', H, '            out.long(room.sequencer.acked(ActorId::new(actor)));', '            out.long(0);'),
 ('the last taken is told as everything', H, '            out.long(room.sequencer.acked(ActorId::new(actor)));', '            out.long(u64::MAX);'),
 ('the document handed over says an old number', H, '                out.word(1);\n                out.long(room.sequencer.seq());', '                out.word(1);\n                out.long(seq);'),
 ('a transaction sent again is handed to everyone again', H, '''        if commit.seq <= before {\n            return Ok(());\n        }\n''', ''),
 ('no new commit is handed out', H, '        if commit.seq <= before {', '        if commit.seq >= before {'),
 ('coming back is not a message', H, '            (Some(BACK), None) => {', '            (Some(99), None) => {'),
 ('one in a room comes back again', H, '(Some(HELLO | BACK), Some(_)) => Some(refused("already in a room")),', '(Some(HELLO), Some(_)) => Some(refused("already in a room")),'),
 ('the outbox is sent twice', W, '    pub fn unconfirmed(&mut self) -> Vec<u8> {\n        self.outbox.clear();', '    pub fn unconfirmed(&mut self) -> Vec<u8> {'),
 ('nothing is sent again', W, '        for txn in self.view.editor().session().replica().unconfirmed() {\n            out.bytes(&txn.encode());\n        }', ''),
 ('starting again keeps the old number', W, 'self.view.edit(|editor| editor.reset(doc, seq, acked));', 'self.view.edit(|editor| editor.reset(doc, 0, acked));'),
 ('starting again forgets what was taken', W, 'self.view.edit(|editor| editor.reset(doc, seq, acked));', 'self.view.edit(|editor| editor.reset(doc, seq, 0));'),
 ('what is queued stays made on the old state', R, '        for pending in &mut self.pending {\n            pending.txn.base_seq = seq;\n        }\n', ''),
]
