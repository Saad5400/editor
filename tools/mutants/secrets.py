"""Bugs planted in taking passes under an older secret."""
CMD = 'cargo test -q -p ed-bind-server -p ed-clm-server'
L = 'bindings/server/src/lib.rs'
S = 'products/clm/server/src/lib.rs'
MUTANTS = [
 ('a pass under an older secret is turned away', L, "door.older.iter().find_map(|secret| pass::read(secret, pass, now).ok()).ok_or(reason)?", "door.older.iter().find_map(|_| pass::read(&door.secret, pass, now).ok()).ok_or(reason)?"),
 ('a pass under an older secret is good for ever', L, "door.older.iter().find_map(|secret| pass::read(secret, pass, now).ok()).ok_or(reason)?", "door.older.iter().find_map(|secret| pass::read(secret, pass, 0).ok()).ok_or(reason)?"),
 ('a short older secret is taken', S, "    if first.len() < SHORTEST_SECRET || older.iter().any(|secret| secret.len() < SHORTEST_SECRET) {", "    if first.len() < SHORTEST_SECRET {"),
 ('a short first secret is taken', S, "    if first.len() < SHORTEST_SECRET || older.iter().any(|secret| secret.len() < SHORTEST_SECRET) {", "    if older.iter().any(|secret| secret.len() < SHORTEST_SECRET) {"),
 ('the room around a secret is part of it', S, ".map(<[u8]>::trim_ascii).filter(|line| !line.is_empty());", ".filter(|line| !line.is_empty());"),
 ('an empty line is a secret', S, ".map(<[u8]>::trim_ascii).filter(|line| !line.is_empty());", ".map(<[u8]>::trim_ascii);"),
 ('the older secrets are forgotten', S, "    let older: Vec<Vec<u8>> = all.map(<[u8]>::to_vec).collect();", "    let older: Vec<Vec<u8>> = Vec::new();"),
 ('a secret of thirty-one bytes is long enough', S, "const SHORTEST_SECRET: usize = 32;", "const SHORTEST_SECRET: usize = 31;"),
]
