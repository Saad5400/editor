"""Bugs planted in the server's rooms."""
CMD = 'cargo test -q -p ed-bind-server'
H = 'bindings/server/src/lib.rs'
V = 'bindings/server/src/serve.rs'
MUTANTS = [
 ('a long number has its halves swapped', H, 'Some(u64::from(low) | u64::from(high) << 32)', 'Some(u64::from(high) | u64::from(low) << 32)'),
 ('any name is a document', H, '    !doc.is_empty() && doc.len() <= 64 && doc.chars().all(ok)', '    !doc.is_empty()'),
 ('a name may be overlong', H, '    !doc.is_empty() && doc.len() <= 64 && doc.chars().all(ok)', '    !doc.is_empty() && doc.chars().all(ok)'),
 ('a name may be nothing', H, '    !doc.is_empty() && doc.len() <= 64 && doc.chars().all(ok)', '    doc.len() <= 64 && doc.chars().all(ok)'),
 ('letters of any alphabet name a document', H, 'let ok = |c: char| c.is_ascii_alphanumeric() || c == \'-\' || c == \'_\';', 'let ok = |c: char| c.is_alphanumeric() || c == \'-\' || c == \'_\';'),
 ('the same actor number is given again', H, '        self.next_actor = next;\n', ''),
 ('actor numbers are forgotten when the server stops', H, '        std::fs::write(&self.actors, next.to_le_bytes()).map_err(|error| error.to_string())?;\n', ''),
 ('users are numbered from the founder', H, 'let next_actor = stored.map_or(FIRST_USER, u64::from_le_bytes).max(FIRST_USER);', 'let next_actor = stored.map_or(1, u64::from_le_bytes);'),
 ('a reserved actor may come in', H, '        if actor != 0 && actor < FIRST_USER {\n            return Err("that actor is not a user\'s".to_owned());\n        }\n', ''),
 ('every document is one room', H, '        let dir = self.dir.join(doc);', '        let dir = self.dir.join("all");'),
 ('a second room is opened for each one who comes', H, '        rooms.insert(doc.to_owned(), Arc::clone(&room));\n', ''),
 ('nothing is stored', H, '            .with_store(Box::new(store))\n            .map_err(|error| error.to_string())?;', ';'),
 ('the welcome says the wrong sequence number', H, '        out.long(room.sequencer.seq());', '        out.long(0);'),
 ('a new actor is told to start counting at nought', H, 'let (actor, counter) = if actor == 0 { (room.actor()?, 1) } else { (actor, 0) };', 'let (actor, counter) = if actor == 0 { (room.actor()?, 0) } else { (actor, 0) };'),
 ('a transaction of another actor is taken', H, '        if txn.actor.get() != *actor {\n            return Err(refused("a transaction of another actor"));\n        }\n', ''),
 ('a commit goes to the sender only', H, '        for (_, sender) in room.peers.values() {\n            let _ = sender.send(out.0.clone());\n        }', '        if let Some((_, sender)) = room.peers.get(&seat.peer) {\n            let _ = sender.send(out.0.clone());\n        }'),
 ('a commit is not handed out', H, '            let _ = sender.send(out.0.clone());\n', ''),
 ('one who left still has a seat', H, '        room.peers.remove(&seat.peer);\n', ''),
 ('a second hello is taken', H, '            (Some(HELLO), Some(_)) => Some(refused("already in a room")),', '            (Some(HELLO), Some(_)) => None,'),
 ('a transaction before coming in is passed over', H, '            (Some(TXN), None) => Some(refused("not in a room")),', '            (Some(TXN), None) => None,'),
 ('what the room has is not sent', V, '        if socket.send(Message::Binary(message.into())).is_err() {\n            return false;\n        }', '        let _ = message;'),
 ('an answer to the sender is not sent', V, '            if let Some(answer) = hub.handle(seat, &bytes)\n                && socket.send(Message::Binary(answer.into())).is_err()\n            {\n                return false;\n            }', '            let _ = hub.handle(seat, &bytes);'),
]
