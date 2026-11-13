"""Bugs planted in a field whose words flow with its line."""
CMD = 'cargo test -q -p ed-product-clm --test pages -- a_field_its_writer a_field_is_a_box a_field_too_long a_field_says_what carets_walk'
B = 'crates/inline/src/block.rs'
P = 'crates/inline/src/para.rs'
F = 'plugins/field/src/lib.rs'
MUTANTS = [
 ('a field a party fills flows too', F, "        && text(props, PARTY).is_none()\n", ""),
 ('a field that floats flows too', F, "        && !floats\n", ""),
 ('a tall field flows too', F, "        && i64::from(side(props, HEIGHT, FALLBACK.1).0) <= ONE_LINE", "        && true"),
 ('a signature flows too', F, "        && !drawn\n        && !floats", "        && !floats"),
 ('no field flows', B, "    let Shown::Boxed { text, fill, flows: true } = &object.shown else {", "    let Shown::Boxed { text, fill, flows: false } = &object.shown else {"),
 ('the words have no colour behind them', B, "    Some((words, TextStyle { object: None, highlight: Some(*fill), ..look.clone() }))", "    Some((words, TextStyle { object: None, ..look.clone() }))"),
 ('the stretch is not remembered', B, "                            stood.push((from, text.len()));\n", ""),
 ('a place inside the words is always the side before', P, "                let past = byte.saturating_sub(start) >= end.saturating_sub(byte);", "                let past = false;"),
 ('the character after the words is counted twice', P, "                Err(passed) => left = left.saturating_sub(passed).saturating_sub(1),", "                Err(passed) => left = left.saturating_sub(passed),"),
 ('a caret stops inside the words', P, "            let mut stops = stops.iter().copied().filter(|stop| !self.inside(*stop));", "            let mut stops = stops.iter().copied();"),
 ('the words are not told where they stand', P, "                if let Some((from, to)) = ends {\n                    let x = Au(at.x.0.saturating_add(row.x.0).saturating_add(from.0));", "                if let Some((from, to)) = ends.filter(|_| false) {\n                    let x = Au(at.x.0.saturating_add(row.x.0).saturating_add(from.0));"),
 ('the words are told as wide as their last letter', P, "                    Some(ends.map_or((from, to), |(low, high)| (low.min(from), high.max(to))))", "                    Some((from, to))"),
 ('flows is said of every field', F, "            if flows(props) {\n                field = field.with(\"flows\", AttrValue::Bool(true));", "            if true {\n                field = field.with(\"flows\", AttrValue::Bool(true));"),
]
