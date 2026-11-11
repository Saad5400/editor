"""Bugs planted in pictures in a line: the object in the text engine, its drawing, the image plugin."""
CMD = 'cargo test -q -p ed-product-clm -p ed-display --test pages --test wire'
S = 'crates/text/src/shape.rs'
N = 'crates/text/src/line.rs'
A = 'crates/inline/src/para.rs'
K = 'crates/inline/src/block.rs'
I = 'plugins/image/src/lib.rs'
W = 'crates/display/src/wire.rs'
D = 'crates/display/src/lib.rs'
MUTANTS = [
 ('an object has no width', S, 'advance: object.map_or(Au::ZERO, |(width, _)| width),', 'advance: Au::ZERO,'),
 ('an object is as wide as it is tall', S, 'advance: object.map_or(Au::ZERO, |(width, _)| width),', 'advance: object.map_or(Au::ZERO, |(_, height)| height),'),
 ('an object is shaped as a letter', S, 'let font = style.and_then(|style| style.fonts.get(first.font)).filter(|_| object.is_none());', 'let font = style.and_then(|style| style.fonts.get(first.font));'),
 ('an object does not make its line taller', N, '            if let Some(height) = item.object {\n                ascent = ascent.max(height);\n            }\n', ''),
 ('an object hangs below the baseline', N, '                ascent = ascent.max(height);\n            }', '                descent = descent.max(height);\n            }'),
 ('a picture is not drawn', A, '                list.push(Item::Image { src: Arc::clone(src), rect });\n                continue;', '                continue;'),
 ('a picture hangs from the baseline', A, '                    y: baseline.minus(*height),\n                    width: *width,', '                    y: baseline,\n                    width: *width,'),
 ('a picture stands at the start of its line', A, '                    x: Au(x.0.saturating_add(seen.x.0)),\n                    y: baseline.minus(*height),', '                    x,\n                    y: baseline.minus(*height),'),
 ('a picture may be wider than its line', K, '        let width = asked.min(self.widest.max(least));', '        let width = asked;'),
 ('a picture set narrower keeps its height', K, '        let height = Au(i32::try_from(scaled).unwrap_or(i32::MAX)).max(least);\n        Some', '        Some'),
 ('a picture may have no width', K, 'let (asked, height) = (object.width.max(least), object.height.max(least));', 'let (asked, height) = (object.width, object.height.max(least));'),
 ('the widest a picture can be forgets the indents', K, '            widest: inline\n                .minus(block.indent_start)\n                .minus(block.indent_end)\n                .minus(block.first_line.max(block.hanging)),', '            widest: inline,'),
 ('a picture is fetched from anywhere', I, '    (web || own) && src.len() <= LONGEST && !src.chars().any(|c| c.is_control() || c.is_whitespace())', '    !src.chars().any(|c| c.is_control() || c.is_whitespace())'),
 ('an address on another server may start with two strokes', I, "let own = src.starts_with('/') && !src.starts_with(\"//\") && src.len() > 1;", "let own = src.starts_with('/') && src.len() > 1;"),
 ('a stroke alone is an address', I, "let own = src.starts_with('/') && !src.starts_with(\"//\") && src.len() > 1;", "let own = src.starts_with('/') && !src.starts_with(\"//\");"),
 ('the start of an address alone is one', I, 'let web = (starts("https://") && src.len() > 8) || (starts("http://") && src.len() > 7);', 'let web = starts("https://") || starts("http://");'),
 ('an address may be overlong', I, '(web || own) && src.len() <= LONGEST && !src', '(web || own) && !src'),
 ('an address may hold a space', I, '!src.chars().any(|c| c.is_control() || c.is_whitespace())', '!src.chars().any(char::is_control)'),
 ('a side stored out of range is taken as it is', I, 'Some(AttrValue::Int(side)) => (*side).clamp(SIDES.0, SIDES.1),', 'Some(AttrValue::Int(side)) => *side,'),
 ('a side of the wrong kind is the smallest', I, '        _ => FALLBACK,', '        _ => SIDES.0,'),
 ('what is stored as an address is fetched whatever it is', I, 'props.get(key(IMAGE)).filter(|src| is_source(src))', 'props.get(key(IMAGE))'),
 ('height and width are swapped', I, 'width: side(props, WIDTH), height: side(props, HEIGHT)', 'width: side(props, HEIGHT), height: side(props, WIDTH)'),
 ('a side out of range is taken by the command', I, 'Some(AttrValue::Int(side)) if (SIDES.0..=SIDES.1).contains(side) => Ok(AttrValue::Int(*side)),', 'Some(AttrValue::Int(side)) => Ok(AttrValue::Int(*side)),'),
 ('the caret stays before a new picture', I, '    tx.place_caret(node, at.saturating_add(1))?;\n', ''),
 ('text typed after a picture is a picture', I, '    prop_key(&Name::new(name), false)', '    prop_key(&Name::new(name), true)'),
 ('a new picture forgets the look beside it', I, 'let beside = tx.doc().inherited_at(node, at).unwrap_or_default();', 'let beside = Props::default();'),
 ('a size is given to two letters picked', I, '.filter(|(_, from, to)| to.saturating_sub(*from) == 1)', '.filter(|(_, from, to)| to > from)'),
 ('a size is given to a letter', I, '    if !is_picture {\n        return Ok(Applied::NotApplicable);\n    }\n', ''),
 ('a picture is drawn from the first source of the list', W, 'out.count(images.iter().position(|found| *found == src).unwrap_or(0));', 'out.count(0);'),
 ('a source is written once for every picture', W, "        if let Item::Image { src, .. } = item\n            && !images.contains(&src)\n        {", "        if let Item::Image { src, .. } = item {"),
 ('padding that is not nothing is let through', W, '        padding.iter().all(|byte| *byte == 0).then_some(())?;\n', ''),
 ('the source is not part of what a page shows', D, '                    digest.u64(3).count(src.len()).bytes(src.as_bytes());', '                    digest.u64(3);'),
]
