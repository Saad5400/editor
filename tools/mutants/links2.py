"""Bugs planted in changing the whole link the caret stands in."""
CMD = 'cargo test -q -p ed-product-clm --test pages link'
M = 'plugins/marks/src/lib.rs'
MUTANTS = [
 ('the caret in a link changes nothing of it', M, "    if spans.is_empty() && name == LINK {\n        spans.extend(link_around(tx));\n    }\n", ''),
 ('a link cut in pieces by a look is changed in part', M, "Some((_, last, known)) if *last == from && *known == address => *last = to,", "Some((_, last, known)) if false && *last == from && *known == address => *last = to,"),
 ('two links side by side are one', M, "Some((_, last, known)) if *last == from && *known == address => *last = to,", "Some((_, last, _)) if *last == from => *last = to,"),
 ('the caret at the end of a link is outside it', M, "find(|(from, to, _)| (*from..=*to).contains(&at))", "find(|(from, to, _)| (*from..*to).contains(&at))"),
 ('the caret at the start of a link is outside it', M, "find(|(from, to, _)| (*from..=*to).contains(&at))", "find(|(from, to, _)| *from < at && at <= *to)"),
 ('the first link of the block is the one meant', M, "find(|(from, to, _)| (*from..=*to).contains(&at))", "find(|_| true)"),
 ('text that is no link counts as one', M, "        if let Some(address) = run.props().get(key(LINK)) {\n            match links.last_mut() {", "        if let Some(address) = run.props().get(key(LINK)).or(Some(&AttrValue::Null)) {\n            match links.last_mut() {"),
]
