"""Bugs planted in how fast one connection is read."""
CMD = 'cargo test -q -p ed-bind-server'
V = 'bindings/server/src/serve.rs'
MUTANTS = [
 ('a connection is never slowed', V, "        self.left == 0\n", "        false\n"),
 ('a message read costs nothing', V, "        self.left = self.left.saturating_sub(1);\n", ''),
 ('a turn waited allows nothing more', V, "        self.left = self.left.saturating_add(Self::REFILL).min(Self::BURST);\n", ''),
 ('waiting long allows more than the first burst', V, "self.left.saturating_add(Self::REFILL).min(Self::BURST);", "self.left.saturating_add(Self::REFILL);"),
 ('one who sent all they may is cut off', V, "            std::thread::sleep(TURN);\n            pace.waited();\n            continue;", "            break;"),
]
