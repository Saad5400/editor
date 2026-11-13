"""Bugs planted in a field whose words flow with its line."""
CMD = 'cargo test -q -p ed-product-clm --test pages -- a_field_its_writer a_field_is_a_box a_field_too_long a_field_says_what carets_walk the_words_of_a_field_that_flows the_ends_of_a_line_that'
B = 'crates/inline/src/block.rs'
P = 'crates/inline/src/para.rs'
F = 'plugins/field/src/lib.rs'
MUTANTS = [
 ('a field a party fills flows too', F, "        && text(props, PARTY).is_none()\n", ""),
 ('a field that floats flows too', F, "        && !floats\n", ""),
 ('a tall field flows too', F, "        && i64::from(side(props, HEIGHT, usual(kind(props)).1).0) <= ONE_LINE", "        && true"),
 ('a signature flows too', F, "        && !drawn\n        && !floats", "        && !floats"),
 ('no field flows', B, "    let Shown::Boxed { text, fill, flows: true } = &object.shown else {", "    let Shown::Boxed { text, fill, flows: false } = &object.shown else {"),
 ('the words have no colour behind them', B, "    Some((words, TextStyle { object: None, highlight: Some(*fill), ..look.clone() }))", "    Some((words, TextStyle { object: None, ..look.clone() }))"),
 ('the stretch is not remembered', B, "                            stood.push((from, text.len()));\n", ""),
 ('a place inside the words is always the side before', P, "                let past = byte.saturating_sub(start) >= end.saturating_sub(byte);", "                let past = false;"),
 ('the character after the words is counted twice', P, "                Err(passed) => left = left.saturating_sub(passed).saturating_sub(1),", "                Err(passed) => left = left.saturating_sub(passed),"),
 ('a caret stops inside the words', P, "            let mut stops = stops.iter().copied().filter(|stop| !self.inside(*stop));", "            let mut stops = stops.iter().copied();"),
 ('the words are not told where they stand', P, "                if let Some((from, to)) = self.reach(row, (start, end)) {", "                if let Some((from, to)) = self.reach(row, (start, end)).filter(|_| false) {"),
 ('the words are told as wide as their last letter', P, "            Some(ends.map_or((from, to), |(low, high)| (low.min(from), high.max(to))))", "            Some((from, to))"),
 ('flows is said of every field', F, "            if flows(props) {\n                field = field.with(\"flows\", AttrValue::Bool(true));", "            if true {\n                field = field.with(\"flows\", AttrValue::Bool(true));"),
 ('the words are not set apart from the line', B, "    let mut words = String::from(ISOLATE);", "    let mut words = String::new();"),
 ('a mark of the field\'s own ends the stretch early', B, "if sign.is_control() || is_steering(sign) { ' ' } else { sign }", "if sign.is_control() { ' ' } else { sign }"),
 ('the caret before the words stands at their far side', P, "        Some(if (affinity == Affinity::After) == self.rtl { high } else { low })", "        Some(if (affinity == Affinity::After) == self.rtl { low } else { high })"),
 ('the caret beside the words stands where their letters end', P, "            .beside_stood(row, byte, affinity)\n            .or_else(|| row.line.caret(&para.shaped, byte, affinity))", "            .beside_stood(row, byte, affinity)\n            .and_then(|_| row.line.caret(&para.shaped, byte, affinity))\n            .or_else(|| row.line.caret(&para.shaped, byte, affinity))"),
 ('a press inside the words goes to the far side in a line from the right', P, "            let before = if para.rtl { along > middle } else { along < middle };", "            let before = along < middle;"),
 ('the start of a line inside the words is on another line', P, "                    Some((_, after)) if after <= end && after <= byte => {\n                        Stepped::At(self.units(after), Affinity::After)\n                    }\n                    Some(_) => Stepped::At(units, affinity),\n                    None => Stepped::At(self.units(start), Affinity::After),", "                    _ => Stepped::At(self.units(start), Affinity::After),"),
 ('the end of a line inside the words is on another line', P, "                    Some((before, _)) if before >= start && before >= byte => {\n                        Stepped::At(self.units(before), Affinity::Before)\n                    }\n                    Some(_) => Stepped::At(units, affinity),\n                    None => Stepped::At(", "                    _ => Stepped::At("),
 ('a field is no word to stop at', P, "                stops.extend(self.stood.iter().map(|(start, _)| *start));\n", ""),
]
