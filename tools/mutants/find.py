"""Bugs planted in looking for words: how they are compared, where a place ends, how one is picked."""
CMD = 'cargo test -q -p ed-engine find:: && cargo test -q -p ed-bind-wasm --test session words_are_looked_for'
F = 'crates/engine/src/find.rs'
V = 'crates/engine/src/view.rs'
MUTANTS = [
 ('the short vowels are letters', F, "        if passed_over(c) {", "        if false {"),
 ('the lengthened join is a letter', F, " | '\\u{0640}'", ""),
 ('a place ends before the signs on its last letter', F, "                last.2 = end;", ""),
 ('an alef under a hamza is another letter', F, "        '\\u{0622}' | '\\u{0623}' | '\\u{0625}' | '\\u{0671}' => '\\u{0627}',", "        '\\u{0671}' => '\\u{0627}',"),
 ('capitals are always other letters', F, "        _ if exact_case => c,", "        _ if true => c,"),
 ('capitals are never other letters', F, "        _ if exact_case => c,", "        _ if false => c,"),
 ('places lie over one another', F, "                found.push((*from, *to));\n                at = end;", "                found.push((*from, *to));\n                at = at.saturating_add(1);"),
 ('whole words are not asked for', F, "        let alone = !wanted.whole_words\n", "        let alone = true\n"),
 ('a word is whole though letters follow it', F, "                || of_a_word(hay.get(end)));", "                || false);"),
 ('a word is whole though letters stand before it', F, "(at.checked_sub(1).is_some_and(|before| of_a_word(hay.get(before)))", "(false"),
 ('looking for nothing finds every place', F, "    if needle.is_empty() {\n        return found;\n    }", "    if needle.is_empty() {\n        return vec![(0, 0)];\n    }"),
 ('places are counted in letters and not as text counts them', F, "        let end = at.saturating_add(u64::try_from(c.len_utf16()).unwrap_or(1));", "        let end = at.saturating_add(1);"),
 ('a place whose words are gone is picked', V, "                && from.offset < to.offset\n", ""),
 ('every number picks the first place', V, "        let Some((from, to)) = self.found.get(index).copied() else {", "        let Some((from, to)) = self.found.first().copied().filter(|_| index < self.found.len()) else {"),
 ('a place is picked from its end to its end', V, "            self.editor.select(Some(Selection { anchor: from, head: to }));\n            self.goal = None;", "            self.editor.select(Some(Selection { anchor: to, head: to }));\n            self.goal = None;"),
 ('only the first block is looked through', V, "                found.extend(ends);\n", "                found.extend(ends);\n                break 'blocks;\n"),
]
