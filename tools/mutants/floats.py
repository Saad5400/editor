"""Bugs planted in fields that float: the object drawn over the page, the field plugin, old floating fields."""
CMD = 'cargo test -q -p ed-product-clm -p ed-clm-import --test pages --test import'
A = 'crates/inline/src/para.rs'
K = 'crates/inline/src/block.rs'
L = 'crates/layout/src/paint.rs'
F = 'plugins/field/src/lib.rs'
I = 'products/clm/import/src/lib.rs'
MUTANTS = [
 ('what floats takes room in its line', K, '            Some(_) => (Au::ZERO, Au::ZERO),\n', '            Some(_) => (drawn.width, drawn.height),\n'),
 ('what floats is drawn in its line too', A, '                if drawn.float.is_none() {\n                    drawn.paint(Au(x.0.saturating_add(seen.x.0)), baseline, list);\n                }', '                drawn.paint(Au(x.0.saturating_add(seen.x.0)), baseline, list);'),
 ('what floats is not drawn', L, '            payload.over(*at, &mut list);\n', ''),
 ('what floats is drawn with every part of its block', A, '        if rows.start != 0 {\n            return;\n        }\n        for drawn in', '        for drawn in'),
 ('what floats stands at the corner of its block', A, 'let from_start = Au(at.x.0.saturating_add(across.0));', 'let from_start = at.x;'),
 ('what floats is across from the left whatever the block', A, '                if self.rtl { from_end } else { from_start },', '                from_start,'),
 ('across from the right forgets the width of the box', A, 'Au(at.x.0.saturating_add(at.width.0).saturating_sub(across.0).saturating_sub(drawn.width.0));', 'Au(at.x.0.saturating_add(at.width.0).saturating_sub(across.0));'),
 ('what floats stands at the top of its block', A, '                Au(at.y.0.saturating_add(down.0)),\n                list,', '                at.y,\n                list,'),
 ('what floats stands at the top of the sheet', A, '                Au(at.y.0.saturating_add(down.0)),\n                list,', '                down,\n                list,'),
 ('a picture that floats is forgotten to float', K, 'Some(Drawn { what: What::Picture(Arc::clone(src)), width, height, float: object.float })', 'Some(Drawn { what: What::Picture(Arc::clone(src)), width, height, float: None })'),
 ('a box that floats is forgotten to float', K, '                    height: height.max(tall),\n                    float: object.float,', '                    height: height.max(tall),\n                    float: None,'),
 ('what floats is drawn under the text', L, '    // What floats is drawn last, over the text of every block.\n    for (fragment, at) in &found {\n        if let Some(payload) = &fragment.payload {\n            payload.over(*at, &mut list);\n        }\n    }\n    list', '    list'),
 ('a field floats when it says how far across alone', F, '        float: far(X).zip(far(Y)),', '        float: far(X).map(|x| (x, far(Y).unwrap_or(Au::ZERO))),'),
 ('across and down are swapped', F, '        float: far(X).zip(far(Y)),', '        float: far(Y).zip(far(X)),'),
 ('how far stored out of range is taken as it is', F, 'Some(AttrValue::Int(far)) => i32::try_from((*far).clamp(-FAR, FAR)).ok().map(Au),', 'Some(AttrValue::Int(far)) => i32::try_from(*far).ok().map(Au),'),
 ('how far out of range is taken by a command', F, 'Some(AttrValue::Int(far)) if (-FAR..=FAR).contains(far) => {', 'Some(AttrValue::Int(far)) => {'),
 ('nothing does not put a field back in its line', F, '            Some(AttrValue::Null) => changes.push((key(prop), None)),\n            Some(AttrValue::Int(far))', '            Some(AttrValue::Int(far))'),
 ('how far down is said as how far across', F, 'for (arg, prop) in [("x", X), ("y", Y)] {', 'for (arg, prop) in [("x", X), ("y", X)] {'),
 ('old fields that floated are left out', I, '    writer.floating(&old)?;\n', ''),
 ('fields on PDF pages float from the first block', I, '        if pages.iter().any(|node| kind_of(node) == "pdfPage") {', '        if false {'),
 ('fields on PDF pages are not counted', I, '                self.left_out("a field on a PDF page");\n', ''),
 ('across is from the left whatever the block', I, 'let across = if rtl { text_area.saturating_sub(far("x")).saturating_sub(wide) } else { far("x") };', 'let across = far("x");'),
 ('across from the right forgets the width of the field', I, 'let across = if rtl { text_area.saturating_sub(far("x")).saturating_sub(wide) } else { far("x") };', 'let across = if rtl { text_area.saturating_sub(far("x")) } else { far("x") };'),
 ('the letters decide whatever the block says', I, 'let rtl = stated.or_else(|| reads_rtl(&self.doc.text(first).unwrap_or_default())).unwrap_or(false);', 'let rtl = reads_rtl(&self.doc.text(first).unwrap_or_default()).unwrap_or(false);'),
 ('the text area is the whole sheet', I, '            .saturating_sub(said(document::MARGIN_START, inch))\n            .saturating_sub(said(document::MARGIN_END, inch));', ';'),
 ('how far down is lost', I, '                (key(field::Y), Some(AttrValue::Int(far("y")))),', '                (key(field::Y), Some(AttrValue::Int(0))),'),
 ('the second field goes before the first', I, '            at = Anchor::Elem(id0, Side::After);\n            self.report.floating', '            self.report.floating'),
 ('fields that float are not counted', I, '            self.report.floating = self.report.floating.saturating_add(1);\n', ''),
]
