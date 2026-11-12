"""Bugs planted in showing where the others write."""
CMD = 'cargo test -q -p ed-bind-server -p ed-bind-wasm --test rooms --test session'
V = 'crates/engine/src/view.rs'
W = 'bindings/wasm/src/lib.rs'
H = 'bindings/server/src/lib.rs'
MUTANTS = [
 ('what another picked is laid over solid', V, 'let behind = Color((other.color.0 & !0xFF) | OTHERS_PICK);', 'let behind = other.color;'),
 ('what another picked is in the user\'s colour', V, 'let behind = Color((other.color.0 & !0xFF) | OTHERS_PICK);', 'let behind = PICKED;'),
 ('another\'s caret blinks with the user\'s own', V, '                overlay.behind.items.extend(theirs.front.items);', '                overlay.front.items.extend(theirs.front.items);'),
 ('another\'s caret is not drawn', V, '                overlay.behind.items.extend(theirs.front.items);\n', ''),
 ('what another picked is not laid over', V, '                overlay.behind.items.extend(theirs.behind.items);\n', ''),
 ('another\'s caret is at the end they started from', V, 'let at = ed_layout::caret(shown, &geometry, place(doc, &other.selection.head)?)?;', 'let at = ed_layout::caret(shown, &geometry, place(doc, &other.selection.anchor)?)?;'),
 ('one taken away stays', V, '            None => self.others.remove(&who),', '            None => None,'),
 ('the user\'s own caret takes an other\'s colour', V, 'self.mark(page, head, kept, (PICKED, Color::BLACK), &mut overlay);', 'self.mark(page, head, kept, (PICKED, Color(0xFF00_00FF)), &mut overlay);'),
 ('the ends are told the other way round', W, '        for end in [selection.anchor, selection.head] {', '        for end in [selection.head, selection.anchor] {'),
 ('before a character is told as after', W, '                Anchor::Elem(id, Side::Before) => (1, id),\n                Anchor::Elem(id, Side::After) => (2, id),', '                Anchor::Elem(id, Side::Before) => (2, id),\n                Anchor::Elem(id, Side::After) => (2, id),'),
 ('after a character is read as before', W, '                2 => Anchor::Elem(id, Side::After),', '                2 => Anchor::Elem(id, Side::Before),'),
 ('bytes after the two ends are read', W, 'let ends = end(&mut input).zip(end(&mut input)).filter(|_| input.is_empty());', 'let ends = end(&mut input).zip(end(&mut input));'),
 ('what cannot be read leaves the old place', W, '        self.view.set_other(who, other);\n        other.is_some()', '        if other.is_some() {\n            self.view.set_other(who, other);\n        }\n        other.is_some()'),
 ('nothing for a selection is a fault', W, '        if selection.is_empty() {\n            self.view.set_other(who, None);\n            return true;\n        }\n', ''),
 ('the colour said is not used', W, 'Other { selection: Selection { anchor, head }, color: Color(color) }', 'Other { selection: Selection { anchor, head }, color: Color(0) }'),
 ('the caret told is as high as it is wide', W, '            for side in [rect.x, rect.y, rect.width, rect.height] {', '            for side in [rect.x, rect.y, rect.width, rect.width] {'),
 ('one is told where they are themselves', H, '        for (_, other) in room.peers.iter().filter(|(other, _)| **other != seat.peer) {', '        for (_, other) in room.peers.iter() {'),
 ('where one was is not kept for who comes later', H, '        at.clone_into(&mut peer.at);\n', ''),
 ('who comes later is told of those who never said', H, '        for other in room.peers.values().filter(|other| !other.at.is_empty()) {', '        for other in room.peers.values() {'),
 ('who comes later is told nothing', H, '''        for other in room.peers.values().filter(|other| !other.at.is_empty()) {\n            let _ = sender.send(other.whereabouts());\n        }\n''', ''),
 ('a word of any length is passed on', H, '''        if at.len() > LONGEST_WHERE {\n            return Err(refused("too long a word about where one is"));\n        }\n''', ''),
 ('the longest word is refused', H, '        if at.len() > LONGEST_WHERE {', '        if at.len() >= LONGEST_WHERE {'),
 ('who it is is not told', H, '        out.bytes(self.who.as_bytes());\n        out.bytes(&self.at);', '        out.bytes(b"");\n        out.bytes(&self.at);'),
 ('nobody is told that someone left', H, '''        for other in room.peers.values() {\n            let _ = other.sender.send(gone.0.clone());\n        }\n''', ''),
 ('leaving twice is said twice', H, '''        let Some(left) = room.peers.remove(&seat.peer) else {\n            return;\n        };''', '''        let left = room.peers.remove(&seat.peer).unwrap_or(Peer { actor: 0, who: String::new(), sender: channel().0, at: Vec::new() });'''),
 ('one outside the room speaks', H, '            (Some(TXN | WHERE), None) => Some(refused("not in a room")),', '            (Some(TXN), None) => Some(refused("not in a room")),'),
]
