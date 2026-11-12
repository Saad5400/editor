"""Bugs planted in what the pages keep between two versions of a document: labels, heads and feet."""
CMD = 'cargo test -q -p ed-product-clm --test pages -- labels_kept a_letter_typed a_change_at_the_foot every_page_has what_stands_at_the items_are_numbered real_pages_after_edits the_blocks_at_the_head'
L = 'crates/layout/src/layout.rs'
G = 'crates/layout/src/pages.rs'
MUTANTS = [
 ('a part that changed is taken for the same', L, "        if let Some((same, found)) = kept.parts.get(&key).filter(|(same, _)| Arc::ptr_eq(same, node)) {", "        if let Some((same, found)) = kept.parts.values().next() {"),
 ('blocks that say something else are taken for alike', L, "                    && was\n                        .attrs()\n                        .map(|(key, value, _)| (key, value))\n                        .eq(now.attrs().map(|(key, value, _)| (key, value))))", "                    )"),
 ('one block fewer is taken for alike', L, "shown.iter().all(|now| old.next().is_some_and(|was| alike(was, now))) && old.next().is_none();", "shown.iter().all(|now| old.next().is_some_and(|was| alike(was, now)));"),
 ('one block more is taken for alike', L, "shown.iter().all(|now| old.next().is_some_and(|was| alike(was, now))) && old.next().is_none();", "shown.iter().all(|now| old.next().is_none_or(|was| alike(was, now))) && old.next().is_none();"),
 ('the second plugin\'s label stands over the first\'s', L, "                if slot.is_none() {\n                    *slot = label;\n                }", "                if label.is_some() {\n                    *slot = label;\n                }"),
 ('what is under a block that holds blocks is not gone into', L, "            found.extend(self.labels_under(child, kept, used).iter().cloned());", ""),
 ('a head set for another number of pages is kept', G, "            if self.pages.get(number).is_some_and(|page| page.stood_for == pages) {", "            if self.pages.get(number).is_some_and(|page| page.stood_for != 0) {"),
 ('every head is set again whatever changed', G, "            if self.pages.get(number).is_some_and(|page| page.stood_for == pages) {", "            if false {"),
]
