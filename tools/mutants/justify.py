"""Bugs planted in lines filled from edge to edge."""
CMD = 'cargo test -q -p ed-product-clm -p ed-text --test pages --test text'
N = 'crates/text/src/line.rs'
A = 'crates/inline/src/para.rs'
Q = 'plugins/paragraph/src/lib.rs'
MUTANTS = [
 ('white space at the end is counted as text', N, 'let extra = room.minus(solid(shaped, self.start, self.end));', 'let extra = room.minus(self.width);'),
 ('white space at the end is widened too', N, 'let inside = last_solid.is_some_and(|last| index >= first && index < last);', 'let inside = last_solid.is_some_and(|_| index >= first);'),
 ('spaces before a tab are widened', N, "let first = clusters.iter().rposition(|cluster| cluster.tab).map_or(0, |tab| tab.saturating_add(1));", 'let first = 0;'),
 ('letters are widened as spaces are', N, '            inside && clusters.get(index).is_some_and(|cluster| cluster.space)', '            inside'),
 ('the units left over are lost', N, '*share = each.saturating_add(i32::from(ordinal < over));', '*share = each;'),
 ('the units left over all go to the first space', N, '*share = each.saturating_add(i32::from(ordinal < over));', '*share = each.saturating_add(if ordinal == 0 { over } else { 0 });'),
 ('what follows a widened space stays where it was', N, '            seen.x = x;\n            seen.width = Au(seen.width.0.saturating_add(share.copied().unwrap_or(0)));', '            seen.width = Au(seen.width.0.saturating_add(share.copied().unwrap_or(0)));'),
 ('the line is not said to be wider', N, '        self.width = self.width.plus(extra);\n', ''),
 ('the last line is stretched too', A, '                if filled {\n                    line.justify(shaped, self.room(first));\n                }', '                line.justify(shaped, self.room(first));'),
 ('a line the text ends is stretched', A, '            let filled = end.kind == Break::Soft;', '            let filled = end.kind != Break::End;'),
 ('no line is stretched', A, '            let filled = end.kind == Break::Soft;', '            let filled = false;'),
 ('a line is stretched to the whole box', A, '                    line.justify(shaped, self.room(first));', '                    line.justify(shaped, self.inline);'),
 ('justify is not a word the command knows', Q, 'set_word(tx, args, ALIGN, &["start", "center", "end", "justify"])', 'set_word(tx, args, ALIGN, &["start", "center", "end"])'),
 ('justify is read as nothing', Q, '        Some("justify") => style.align = Align::Justify,\n', ''),
]
