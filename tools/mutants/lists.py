"""Bugs planted in lists: labels worked out from the blocks before, drawn beside the text, kept right
across pages; the first chance at a command; what stays with the first half of a split block."""
CMD = 'cargo test -q -p ed-product-clm -p ed-engine --test pages --test layout'
L = 'crates/layout/src/layout.rs'
C = 'crates/layout/src/cache.rs'
P = 'crates/layout/src/pages.rs'
A = 'crates/inline/src/para.rs'
K = 'crates/inline/src/block.rs'
R = 'crates/api/src/registry.rs'
G = 'plugins/editing/src/lib.rs'
T = 'plugins/list/src/lib.rs'
Q = 'plugins/paragraph/src/lib.rs'
MUTANTS = [
 ('the later labeller has the last word', L, 'labels.entry(child.id()).or_insert(label);', 'labels.insert(child.id(), label);'),
 ('deleted blocks are counted', L, '                        .filter(|child| child.is_live())\n                        .collect();\n                    for labeller', '                        .collect();\n                    for labeller'),
 ('blocks inside blocks are not labelled', L, '                    waiting.extend(shown);\n', ''),
 ('a fragment kept under one label is used under another', C, 'let whole = entry.whole.as_ref().filter(|(under, _)| under.as_ref() == label);', 'let whole = entry.whole.as_ref();'),
 ('a fragment is never kept whole', C, '            entry.whole = Some((label, Arc::clone(whole)));', '            entry.whole = None;'),
 ('new labels do not make pages again', P, '        if let Some(first) = relabelled {\n            self.pages.truncate(first);', '        if let Some(first) = relabelled.filter(|_| false) {\n            self.pages.truncate(first);'),
 ('old pages are taken over after new labels', P, '            self.pages.truncate(first);\n            self.tail = None;', '            self.pages.truncate(first);'),
 ('labels that went are not looked at', P, 'gone.chain(come).filter(known)', 'come.filter(known)'),
 ('labels that came are not looked at', P, 'gone.chain(come).filter(known)', 'gone.filter(known)'),
 ('pages are made again from the last relabelled node', P, '.map(|node| self.pages_of(node).start).min()', '.map(|node| self.pages_of(node).start).max()'),
 ('pages are made again from after the relabelled node', P, '.map(|node| self.pages_of(node).start).min()', '.map(|node| self.pages_of(node).end).min()'),
 ('the labels of the old document are kept', P, '        self.labels = labels;\n        let Some(old)', '        let Some(old)'),
 ('a label is drawn on every part', K, 'let text = cx.label(node.id()).filter(|_| first == 0).cloned();', 'let text = cx.label(node.id()).cloned();'),
 ('a label is read from the left in every block', K, 'let block = BlockStyle { base: if rtl { Base::Rtl } else { Base::Ltr }, ..BlockStyle::default() };', 'let block = BlockStyle { base: Base::Ltr, ..BlockStyle::default() };'),
 ('a label is set in the default look', K, '        let start = self.styles.node_text(node, &self.text);\n        let mut looks = Looks {\n            fonts: cx.resources.get::<Fonts>(),\n            made: Vec::new(),\n            spans: Vec::new(),\n            paints: Vec::new(),\n        };\n        looks.push(&start, text.len());', '        let start = self.text.clone();\n        let mut looks = Looks {\n            fonts: cx.resources.get::<Fonts>(),\n            made: Vec::new(),\n            spans: Vec::new(),\n            paints: Vec::new(),\n        };\n        looks.push(&start, text.len());'),
 ('a label stands on the left in every block', A, '        let x = if self.rtl {\n            at.x.plus(at.width).minus(self.lead).plus(LABEL_GAP)', '        let x = if false {\n            at.x.plus(at.width).minus(self.lead).plus(LABEL_GAP)'),
 ('a label touches its text', A, 'at.x.plus(self.lead).minus(LABEL_GAP).minus(row.line.width)', 'at.x.plus(self.lead).minus(row.line.width)'),
 ('a label starts where its text starts', A, 'at.x.plus(self.lead).minus(LABEL_GAP).minus(row.line.width)', 'at.x.plus(self.lead).minus(LABEL_GAP)'),
 ('a label sits at the top of the box', A, 'label.paint_row(row, x, at.y.plus(first.baseline), list);', 'label.paint_row(row, x, at.y, list);'),
 ('the lead is that of later lines', A, 'let (rtl, lead) = (setting.rtl, setting.lead(true));', 'let (rtl, lead) = (setting.rtl, setting.lead(false));'),
 ('a label is not drawn', A, '        if let Some(label) = &self.label {\n            self.para.paint_label(label, at, list);\n        }\n', ''),
 ('a first chance is taken by every command', R, 'build.firsts.iter().filter(|(of, _)| of == name).map(|(_, run)| Arc::clone(run)).collect();', 'build.firsts.iter().map(|(_, run)| Arc::clone(run)).collect();'),
 ('after a first chance the command runs too', R, "                    if first(tx, args)? == crate::Applied::Yes {\n                        return Ok(crate::Applied::Yes);\n                    }", "                    first(tx, args)?;"),
 ('nothing stays with the first half', G, '            for key in stay {\n                tx.set_attr(new, key, None)?;\n            }\n', ''),
 ('everything stays with the first half', G, 'made.attrs().filter(|(key, ..)| schema.stays_at_split(*key)).map(|(key, ..)| key).collect()', 'made.attrs().map(|(key, ..)| key).collect()'),
 ('a page break goes to both halves', Q, '        r.stays_at_split(&Name::new(PAGE_BREAK));\n', ''),
 ('the number to start from goes to both halves', T, '        r.stays_at_split(&Name::new(START));\n', ''),
 ('a kind nobody knows is a list', T, '    KINDS.into_iter().find(|kind| *kind == &**found)', '    Some(KINDS.into_iter().find(|kind| *kind == &**found).unwrap_or(DECIMAL))'),
 ('a level past the deepest is kept', T, 'usize::try_from((*level).clamp(0, DEEPEST)).unwrap_or(0)', 'usize::try_from((*level).max(0)).unwrap_or(0)'),
 ('letters start at the second', T, 'let digit = n.saturating_sub(1).rem_euclid(base);', 'let digit = n.rem_euclid(base);'),
 ('after the last letter comes the first alone', T, '        n = n.saturating_sub(1).div_euclid(base);', '        n = 0;'),
 ('four is written with four strokes', T, '    (4, "iv"),', '    (4, "iiii"),'),
 ('deeper levels count on under a new item', T, '        for deeper in counts.iter_mut().skip(level.saturating_add(1)) {\n            *deeper = 0;\n        }\n', ''),
 ('signs count', T, '        if kind == BULLET {\n            return Some(Arc::from(if level.is_multiple_of(2) { "•" } else { "–" }));\n        }\n', ''),
 ('every sign is the same', T, 'if level.is_multiple_of(2) { "•" } else { "–" }', '"•"'),
 ('a start is added to the count', T, 'Some(AttrValue::Int(start)) => u64::try_from((*start).max(1)).unwrap_or(1),', 'Some(AttrValue::Int(start)) => count.saturating_add(u64::try_from((*start).max(1)).unwrap_or(1)),'),
 ('a start below one is taken', T, 'u64::try_from((*start).max(1)).unwrap_or(1)', 'u64::try_from(*start).unwrap_or(0)'),
 ('a legal number leaves out the level above', T, 'counts.iter().take(level.saturating_add(1))', 'counts.iter().skip(1).take(level)'),
 ('a level skipped is written as nought', T, 'map(|n| (*n).max(1).to_string())', 'map(|n| n.to_string())'),
 ('a list chosen again stays', T, '    if kind(&node) == Some(asked) {\n        leave(tx, node.id())?;\n        return Ok(Applied::Yes);\n    }\n', ''),
 ('every new item starts a list', T, '    if kind(&node).is_none() && !joins {', '    if kind(&node).is_none() {'),
 ('a change of kind starts the count again', T, '    if kind(&node).is_none() && !joins {', '    if !joins {'),
 ('no new item starts a list', T, '    if kind(&node).is_none() && !joins {', '    if false {'),
 ('leaving a list keeps the level', T, '    for name in [LIST, LEVEL, START] {\n        tx.set_attr(node, key(name), None)?;', '    for name in [LIST, START] {\n        tx.set_attr(node, key(name), None)?;'),
 ('leaving a list keeps the start', T, '    for name in [LIST, LEVEL, START] {\n        tx.set_attr(node, key(name), None)?;', '    for name in [LIST, LEVEL] {\n        tx.set_attr(node, key(name), None)?;'),
 ('an item goes deeper than the deepest', T, '    if next > DEEPEST {\n        return Ok(Applied::NotApplicable);\n    }\n', ''),
 ('the top level stays in the list', T, '    if next < 0 {\n        leave(tx, node.id())?;\n        return Ok(Applied::Yes);\n    }\n', '    if next < 0 {\n        return Ok(Applied::NotApplicable);\n    }\n'),
 ('a plain block moves by levels', T, 'let Some(node) = block(tx).filter(|node| kind(node).is_some()) else {\n        return Ok(Applied::NotApplicable);\n    };\n    let now', 'let Some(node) = block(tx) else {\n        return Ok(Applied::NotApplicable);\n    };\n    let now'),
 ('each level is no further in', T, 'let steps = i32::try_from(level(node)).unwrap_or(0).saturating_add(1);', 'let steps = 1;'),
 ('the block own indent is lost in a list', T, 'style.indent_start = style.indent_start.plus(Au(STEP.0.saturating_mul(steps)));', 'style.indent_start = Au(STEP.0.saturating_mul(steps));'),
 ('a start of nought is taken', T, 'Some(AttrValue::Int(value)) if *value >= 1 => Some(AttrValue::Int(*value)),', 'Some(AttrValue::Int(value)) => Some(AttrValue::Int(*value)),'),
 ('an item with text ends the list at its start', T, 'let fits = from == 0 && to == 0 && (!empty || tx.doc().text_len(node) == Some(0));', 'let fits = from == 0 && to == 0;'),
 ('erasing anywhere in an item takes its label', T, 'let fits = from == 0 && to == 0 && (!empty || tx.doc().text_len(node) == Some(0));', 'let fits = from == to && (!empty || tx.doc().text_len(node) == Some(0));'),
 ('erasing picked text from the start takes the label', T, 'let fits = from == 0 && to == 0 && (!empty || tx.doc().text_len(node) == Some(0));', 'let fits = from == 0 && (!empty || tx.doc().text_len(node) == Some(0));'),
 ('an empty item leaves the list at once', T, '            Some(_) => shift(tx, -1),', '            Some(node) => leave(tx, node.id()).map(|()| Applied::Yes),'),
]
