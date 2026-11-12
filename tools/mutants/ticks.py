"""Bugs planted in things to tick, the line down a quoted item, and what the tab key picks in a cell."""
CMD = 'cargo test -q -p ed-product-clm --test pages -- things_to_tick the_line_down_a_quote the_tab_key_goes'
L = 'plugins/list/src/lib.rs'
Q = 'plugins/quote/src/lib.rs'
T = 'plugins/table/src/lib.rs'
P = 'crates/inline/src/para.rs'
MUTANTS = [
 ('a ticked box is drawn empty', P, "                if *ticked {", "                if false {"),
 ('an empty box is drawn ticked', P, "                if *ticked {", "                if true {"),
 ('the item split off a ticked one is ticked too', L, "        r.stays_at_split(&Name::new(CHECKED));\n", ""),
 ('ticking with nothing said only ever ticks', L, "    let Some(on) = said.or_else(|| items.first().map(|first| !ticked(first))) else {", "    let Some(on) = said.or_else(|| items.first().map(|_| true)) else {"),
 ('an item ticked already is ticked again', L, "    for item in items.iter().filter(|item| ticked(item) != on) {", "    for item in items.iter() {"),
 ('a tick stays on an item made another kind of list', L, "        if asked != CHECK && node.attr(key(CHECKED)).is_some_and(|said| *said != AttrValue::Null) {", "        if false {"),
 ('the line down a quote stands in the label\'s room', Q, "                let before = style.indent_start.minus(style.label_room);", "                let before = style.indent_start;"),
 ('the tab key leaves the caret at the cell\'s start', T, "        if let Some((anchor, head)) = ends.filter(|_| end > 0 || texts.len() > 1) {", "        if let Some((anchor, head)) = ends.filter(|_| false) {"),
]
