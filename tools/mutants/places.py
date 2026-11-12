"""Bugs planted in where the objects of the text stand, and in telling the application."""
CMD = 'cargo test -q -p ed-bind-wasm -p ed-product-clm --test session --test pages'
P = 'crates/inline/src/para.rs'
L = 'crates/layout/src/paint.rs'
G = 'crates/layout/src/pages.rs'
W = 'bindings/wasm/src/lib.rs'
F = 'plugins/field/src/lib.rs'
MUTANTS = [
 ('an object in a line is said to stand at the start of its block', P, 'let x = Au(at.x.0.saturating_add(row.x.0).saturating_add(seen.x.0));\n                let rect', 'let x = Au(at.x.0.saturating_add(row.x.0));\n                let rect'),
 ('the place forgets where the line starts', P, 'let x = Au(at.x.0.saturating_add(row.x.0).saturating_add(seen.x.0));\n                let rect', 'let x = Au(at.x.0.saturating_add(seen.x.0));\n                let rect'),
 ('an object is said to stand on its baseline', P, 'let rect = Rect { x, y: drawn.top(baseline), width: drawn.width, height: drawn.height };', 'let rect = Rect { x, y: baseline, width: drawn.width, height: drawn.height };'),
 ('every line is said to be the first', P, 'let baseline = at.y.plus(row.top.minus(first_top)).plus(row.baseline);\n            for seen in &row.line.seen {\n                let Some(cluster) = self.shaped.clusters.get(seen.cluster) else { continue };\n                let Some(drawn)', 'let baseline = at.y.plus(row.baseline);\n            for seen in &row.line.seen {\n                let Some(cluster) = self.shaped.clusters.get(seen.cluster) else { continue };\n                let Some(drawn)'),
 ('what floats is also said to stand in its line', P, 'let Some(drawn) = object(cluster.start).filter(|drawn| drawn.float.is_none()) else {', 'let Some(drawn) = object(cluster.start) else {'),
 ('what floats is said with every piece of its block', P, '''        if rows.start != 0 {
            return;
        }
        for cluster in &self.shaped.clusters {''', '''        for cluster in &self.shaped.clusters {'''),
 ('what floats is not said', P, '''                found.push((
                    self.units(cluster.start),
                    Rect { x, y, width: drawn.width, height: drawn.height },
                ));''', ''),
 ('the offset said is in bytes', P, 'found.push((self.units(cluster.start), rect));', 'found.push((u64::try_from(cluster.start).unwrap_or(u64::MAX), rect));'),
 ('the width said is the height', P, 'let rect = Rect { x, y: drawn.top(baseline), width: drawn.width, height: drawn.height };', 'let rect = Rect { x, y: drawn.top(baseline), width: drawn.height, height: drawn.height };'),
 ('what floats from the right is said from the left', P, 'Some((if self.rtl { from_end } else { from_start }, Au(at.y.0.saturating_add(down.0))))', 'Some((from_start, Au(at.y.0.saturating_add(down.0))))'),
 ('the pieces of text say nothing of objects', P, '        self.para.objects(&self.rows, at, found);\n', ''),
 ('any object of the block is the one asked for', L, 'found.into_iter().find(|(at, _)| *at == offset).map(|(_, rect)| rect)', 'found.into_iter().next().map(|(_, rect)| rect)'),
 ('objects of other blocks are looked at', L, '''        if let (true, Some(payload)) = (fragment.node == node, &fragment.payload) {
            payload.objects(at, &mut found);''', '''        if let Some(payload) = &fragment.payload {
            payload.objects(at, &mut found);'''),
 ('the page said is the first of the block', G, '''            let found = crate::paint::object(self.pages.get(number)?, &self.geometry, node, offset)?;
            Some((number, found))''', '''            let found = crate::paint::object(self.pages.get(number)?, &self.geometry, node, offset)?;
            Some((self.pages_of(node).start, found))'''),
 ('the place is not told', W, 'let stands = record.at.and_then(|(node, offset)| self.view.pages().object(node, offset));', 'let stands = record.at.and_then(|(node, offset)| self.view.pages().object(node, offset)).filter(|_| false);'),
 ('the page is told one too many', W, 'said = said.with("page", AttrValue::Int(i64::try_from(page).unwrap_or(i64::MAX)));', 'said = said.with("page", AttrValue::Int(i64::try_from(page).unwrap_or(i64::MAX).saturating_add(1)));'),
 ('how far down is told as how far across', W, '("x", rect.x), ("y", rect.y)', '("x", rect.x), ("y", rect.x)'),
 ('the height is told as the width', W, '("width", rect.width), ("height", rect.height)', '("width", rect.width), ("height", rect.width)'),
 ('a field says no place', F, 'found.push(Told { said: field, at: Some((node, at)) });', 'found.push(Told { said: field, at: None });'),
 ('a field says the start of its block', F, 'found.push(Told { said: field, at: Some((node, at)) });', 'found.push(Told { said: field, at: Some((node, 0)) });'),
 ('a field says the end of its character', F, 'found.push(Told { said: field, at: Some((node, at)) });', 'found.push(Told { said: field, at: Some((node, end)) });'),
]
