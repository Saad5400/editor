"""Bugs planted in tab stops and in bold toggled as it is seen."""
CMD = 'cargo test -q -p ed-product-clm -p ed-docx --test pages --test file -- tabs_go_to bold_is_toggled a_block_of_text_is_a_paragraph'
L = 'crates/text/src/line.rs'
I = 'crates/inline/src/para.rs'
P = 'plugins/paragraph/src/lib.rs'
M = 'plugins/marks/src/lib.rs'
D = 'crates/docx/src/part.rs'
MUTANTS = [
 ('the stops a block says are not looked at', L, "        let said = match (self.tabs.after(from), hung) {", "        let said = match (None::<Stop>, hung) {"),
 ('text that ends at a stop starts there', L, "            Some((stop, TabKind::End, ..)) => stop.max(self.base.plus(self.since)),", "            Some((stop, TabKind::End, ..)) => stop.plus(self.since),"),
 ('text centred at a stop starts there', L, "                stop.plus(Au(self.since.0.div_euclid(2))).max(self.base.plus(self.since))", "                stop.plus(self.since)"),
 ('text too long for its stop is drawn over what is before it', L, "            Some((stop, TabKind::End, ..)) => stop.max(self.base.plus(self.since)),", "            Some((stop, TabKind::End, ..)) => stop,"),
 ('stops are counted from where the text starts', L, "        let from = self.lead.plus(self.base);", "        let from = self.base;"),
 ('the first stop is taken whatever is before it', L, "self.stops().filter(|stop| stop.at > at).min_by_key(|stop| stop.at)", "self.stops().min_by_key(|stop| stop.at)"),
 ('where the other lines start is no stop for the first', L, "        let hung = Some(self.under).filter(|under| *under > from);", "        let hung = None::<Au>;"),
 ('the stop of the other lines is taken on every line', L, "        let under = if start == 0 { shaped.leads.1 } else { Au::ZERO };", "        let under = shaped.leads.1;"),
 ('no tab is told to have dots', L, "            if dots {\n                dotted.push(start.saturating_add(index));\n            }\n", ''),
 ('every tab has dots', L, "            if dots {\n                dotted.push(start.saturating_add(index));\n            }\n", "            let _ = dots;\n            dotted.push(start.saturating_add(index));\n"),
 ('the last tab of a line is left open', L, "    let closed = pen.close();\n    tell(closed, &mut widths);\n", ''),
 ('dots are not drawn', I, "                    list.push(Item::Fill { rect, color });\n                    at = at.plus(DOT_STEP);", "                    at = at.plus(DOT_STEP);"),
 ('the stops are not carried to the lines', I, "        shaped.tabs = style.tabs;\n", ''),
 ('the lines are not told where they start', I, "        shaped.leads = (setting.lead(true), setting.lead(false));\n", ''),
 ('a block does not read its stops', P, "        style.tabs = tabs;\n", ''),
 ('a stop at nothing is taken', P, "        if fields.next().is_some() || !(1..=LONGEST).contains(&at) {", "        if fields.next().is_some() {"),
 ('a stop with too many parts is taken', P, "        if fields.next().is_some() || !(1..=LONGEST).contains(&at) {", "        if !(1..=LONGEST).contains(&at) {"),
 ('an unknown kind of stop is one text starts at', P, '            "e" => TabKind::End,\n            _ => return None,', '            "e" => TabKind::End,\n            _ => TabKind::Start,'),
 ('more stops than a block may say are cut', L, "        if stops.len() > Self::MOST {\n            return None;\n        }\n", ''),
 ('Word is not told the stops', D, "        tabs(out, &block.tabs);\n", ''),
 ('Word is told every stop is one text starts at', D, '            ed_inline::TabKind::End => "right",', '            ed_inline::TabKind::End => "left",'),
 ('Word is not told of the dots', D, '        let leader = if stop.dots { r#" w:leader="dot""# } else { "" };', '        let leader = "";'),
 ('bold in a title is toggled as in a paragraph', M, "    let of_itself = |node: NodeId| name == BOLD && tx.starts_as(node).is_some_and(|look| look.bold);", "    let of_itself = |_: NodeId| false;"),
 ('text made plain in a title says nothing', M, "            (true, true) => Some(AttrValue::Bool(false)),", "            (true, true) => None,"),
 ('text made bold in a title says so', M, "            (true, false) | (false, true) => None,", "            (true, false) => None,\n            (false, true) => Some(AttrValue::Bool(true)),"),
 ('text that says it is not bold is taken for bold when toggled', M, "                    Some(AttrValue::Bool(on)) => *on,\n                    _ => unsaid,", "                    Some(AttrValue::Bool(_)) => true,\n                    _ => unsaid,"),
]
