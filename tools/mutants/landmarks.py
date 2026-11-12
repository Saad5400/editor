"""Bugs planted in the links and the outline of the PDF file. Checked on the pages and from outside:
`cargo xtask pdf-test`."""
CMD = 'cargo test -q -p ed-product-clm --test pages links_and_titles && cargo xtask pdf-test'
A = 'crates/api/src/prose.rs'
P = 'crates/pdf/src/lib.rs'
MUTANTS = [
 ('no text leads anywhere in the file', P, '        for link in marks.links.iter().filter(|link| link.page == number) {', '        for link in marks.links.iter().filter(|_| false) {'),
 ('every link is on every page', P, '        for link in marks.links.iter().filter(|link| link.page == number) {', '        for link in marks.links.iter() {'),
 ('a link is where its box would be with its corner at the top left of the sheet', P, 'let Some(rect) = Rect::from_xywh(pt(at.x), pt(at.y), size.0, size.1) else { continue };', 'let Some(rect) = Rect::from_xywh(0.0, 0.0, size.0, size.1) else { continue };'),
 ('no title is listed', P, '    if !shown.is_empty() {', '    if false {'),
 ('a title leads to the top of its page', P, 'XyzDestination::new(title.page, Point::from_xy(0.0, pt(title.y)))', 'XyzDestination::new(title.page, Point::from_xy(0.0, 0.0))'),
 ('a title leads to the page after its own', P, 'XyzDestination::new(title.page, Point::from_xy(0.0, pt(title.y)))', 'XyzDestination::new(title.page.saturating_add(1), Point::from_xy(0.0, pt(title.y)))'),
 ('a link covers its whole block', A, 'for rect in ed_layout::cover(page, &geometry, id, from, to) {', 'for rect in ed_layout::cover(page, &geometry, id, 0, u64::MAX) {'),
 ('a link is found one run late', A, '                at = end;\n            }\n            for (from, to, address) in stretches {', '            }\n            for (from, to, address) in stretches {'),
 ('an empty title is listed and a full one is not', A, 'pages.frame(id).filter(|_| !text.trim().is_empty())', 'pages.frame(id).filter(|_| text.trim().is_empty())'),
 ('every block is a title', A, 'if let Some(level) = self.said().titles.iter().find_map(|title| title(&node)) {\n                let text = doc.text(id).unwrap_or_default();', 'if let Some(level) = self.said().titles.iter().find_map(|title| title(&node)).or(Some(1)) {\n                let text = doc.text(id).unwrap_or_default();'),
]
