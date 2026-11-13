"""Bugs planted in where what floated over the old pages lands: the page it stood on, the block it floats from, the side its place is counted from."""
CMD = 'cargo test -q -p ed-clm-import --test import'
I = 'products/clm/import/src/lib.rs'
MUTANTS = [
 ('the gaps between the old pages are forgotten', I, "    let step = page.1 + OLD_GAP;", "    let step = page.1;"),
 ('pages on their side are as tall as the others', I, "    if lying { (1123.0, 794.0) } else { (794.0, 1123.0) }", "    (794.0, 1123.0)"),
 ('the page the old editor wrote is passed over', I, "    if let (Some(number), Some(across), Some(down)) = (sent, said(\"relativeXPct\"), said(\"relativeYPct\")) {", "    if let (Some(number), Some(across), Some(down)) = (sent.filter(|_| false), said(\"relativeXPct\"), said(\"relativeYPct\")) {"),
 ('the page written is counted from nought', I, "        let number = usize::try_from(number.saturating_sub(1)).unwrap_or(usize::MAX);", "        let number = usize::try_from(number).unwrap_or(usize::MAX);"),
 ('it floats from the first block of its page', I, "            let (block, _, frame) = above.or_else(|| on_page().next()).or_else(before)?;", "            let (block, _, frame) = on_page().next().or_else(before)?;"),
 ('how far down is from the page, not the block', I, "            Some((*block, held(across), held(y.saturating_sub(top))))", "            Some((*block, held(across), held(y)))"),
 ('a block from the right counts from its left', I, "            let across = if rtl_of(*block) {", "            let across = if false {"),
 ('fields kept in the text are placed by the page', I, "            let place = stood_on(old_field, page).filter(|_| at < older);", "            let place = stood_on(old_field, page);"),
 ('things float in the order they came, turned round', I, "            let at = self.floated.get(&block).copied().unwrap_or(Anchor::Start(block));\n            self.apply(&Op::InsertText { id0, at, text, props: TextProps::Set(props) })?;\n            self.floated.insert(block, Anchor::Elem(id0, Side::After));\n            self.report.floating = self.report.floating.saturating_add(1);\n        }\n        self.floating_pictures", "            let at = Anchor::Start(block);\n            self.apply(&Op::InsertText { id0, at, text, props: TextProps::Set(props) })?;\n            self.report.floating = self.report.floating.saturating_add(1);\n        }\n        self.floating_pictures"),
]
