"""Bugs planted in links and in the colour behind text."""
CMD = 'cargo test -q -p ed-product-clm --test pages'
A = 'crates/inline/src/para.rs'
M = 'plugins/marks/src/lib.rs'
MUTANTS = [
 ('the colour behind text is drawn over it', A, "        for (paint, from, to) in &lines {\n            if let Some(color) = self.paints.get(*paint).and_then(|paint| paint.highlight) {", "        for (paint, from, to) in lines.iter().take(0) {\n            if let Some(color) = self.paints.get(*paint).and_then(|paint| paint.highlight) {"),
 ('the colour behind text starts at the baseline', A, '                    y: baseline.minus(row.baseline),', '                    y: baseline,'),
 ('the colour behind text is as tall as the letters rise', A, '                    width: to.minus(*from),\n                    height: row.height,', '                    width: to.minus(*from),\n                    height: row.baseline,'),
 ('the colour behind text starts at the left of the line', A, '                    x: Au(x.0.saturating_add(from.0)),\n                    y: baseline.minus(row.baseline),', '                    x,\n                    y: baseline.minus(row.baseline),'),
 ('a link is not blue', M, '        style.color = ed_api::display::Color(LINK_COLOR);\n', ''),
 ('a link is not underlined', M, '        style.color = ed_api::display::Color(LINK_COLOR);\n        style.underline = true;', '        style.color = ed_api::display::Color(LINK_COLOR);'),
 ('anything stored as a link looks like one', M, 'if props.get(key(LINK)).is_some_and(is_address) {', 'if props.get(key(LINK)).is_some() {'),
 ('a link keeps its blue over a colour of its own', M, '    // Text that leads somewhere is blue and underlined, unless its own colour says otherwise below.\n', '    let own = props.get(key(COLOR)).cloned();\n    let props = &if props.get(key(LINK)).is_some() { props.with(&[(key(COLOR), None)]) } else { props.clone() };\n    let _ = own;\n'),
 ('any start is an address', M, "        address.get(..start.len()).is_some_and(|head| head.eq_ignore_ascii_case(start))\n            && address.len() > start.len()", "        address.len() > start.len()"),
 ('an address may be its start alone', M, "\n            && address.len() > start.len()", ""),
 ('the start of an address must be in small letters', M, 'head.eq_ignore_ascii_case(start)', 'head == *start'),
 ('an address may be as long as it likes', M, 'known && address.len() <= LONGEST_LINK && !address', 'known && !address'),
 ('an address may hold spaces', M, '!address.chars().any(|c| c.is_control() || c.is_whitespace())', '!address.chars().any(char::is_control)'),
 ('an address may hold a line end', M, '!address.chars().any(|c| c.is_control() || c.is_whitespace())', '!address.chars().any(|c| c == \' \')'),
 ('a colour may be any number', M, '    matches!(value, AttrValue::Int(color) if u32::try_from(*color).is_ok())', '    matches!(value, AttrValue::Int(_))'),
 ('a highlight is stored and not shown', M, '        style.highlight = Some(ed_api::display::Color(color));\n', ''),
]
