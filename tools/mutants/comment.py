"""Bugs planted in comments: written, answered, changed, taken away, told and coloured."""
CMD = 'cargo test -q -p ed-bind-wasm --test session comments_are'
P = 'plugins/comment/src/lib.rs'
W = 'bindings/wasm/src/lib.rs'
MUTANTS = [
 ('a comment that was taken away is told', P, 'doc.ranges_of(kind()).filter(|(_, range)| range.is_live() && said(range).is_some())', 'doc.ranges_of(kind()).filter(|(_, range)| said(range).is_some())'),
 ('who wrote it and its words change places', P, 'Some((who, named(re), text))', 'Some((text, named(re), who))'),
 ('an answer does not say what it answers', P, 'AttrValue::Str(Arc::from(format!("{who}\\n{}\\n{text}", re.map(name).unwrap_or_default())))', 'AttrValue::Str(Arc::from(format!("{who}\\n\\n{text}")))'),
 ('asked for one, all are told', P, 'if only.is_some_and(|only| only != Some(id) && only != re) {', 'if false {'),
 ('asked for one, its answers are left out', P, 'if only.is_some_and(|only| only != Some(id) && only != re) {', 'if only.is_some_and(|only| only != Some(id)) {'),
 ('what a comment is about is its whole block', P, 'let first = usize::try_from(start.offset).ok()?;', 'let first = 0;'),
 ('what a comment is about runs to the end of its block', P, 'let last = if end.container == start.container { usize::try_from(end.offset).ok()? } else { units.len() };', 'let last = units.len();'),
 ('a comment is told at the start of its block', P, 'let at = doc.anchor_offset(&range.start).map(|at| (at.container, at.offset));', 'let at = doc.anchor_offset(&range.start).map(|at| (at.container, 0));'),
 ('a comment of spaces is written', P, 'let fits = text.len() <= most && (may_be_empty || !text.trim().is_empty());', 'let fits = text.len() <= most;'),
 ('a name with a line end in it is taken', P, "let plain = text.chars().all(|c| !c.is_control() || (key == \"text\" && matches!(c, '\\n' | '\\t')));", 'let plain = true;'),
 ('a comment may not have two lines', P, "(key == \"text\" && matches!(c, '\\n' | '\\t'))", 'false'),
 ('with nothing picked a comment is about the first letter', P, 'let picked: Vec<_> = tx.spans().into_iter().filter(|(_, from, to)| to > from).collect();', 'let picked: Vec<_> = tx.spans().into_iter().map(|(node, from, to)| (node, from, to.max(from.saturating_add(1)))).collect();'),
 ('a comment is about its first block only', P, '(picked.first().copied(), picked.last().copied())', '(picked.first().copied(), picked.first().copied())'),
 ('an answer to an answer answers the answer', P, 'let re = said(range).and_then(|(_, re, _)| re).unwrap_or(first);', 'let re = first;'),
 ('an answer is written by nobody', P, 'data: Some(kept(who, Some(re), text)) })?;', 'data: Some(kept("", Some(re), text)) })?;'),
 ('the same words again are a change', P, '    if old == text {\n        return Ok(Applied::NotApplicable);\n    }\n', ''),
 ('changed words lose who wrote them', P, 'let data = Some(kept(who, re, text));', 'let data = Some(kept("", re, text));'),
 ('a comment is taken away without its answers', P, 'for one in core::iter::once(id).chain(answers.map(|(answer, _)| answer)) {', 'for one in core::iter::once(id).chain(answers.map(|(answer, _)| answer).take(0)) {'),
 ('a comment that is gone is answered', P, '.filter(|range| range.kind == kind() && range.is_live())', '.filter(|range| range.kind == kind())'),
 ('answers lay a colour of their own', P, 'let first = standing(doc).filter(|(_, range)| said(range).is_some_and(|(_, re, _)| re.is_none()));', 'let first = standing(doc);'),
 ('nothing is laid behind what a comment is about', P, 'first.map(|(_, range)| (range.start, range.end, ABOUT)).collect()', 'first.take(0).map(|(_, range)| (range.start, range.end, ABOUT)).collect()'),
 ("what the plugins ask for is not laid", W, '        self.view.set_marked(LAID_OVER, over.collect());', '        self.view.set_marked(LAID_OVER, Vec::new());'),
 ('a document opened with comments shows none until it changes', W, '        session.mark_suggested();\n        Ok(session)', '        Ok(session)'),
]
