"""Bugs planted in the boxes of cells and pictures told to the application, and in how a document stands."""
CMD = 'cargo test -q -p ed-bind-server -p ed-bind-wasm --test rooms --test session'
T = 'plugins/table/src/lib.rs'
I = 'plugins/image/src/lib.rs'
L = 'crates/layout/src/paint.rs'
G = 'crates/layout/src/pages.rs'
W = 'bindings/wasm/src/lib.rs'
H = 'bindings/server/src/lib.rs'
MUTANTS = [
 ('a cell is told once for each block in it', T, '.filter(|cell| !seen.contains(&cell.id()))', ''),
 ('every table is the first', T, '            tables.len().saturating_sub(1)\n        });', '            0\n        });'),
 ('the row is told as the column', T, '.with("row", number(at.row)).with("col", number(at.col));', '.with("row", number(at.col)).with("col", number(at.col));'),
 ('the width said is not told', T, '        if let Some(AttrValue::Int(width)) = cell.attr(key(WIDTH)) {\n            said = said.with("width-said", AttrValue::Int(*width));\n        }\n', ''),
 ('a cell says no box', T, 'found.push(Told { said, at: None, of: Some(cell.id()) });', 'found.push(Told { said, at: None, of: None });'),
 ('the cells answer nothing', T, '        r.answer(&Name::new(CELLS), told)?;\n', ''),
 ('the box of any node is the page', L, 'boxes(page, geometry).into_iter().find(|(fragment, _)| fragment.node == node).map(|(_, at)| at)', 'boxes(page, geometry).into_iter().next().map(|(_, at)| at)'),
 ('a node\'s box is not added', W, 'let stands = record.of.and_then(|node| pages.frame(node)).or(placed);', 'let stands = placed;'),
 ('the kind of a whole node is not told', W, 'let about = record.of.or(record.at.map(|(node, _)| node));', 'let about = record.at.map(|(node, _)| node);'),
 ('a document nobody stored is said to be stored', H, '            return Ok(Info { stored: false, seq: 0, people: Vec::new() });', '            return Ok(Info { stored: true, seq: 0, people: Vec::new() });'),
 ('asking how a document stands makes it', H, '''        if !self.dir.join(doc).is_dir() {\n            return Ok(Info { stored: false, seq: 0, people: Vec::new() });\n        }\n''', ''),
 ('how a document stands is told without a pass', H, '''        self.admitted(doc, pass).map_err(Refusal::Door)?;\n        if !self.dir.join(doc).is_dir() {''', '''        if !self.dir.join(doc).is_dir() {'''),
 ('nobody is said to be in the room', H, 'let people = room.peers.values().map(|peer| (peer.who.clone(), seat(peer))).collect();', 'let people = Vec::new();'),
 ('everyone is said to sit nowhere', H, 'seated.get(&peer.actor).map_or_else(String::new, |(_, seat)| seat.clone());', 'String::new();'),
 ('the last commit is told as none', H, '        Ok(Info { stored: true, seq: room.sequencer.seq(), people })', '        Ok(Info { stored: true, seq: 0, people })'),
]
