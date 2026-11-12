"""Bugs planted in what stands on every page outside the flow — the blocks at the head and the foot —
being clicked and written in where it stands."""
CMD = 'cargo test -q -p ed-product-clm -p ed-bind-wasm --test pages --test session'
D = 'plugins/document/src/lib.rs'
P = 'crates/layout/src/pages.rs'
A = 'crates/layout/src/paint.rs'
V = 'crates/engine/src/view.rs'
T = 'crates/api/src/tx.rs'
MUTANTS = [
 ('nothing stands on every page', P, '            if doc.node(id).is_some_and(|found| self.layouts.hides(&found)) {\n                return true;\n            }\n            above = doc.parent_of(id);', '            above = doc.parent_of(id);'),
 ('only what itself is not shown stands on every page', P, '                return true;\n            }\n            above = doc.parent_of(id);', '                return true;\n            }\n            above = None;'),
 ('what stands on every page is looked for on the first', P, '        if self.everywhere(node) {\n            return 0..self.pages.len();\n        }', '        if self.everywhere(node) {\n            return 0..self.pages.len().min(1);\n        }'),
 ('a caret is looked for from the first page whatever page the user is at', P, 'let later = on.clone().filter(|number| *number >= first);\n        let earlier = on.filter(|number| *number < first);', 'let later = on.clone().filter(|_| true);\n        let earlier = on.filter(|_| false);'),
 ('a caret is not looked for on the pages before', P, '        later.chain(earlier).find_map(|number| {', '        later.find_map(|number| {'),
 ('what stands outside the flow is not made with a page', P, '            page.stood = self.stood_on(&doc, number, number);\n', ''),
 ('every page shows what stands on the first', P, '''        for number in 0..pages {
            let stood = self.stood_on(doc, number.saturating_add(1), pages);
            if let Some(page) = self.pages.get_mut(number) {
                page.stood = stood;
            }
        }
        let shown =''', '''        for number in 0..pages {
            let stood = self.stood_on(doc, 1, pages);
            if let Some(page) = self.pages.get_mut(number) {
                page.stood = stood;
            }
        }
        let shown ='''),
 ('what stands outside the flow is not laid again when it changes', P, '        if outside(doc) != outside(&old) {', '        if false {'),
 ('what stands outside the flow is not drawn', A, '    for stood in &page.stood {\n        found.extend(boxes_of(&stood.fragment, stood.x, stood.y, geometry.rtl));\n    }\n    found', '    found'),
 ('a point at the head belongs with the flow', A, '        if inside {\n            return boxes_of(&stood.fragment, stood.x, stood.y, geometry.rtl);\n        }', ''),
 ('a point under the head, anywhere down the page, belongs with the head', A, 'outside(x, stood.x, size.inline) == 0 && outside(y, stood.y, size.block) == 0;', 'outside(x, stood.x, size.inline) == 0;'),
 ('a click does not say which page the user is at', V, '        self.goal = None;\n        self.at_page = page;\n        found.is_some_and(|at| self.select(at, extend))', '        self.goal = None;\n        found.is_some_and(|at| self.select(at, extend))'),
 ('a caret at the head is found before its page is made', V, '''        while self.pages.pages().len() <= self.at_page && self.pages.everywhere(at.node) {
            if self.pages.run(1) {
                break;
            }
        }
''', ''),
 ('a caret is looked for from the first page', V, 'if let Some(found) = self.pages.caret_from(at, self.at_page) {', 'if let Some(found) = self.pages.caret_from(at, 0) {'),
 ('a place at the head is among the text of the document', T, '    let Some(top) = top else {\n        return text_nodes(doc);\n    };', '    let Some(_top) = top.filter(|_| false) else {\n        return text_nodes(doc);\n    };\n    let top = doc.root().id();'),
 ('the first block not shown above a node is passed over', T, 'while let Some(id) = top.filter(|id| !doc.node(*id).is_some_and(|found| is_hidden(&found))) {', 'while let Some(id) = top.filter(|id| doc.parent_of(*id).is_some()) {'),
 ('the foot stands where the head does', D, 'let top = if head { edge } else { Au(from_bottom) };', 'let top = edge;'),
 ('on a sheet from the right the head starts at the wrong margin', D, '    let left = if geometry.rtl { geometry.end } else { geometry.start };\n    let from_bottom', '    let left = geometry.start;\n    let from_bottom'),
 ("the foot's height is not counted from the bottom", D, 'geometry.height.0.saturating_sub(edge.0).saturating_sub(fragment.size.block.0);', 'geometry.height.0.saturating_sub(edge.0);'),
 ('the head is laid without the number of its page', D, 'let resources = sheet.resources.clone().with(Arc::new(numbers));', 'let resources = sheet.resources.clone();'),
]
