"""Bugs planted in pages that end loosely, in two documents read by their words — what went as it was and where it stood —, in a PDF contract's pages at their own size, and in numbers closed by a bracket."""
CMD = ('cargo test -q -p ed-bind-wasm --test session'
       ' && cargo test -q -p ed-product-clm --test pages a_document_whose_pages_end_loosely'
       ' && cargo test -q -p ed-product-clm --test pages a_marker_and_a_space'
       ' && cargo test -q -p ed-clm-server --test print a_contract_that_is_a_pdf'
       ' && cargo test -q -p ed-clm-server --lib && cargo test -q -p ed-engine --test layout'
       ' && cargo test -q -p ed-clm-import --test import && cargo test -q -p ed-docx')
W = 'bindings/wasm/src/lib.rs'
L = 'crates/layout/src/layout.rs'
G = 'crates/layout/src/pages.rs'
D = 'plugins/document/src/lib.rs'
I = 'products/clm/import/src/lib.rs'
S = 'products/clm/server/src/lib.rs'
T = 'plugins/list/src/lib.rs'
H = 'crates/html/src/lib.rs'
X = 'crates/docx/src/part.rs'
MUTANTS = [
 ('a name or the room before a block is a change to it', 'crates/api/src/schema.rs', "        !self.untold.contains(&key)", "        true"),
 ('lines from a block\'s end are not found', 'plugins/comment/src/lib.rs', "        let from = if first_plain.is_empty() {", "        let from = if false {"),
 ('lines to a block\'s start are not found', 'plugins/comment/src/lib.rs', "            None => 0,\n            Some(to) => {", "            None => return None,\n            Some(to) => {"),
 ('a block that went comes back inside the table before it', W, ".filter(|up| outer && *up != root)", ".filter(|_| false)"),
 ('a block that went comes back as a plain paragraph', W, "                                    let _ = tx.set_attr(new, attr, Some(value.clone()));\n", ""),
 ('words that went come back in the look of those beside them', W, "        let look = ed_model::TextProps::Set(props.clone());", "        let look = ed_model::TextProps::Inherit;"),
 ('a block of another kind is not told', W, "            if settings(now, block) != settings(old, old_block) {", "            if false {"),
 ('words that look otherwise are not told', W, "            } else if looks(now, block) != looks(old, old_block) {", "            } else if false {"),
 ('a field is the same as any other field', W, "        let is = if piece.contains('\\u{FFFC}') {", "        let is = if false {"),
 ('the last line may not stand alone on the next page', L, "        Self { orphans: 1, widows: 1, ..self }", "        Self { orphans: 1, ..self }"),
 ('the first line may not stand alone at a page\'s foot', L, "        Self { orphans: 1, widows: 1, ..self }", "        Self { widows: 1, ..self }"),
 ('no document\'s pages end loosely', G, "        let policy = if loosely { self.asked.clone().loosely() } else { self.asked.clone() };", "        let policy = self.asked.clone();"),
 ('pages made under the other policy are kept', G, "            self.policy = policy;\n            self.cache.clear();\n            self.forget_pages();", "            self.policy = policy;"),
 ('the document is not heard on how its pages end', D, 'Some(AttrValue::Str(ends)) if &**ends == "loose")\n        });', 'Some(AttrValue::Str(ends)) if &**ends == "tight")\n        });'),
 ('a document from the old editor says nothing of its pages\' ends', I, '        self.set(root, document::PAGE_ENDS, word("loose"))?;\n', ''),
 ('the picture behind a page of its own size stays as large as the sheet', S, "                && wanted.backdrop.as_deref() == Some(&**src)", "                && false"),
 ('the same picture among the words fills the page', S, "            if let Some(Item::Image { src, rect }) = list.items.first_mut()\n                && wanted.backdrop.as_deref() == Some(&**src)\n            {", "            for (src, rect) in list.items.iter_mut().filter_map(|item| if let Item::Image { src, rect } = item { Some((src, rect)) } else { None }) {\n                if wanted.backdrop.as_deref() != Some(&**src) { continue; }"),
 ('a title on a page of its own size stays as far down', S, "ed_pdf::Title { level, text, page, y: along(page, y, corner(page).1) }", "ed_pdf::Title { level, text, page, y }"),
 ('a link on a page of its own size stays where it was', S, "        Some((_, by)) => Au((f64::from(length.0.saturating_sub(less.0)) * by).round() as i32),", "        Some(_) => length,"),
 ('a number typed with a bracket is closed by a point', T, "        _ => typed.ends_with(')'),", "        _ => false,"),
 ('an item that joins a list closed by a bracket has a point', T, "        Some(left) if number.is_none() => left.attr(key(BRACKET)) == Some(&AttrValue::Bool(true)),", "        Some(_) if number.is_none() => false,"),
 ('a list of dots keeps a bracket', T, "        } else if !bracket && has {", "        } else if false {"),
 ('blocks picked with bracket items have points', T, ".or_else(|| blocks.iter().find(|node| kind(node).is_some()).cloned());", ";"),
 ('a block put in a bracket list from the bar has a point', T, "        if bracket && !has {", "        if false {"),
 ('a bracket list in a Word file is a list of Word\'s', X, "        if item.bracket {\n            return None;\n        }\n", ""),
 ('a list closed by a bracket does not say so when copied', H, "        match tag.strip_suffix('>').filter(|_| item.bracket) {", "        match tag.strip_suffix('>').filter(|_| false) {"),
 ('a bracket list and one with points are one list when copied', H, "let other = open.last() != Some(&item.counted) || brackets.last() != Some(&item.bracket);", "let other = open.last() != Some(&item.counted);"),
]
