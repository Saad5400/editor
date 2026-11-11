"""Bugs planted in moving the caret by keys and clicks, and in the marks of caret and picked text."""
CMD = 'cargo test -q -p ed-product-clm -p ed-engine --test pages --test layout'
P = 'crates/inline/src/para.rs'
D = 'crates/layout/src/paint.rs'
V = 'crates/engine/src/view.rs'
T = 'crates/text/src/shape.rs'
MUTANTS = [
 ('right always goes onwards', P, '(step == Step::Right) != rtl)', 'step == Step::Right)'),
 ('word keys always go onwards to the right', P, '(step == Step::WordRight) != rtl)', 'step == Step::WordRight)'),
 ('a step onwards may stay', P, 'find(|stop| *stop > byte)', 'find(|stop| *stop >= byte)'),
 ('a step back may stay', P, 'rfind(|stop| *stop < byte)', 'rfind(|stop| *stop <= byte)'),
 ('a step onwards holds to what follows', P, 'Stepped::At(self.units(stop), Affinity::Before))\n            } else', 'Stepped::At(self.units(stop), Affinity::After))\n            } else'),
 ('the start of the text is no word start', P, '            stops.insert(0, 0);\n', ''),
 ('the end of the text is no stop for words', P, '            stops.push(self.text.len());\n', ''),
 ('white space starts a word', T, 'is_some_and(|c| !c.is_whitespace())', 'is_some()'),
 ('the end key passes a line break', P, '                    end = last.start;\n', ''),
 ('the end of a line holds to the next line', P, 'if end == start { Affinity::After } else { Affinity::Before }', 'Affinity::After'),
 ('a line under the caret may be the caret line', D, '(y >= bottom).then_some(y)', '(y >= top).then_some(y)'),
 ('a line above the caret may be the caret line', D, '(end <= top).then_some(end.saturating_neg())', '(end <= bottom).then_some(end.saturating_neg())'),
 ('up takes the highest line', D, '(end <= top).then_some(end.saturating_neg())', '(end <= top).then_some(end)'),
 ('a line beside is as good as one under', D, '(beside > 0, order, beside)', '(false, order, beside)'),
 ('the last line of a page is its first', D, 'if first { y } else { y.saturating_neg() }', 'y'),
 ('a click holds to the old anchor', V, 'self.editor.selection().filter(|_| extend).map_or(head, |old| old.anchor)', 'self.editor.selection().map_or(head, |old| old.anchor)'),
 ('a held key lets go of the anchor', V, 'self.editor.selection().filter(|_| extend).map_or(head, |old| old.anchor)', 'head'),
 ('the side of an anchor is not read', V, 'Anchor::Elem(_, Side::After) => Affinity::Before,', 'Anchor::Elem(_, Side::After) => Affinity::After,'),
 ('the side of a place is not kept', V, 'if at.affinity == Affinity::Before { Side::After } else { Side::Before }', 'Side::Before'),
 ('out of a node backwards goes onwards', V, 'Stepped::Before => beside(false),', 'Stepped::Before => beside(true),'),
 ('into the text before at its start', V, 'Hit { node, offset: doc.text_len(node)?, affinity: Affinity::Before }\n            })\n        };\n        match stepped', 'Hit { node, offset: 0, affinity: Affinity::Before }\n            })\n        };\n        match stepped'),
 ('up and down forget where they set out', V, 'let x = *self.goal.get_or_insert(from.x);', 'let x = from.x;'),
 ('other keys keep the place up and down set out from', V, '        let goal = self.goal.take();', '        let goal = self.goal;'),
 ('no line on this page: no move', V, 'let beside = if down { page.checked_add(1)? } else { page.checked_sub(1)? };', 'let beside = if down { page.checked_add(2)? } else { page.checked_sub(2)? };'),
 ('past the last line nothing moves', V, 'self.up_or_down(head, down).or_else(|| self.doc_edge(down))', 'self.up_or_down(head, down)'),
 ('the end of the document is its start', V, 'let node = *(if end { all.last() } else { all.first() })?;', 'let node = *all.first()?;'),
 ('a step from picked text moves on', V, 'Some(to) if sideways && !extend && self.order(head, kept).is_ne() => {', 'Some(to) if false && sideways => {'),
 ('picked text is let go at the wrong end', V, 'Some(if onwards == head_last { head } else { kept })', 'Some(if onwards == head_last { kept } else { head })'),
 ('letting go of picked text counts as no move', V, 'let moved = target != head || (!extend && self.order(head, kept).is_ne());', 'let moved = target != head;'),
 ('nodes outside what is picked are covered', V, '                if at < low || at > high {\n                    continue;\n                }\n', ''),
 ('the first node is covered from its start', V, 'let from = if node == first.node { first.offset } else { 0 };', 'let from = 0;'),
 ('the last node is covered to its end', V, 'let to = if node == last.node { last.offset } else { doc.text_len(node).unwrap_or(0) };', 'let to = doc.text_len(node).unwrap_or(0);'),
 ('a caret is drawn with no width', V, 'rect: Rect { width: CARET, ..at }', 'rect: at'),
 ('edits keep the place up and down set out from', V, '        self.pages.update(self.editor.view());\n        self.goal = None;', '        self.pages.update(self.editor.view());'),
 ('the pages do not follow an edit', V, '        self.pages.update(self.editor.view());\n        self.goal = None;', '        self.goal = None;'),
]
