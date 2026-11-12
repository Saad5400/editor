"""Bugs planted in the colours the suggestions' plugin lays behind what suggestions wrote and
would take out."""
CMD = 'cargo test -q -p ed-bind-wasm --test session'
S = 'plugins/suggest/src/lib.rs'
MUTANTS = [
 ('what would go is laid over as what was written', S, 'Proposed::Delete(elems) => cover(elems, takes, true),', 'Proposed::Delete(elems) => cover(elems, wrote, true),'),
 ('what would go has no line through it', S, 'Proposed::Delete(elems) => cover(elems, takes, true),', 'Proposed::Delete(elems) => cover(elems, takes, false),'),
 ('what was written has a line through it', S, 'cover(&suggestion.inserted(), wrote, false);', 'cover(&suggestion.inserted(), wrote, true);'),
 ('closed suggestions stay laid over', S, 'for (_, suggestion) in doc.suggestions().filter(|(_, found)| found.status == Status::Open) {\n        let (wrote', 'for (_, suggestion) in doc.suggestions() {\n        let (wrote'),
 ('a maker with a name writes in green', S, '                (own | (WROTE & 0xFF), own | (TAKES & 0xFF))', '                (WROTE, TAKES)'),
 ('every maker has the first colour', S, 'HUES.get(usize::try_from(mixed % 8).unwrap_or(0))', 'HUES.get(0)'),
 ('the name is not mixed in', S, '(mixed ^ u32::from(byte)).wrapping_mul(0x0100_0193)', 'mixed.wrapping_mul(0x0100_0193)'),
 ('the colour told lets everything through', S, '    hue << 8 | 0xFF\n', '    hue << 8\n'),
 ('the colour is not told', S, '        said = said.with("color", AttrValue::Int(i64::from(tint(who))));\n', ''),
 ('where a block would be joined nothing is laid', S, '    found.extend(joined.into_iter().map(|at| Laid { from: at, to: at, color: Color(JOINS), struck: false }));\n', ''),
 ('the plugin lays nothing', S, '        r.lays_over(laid);\n', ''),
]
