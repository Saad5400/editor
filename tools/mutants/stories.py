"""Bugs planted in the blocks at the head and foot of pages, pictures that float, and Word's heads brought over."""
CMD = 'cargo test -q -p ed-product-clm -p ed-clm-import --test pages --test import'
D = 'plugins/document/src/lib.rs'
G = 'plugins/image/src/lib.rs'
S = 'crates/inline/src/style.rs'
K = 'crates/inline/src/block.rs'
A = 'crates/inline/src/para.rs'
L = 'crates/layout/src/layout.rs'
F = 'crates/layout/src/flow.rs'
P = 'crates/layout/src/paint.rs'
I = 'products/clm/import/src/lib.rs'
MUTANTS = [
 ('a child that is not shown is laid out in the flow', F, '        if cx.layouts.hides(child) {\n            continue;\n        }\n', ''),
 ('the foot is the head', D, 'let kind = kind_id(&Name::new(if head { PAGE_HEAD } else { PAGE_FOOT }));', 'let kind = kind_id(&Name::new(PAGE_HEAD));'),
 ('a head that was taken away is still drawn', D, '.find(|child| child.is_live() && child.kind() == kind)', '.find(|child| child.kind() == kind)'),
 ('the head and the foot are not drawn', D, '            furnish_story(sheet, true, list);\n            furnish_story(sheet, false, list);\n', ''),
 ('the head stands at the top of the sheet', D, 'let top = if head { edge } else { Au(from_bottom) };', 'let top = if head { Au::ZERO } else { Au(from_bottom) };'),
 ('the foot stands where the head does', D, 'let top = if head { edge } else { Au(from_bottom) };', 'let top = edge;'),
 ('the foot ends at the bottom of the sheet', D, 'geometry.height.0.saturating_sub(edge.0).saturating_sub(fragment.size.block.0);', 'geometry.height.0.saturating_sub(fragment.size.block.0);'),
 ('the head starts at the left of the sheet', D, '    let left = if geometry.rtl { geometry.end } else { geometry.start };\n    let from_bottom', '    let left = Au::ZERO;\n    let from_bottom'),
 ('the head starts at the margin where lines start, on any sheet', D, '    let left = if geometry.rtl { geometry.end } else { geometry.start };\n    let from_bottom', '    let left = geometry.start;\n    let from_bottom'),
 ('the distance a head says is not used', D, '    Some((fragment, length(&node, STORY_EDGE, 0, MARGIN).unwrap_or(EDGE)))', '    Some((fragment, EDGE))'),
 ('text at the head does not know the page', D, 'let resources = sheet.resources.clone().with(Arc::new(numbers));', 'let resources = sheet.resources.clone();'),
 ('the head needs no room', D, '        r.room(story_room);\n', ''),
 ('the room is without the gap before the text', D, 'edge.plus(fragment.size.block).plus(STORY_GAP)', 'edge.plus(fragment.size.block)'),
 ('the room at the bottom is that of the head', D, '    (needs(true), needs(false))', '    (needs(true), needs(true))'),
 ('a second head is made', D, '            if story(tx.doc(), head).is_some() {\n                return Ok(Applied::NotApplicable);\n            }\n', ''),
 ('a new head is part of the text', D, "            tx.set_attr(made, attr_key(&Name::new(ed_api::HIDDEN)), Some(AttrValue::Bool(true)))?;\n", ''),
 ('a new head has no text', D, '                tx.insert_text(block, 0, &text, ed_api::model::TextProps::Inherit)?;\n', ''),
 ('a head may be made with any text', D, '                    if text.len() <= LONGEST && !text.chars().any(char::is_control) =>\n', '                    if true =>\n'),
 ('taking the head away takes the foot', D, 'for (command, head) in [(REMOVE_PAGE_HEAD, true), (REMOVE_PAGE_FOOT, false)] {', 'for (command, head) in [(REMOVE_PAGE_HEAD, false), (REMOVE_PAGE_FOOT, false)] {'),
 ('room is taken though it leaves the text too little', L, '        if top.plus(bottom) <= most {\n            (geometry.top, geometry.bottom) = (top, bottom);\n        }', '        (geometry.top, geometry.bottom) = (top, bottom);'),
 ('room asked for is not given', L, '            (top, bottom) = (top.max(above), bottom.max(below));\n', ''),
 ('room asked for replaces a larger margin', L, '            (top, bottom) = (top.max(above), bottom.max(below));', '            (top, bottom) = (above, below);'),
 ('the number of pages is the page', K, 'text.replace("{page}", &self.number.to_string()).replace("{pages}", &self.pages.to_string())', 'text.replace("{page}", &self.number.to_string()).replace("{pages}", &self.number.to_string())'),
 ('the number of the page is written everywhere', K, '                match cx.resources.get::<PageNumbers>() {\n                    Some(numbers) => text.push_str(&numbers.written(run.text())),\n                    None => text.push_str(run.text()),\n                }', '                text.push_str(&PageNumbers { number: 1, pages: 1 }.written(run.text()));'),
 ('a line break draws a glyph', A, 'if cluster.tab || cluster.hidden || self.text.get(cluster.start..cluster.end).is_some_and(unseen)', 'if cluster.tab || cluster.hidden'),
 ('a table is not turned round on a sheet that starts at the right', P, '        if !(rtl && payload.laid_from_start()) {', '        if true {'),
 ('everything is turned round on a sheet that starts at the right', P, '        if !(rtl && payload.laid_from_start()) {', '        if !rtl {'),
 ('turning round forgets how wide a thing is', P, 'Rect { x: Au(far.saturating_sub(rect.x.0).saturating_sub(rect.width.0)), ..rect }', 'Rect { x: Au(far.saturating_sub(rect.x.0)), ..rect }'),
 ('a drawing is taken as a picture', S, 'for kind in ["png", "jpeg", "gif", "webp"] {', 'for kind in ["png", "jpeg", "gif", "webp", "svg+xml"] {'),
 ('a picture inside a document may be of any length', S, '            return written && src.len() <= LONGEST_INSIDE;', '            return written;'),
 ('a picture inside a document may hold anything', S, '            return written && src.len() <= LONGEST_INSIDE;', '            return src.len() <= LONGEST_INSIDE;'),
 ('a picture that is one colour is fetched', G, '            Some(fill) => Shown::Boxed { text: Arc::from(""), fill },', '            Some(_) => Shown::Picture(Arc::clone(src)),'),
 ('a colour may be written with any number of digits', G, 'let digits = src.strip_prefix(FILL).filter(|digits| digits.len() == 8)?;', 'let digits = src.strip_prefix(FILL)?;'),
 ('a picture floats when it says how far across alone', G, '            float: far(X).zip(far(Y)),', '            float: far(X).map(|x| (x, far(Y).unwrap_or(Au::ZERO))),'),
 ('how far a picture floats is not kept', G, '        .with(&far);', ';'),
 ('how far out of range is taken for a picture', G, 'Some(AttrValue::Int(units)) if (-FAR..=FAR).contains(units) => {', 'Some(AttrValue::Int(units)) => {'),
 ('how far stored out of range is taken as it is for a picture', G, 'Some(AttrValue::Int(far)) => i32::try_from((*far).clamp(-FAR, FAR)).ok().map(Au),', 'Some(AttrValue::Int(far)) => i32::try_from(*far).ok().map(Au),'),
 ('the heads Word set are left out', I, '            writer.story(root, kind, story)?;\n', ''),
 ('a head brought over is part of the text', I, '        self.set(holder, ed_api::HIDDEN, AttrValue::Bool(true))?;\n        if let Some(edge)', '        if let Some(edge)'),
 ('the distance Word said is lost', I, '            self.set(holder, document::STORY_EDGE, length(edge))?;\n', ''),
 ('an empty head holds no block', I, '        if place.after.is_none() {\n            self.block(&mut place, paragraph::NODE, &Setting::default())?;\n        }\n        // What stands at the head', '        // What stands at the head'),
 ('the blocks of a head are counted as blocks of text', I, '        self.report.blocks = before;\n', ''),
 ('the number of the page is asked for the old way', I, 'Some(_) => shown.replace("{{PAGE}}", "{page}").replace("{{NUMPAGES}}", "{pages}"),', 'Some(_) => shown,'),
 ('the number of the page is rewritten in the text too', I, '                    let shown = match self.story {\n                        Some(_) => shown.replace("{{PAGE}}", "{page}").replace("{{NUMPAGES}}", "{pages}"),\n                        None => shown,\n                    };', '                    let shown = shown.replace("{{PAGE}}", "{page}").replace("{{NUMPAGES}}", "{pages}");'),
 ('every picture floats from the first block', I, 'let block = picture.get("paragraphIndex").and_then(Value::as_u64).and_then(|at| blocks.get(&at));', 'let block: Option<&NodeId> = None;'),
 ('a picture that cannot be kept is not counted', I, '                self.left_out("a picture at the head or foot of pages (of a kind that cannot be kept)");\n', ''),
 ('any drawing is kept as a colour', I, '            drawing.matches(\'<\').count() == 3 && drawing.contains("<rect ") && drawing.ends_with("</svg>");', '            drawing.contains("<rect ");'),
 ('a drawing without its prefix is no drawing', I, '    if written.starts_with("PHN2Zy") {', '    if src.len() != written.len() {'),
 ('across is from the left for a picture whatever the block', I, '                if rtl { text_area.saturating_sub(units("x")).saturating_sub(wide) } else { units("x") };', '                units("x");'),
 ('how far down a picture stands is lost', I, '                (key(image::Y), Some(AttrValue::Int(units("y")))),', '                (key(image::Y), Some(AttrValue::Int(0))),'),
 ('a table that says it has no lines has them', I, '            self.set(grid, table::LINES, word(table::NO_LINES))?;\n        }\n        // A row is no shorter', '        }\n        // A row is no shorter'),
 ('every table is without lines', I, '        if rows.iter().flatten().all(bare) {', '        if true {'),
 ('a picture in a document cannot be had back', I, '    ed_api::inline::picture_address(src).then(|| unwritten(written)).flatten()', '    None'),
]
