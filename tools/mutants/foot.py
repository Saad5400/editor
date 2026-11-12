"""Bugs planted in notes set at the foot of their page."""
CMD = 'cargo test -q -p ed-product-clm --test pages -- notes_stand_at_the_foot a_note_is_a_number'
G = 'crates/layout/src/pages.rs'
F = 'crates/layout/src/flow.rs'
P = 'crates/layout/src/paint.rs'
N = 'plugins/note/src/lib.rs'
MUTANTS = [
 ('the blocks set at a foot are in the flow too', F, "        if cx.layouts.hides(child) || cx.aside.contains(&child.id()) {", "        if cx.layouts.hides(child) {"),
 ('the page is not made shorter for its notes', G, "            (set, token_out) = columns(&mut cx, body.block.minus(kept));", "            (set, token_out) = columns(&mut cx, body.block);"),
 ('every note stands on every page', G, "            for node in asides.iter().filter(|aside| shown(aside.at)).flat_map(|aside| &aside.nodes) {", "            for node in asides.iter().flat_map(|aside| &aside.nodes) {"),
 ('the notes stand at the top of the text', G, "        let notes = stacked(laid, left, self.geometry.top.plus(body.block).minus(tall));", "        let notes = stacked(laid, left, self.geometry.top);"),
 ('words written in a note leave the pages as they were', G, "        if turned {\n            self.forget_pages();\n            return;\n        }", ""),
 ('a click on a note is a click on the text', P, "fn around<'a>(page: &'a Page, geometry: &Geometry, x: Au, y: Au) -> Vec<(&'a Fragment, Rect)> {\n    for stood in page.stood.iter().chain(&page.notes) {", "fn around<'a>(page: &'a Page, geometry: &Geometry, x: Au, y: Au) -> Vec<(&'a Fragment, Rect)> {\n    for stood in page.stood.iter() {"),
 ('no line is drawn over the notes', P, "        list.push(Item::Fill { rect, color: ed_display::Color(0x8686_86FF) });", ""),
 ('the notes are at the foot whatever the document says', N, "            if !at_foot(doc) {\n                return Vec::new();\n            }\n            let Body::Blocks(children)", "            let Body::Blocks(children)"),
 ('any place asked for is the foot', N, "                Some(AttrValue::Str(said)) if &**said == FOOT => Some(AttrValue::Str(Arc::clone(said))),", "                Some(AttrValue::Str(said)) => Some(AttrValue::Str(Arc::clone(said))),"),
]
