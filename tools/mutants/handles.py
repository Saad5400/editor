"""Bugs planted in the two ends of what is picked and in turning it round."""
CMD = 'cargo test -q -p ed-bind-wasm --test session the_two_ends'
V = 'crates/engine/src/view.rs'
W = 'bindings/wasm/src/lib.rs'
MUTANTS = [
 ('a caret alone has two ends', V, '        if self.order(kept, head).is_eq() {\n            return None;\n        }\n', ''),
 ('both ends are the one that moves', V, 'Some([narrow(self.caret(kept)?), narrow(self.caret(head)?)])', 'Some([narrow(self.caret(head)?), narrow(self.caret(head)?)])'),
 ('the end that moves is told first', V, 'Some([narrow(self.caret(kept)?), narrow(self.caret(head)?)])', 'Some([narrow(self.caret(head)?), narrow(self.caret(kept)?)])'),
 ('turning round picks nothing', V, 'self.editor.select(Some(Selection { anchor: picked.head, head: picked.anchor }));', 'self.editor.select(Some(Selection { anchor: picked.anchor, head: picked.anchor }));'),
 ('turning round changes nothing', V, 'self.editor.select(Some(Selection { anchor: picked.head, head: picked.anchor }));', 'self.editor.select(Some(picked));'),
 ('a caret alone is turned round', V, 'let Some(picked) = self.editor.selection().filter(|picked| picked.anchor != picked.head) else {', 'let Some(picked) = self.editor.selection() else {'),
 ('an end is told without its page', W, '            out.count(page);\n            out.au(at.x);\n            out.au(at.y);\n            out.au(at.height);', '            out.count(0);\n            out.au(at.x);\n            out.au(at.y);\n            out.au(at.height);'),
 ("an end's height is its width", W, '            out.au(at.y);\n            out.au(at.height);\n        }\n        out.0\n    }\n\n    /// Where the user', '            out.au(at.y);\n            out.au(at.width);\n        }\n        out.0\n    }\n\n    /// Where the user'),
 ('where an end stands across is where it stands down', W, '            out.count(page);\n            out.au(at.x);\n            out.au(at.y);', '            out.count(page);\n            out.au(at.y);\n            out.au(at.x);'),
 ('the record that turns is not read', W, '            13 => moved(self.view.turn()),', '            13 => Done::Nothing,'),
]
