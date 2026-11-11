"""Bugs planted in the sheet a document asks for."""
CMD = 'cargo test -q -p ed-product-clm -p ed-bind-wasm --test pages --test session'
L = 'crates/layout/src/layout.rs'
P = 'crates/layout/src/pages.rs'
D = 'plugins/document/src/lib.rs'
B = 'bindings/wasm/src/lib.rs'
MUTANTS = [
 ('the document is not asked for its sheet', L, 'self.sheets.iter().fold(otherwise, |geometry, sheet| sheet(doc, geometry))', 'otherwise'),
 ('a sheet set from outside overrides the document', P, '        self.base = geometry;\n        self.on_sheet();', '        self.base = geometry;\n        if geometry != self.geometry {\n            self.geometry = geometry;\n            self.forget_pages();\n        }'),
 ('a sheet set from outside is forgotten', P, '        self.base = geometry;\n        self.on_sheet();', '        self.on_sheet();'),
 ('pages stay when the sheet changes', P, '        if geometry != self.geometry {\n            self.geometry = geometry;\n            self.forget_pages();\n        }\n    }\n\n    /// Change the policy', '        if geometry != self.geometry {\n            self.geometry = geometry;\n        }\n    }\n\n    /// Change the policy'),
 ('a new version of the document keeps the old sheet', P, '        self.on_sheet();\n        let Some(old) = old else {', '        let Some(old) = old else {'),
 ('a length below the least is taken as it is', D, 'Some(AttrValue::Int(value)) => i32::try_from((*value).clamp(least, most)).ok().map(Au),', 'Some(AttrValue::Int(value)) => i32::try_from((*value).min(most)).ok().map(Au),'),
 ('a length above the most is dropped', D, 'Some(AttrValue::Int(value)) => i32::try_from((*value).clamp(least, most)).ok().map(Au),', 'Some(AttrValue::Int(value)) => i32::try_from((*value).max(least)).ok().map(Au),'),
 ('margins may take the whole sheet', D, '    if first.plus(second) <= most {\n        return (first, second);\n    }\n    let half = Au(most.0.div_euclid(2));\n    (half, half)', '    (first, second)'),
 ('margins that fit are halved too', D, '    if first.plus(second) <= most {\n        return (first, second);\n    }\n', ''),
 ('margins leave no room', D, 'let most = whole.minus(ROOM).max(Au::ZERO);', 'let most = whole;'),
 ('the height is read from the width', D, 'side(PAGE_HEIGHT, otherwise.height)', 'side(PAGE_WIDTH, otherwise.height)'),
 ('the bottom margin is the top one', D, 'margin(MARGIN_BOTTOM, otherwise.bottom)', 'margin(MARGIN_TOP, otherwise.bottom)'),
 ('side margins are fitted to the height', D, 'margin(MARGIN_END, otherwise.end), width);', 'margin(MARGIN_END, otherwise.end), height);'),
 ('top and bottom margins are fitted to the width', D, 'margin(MARGIN_BOTTOM, otherwise.bottom), height);', 'margin(MARGIN_BOTTOM, otherwise.bottom), width);'),
 ('the two side margins are swapped', D, 'fitted(margin(MARGIN_START, otherwise.start), margin(MARGIN_END, otherwise.end), width);', 'fitted(margin(MARGIN_END, otherwise.start), margin(MARGIN_START, otherwise.end), width);'),
 ('any word turns the sheet round', D, 'Some(AttrValue::Str(dir)) if &**dir == "rtl" => true,', 'Some(AttrValue::Str(_)) => true,'),
 ('a sheet said to start at the left follows the outside', D, '        Some(AttrValue::Str(dir)) if &**dir == "ltr" => false,\n', ''),
 ('a margin may be as large as a side', D, 'let (least, most) = if name.starts_with("page") { SIDE } else { (0, MARGIN) };', 'let (least, most) = if name.starts_with("page") { SIDE } else { (0, SIDE.1) };'),
 ('a side may be nothing', D, 'let (least, most) = if name.starts_with("page") { SIDE } else { (0, MARGIN) };', 'let (least, most) = (0, if name.starts_with("page") { SIDE.1 } else { MARGIN });'),
 ('a length of the wrong kind is skipped', D, "                    Some(_) => return Err(CommandError::BadArg(Arc::from(name))),\n                };\n                changes.push((name, value));", "                    Some(_) => continue,\n                };\n                changes.push((name, value));"),
 ('a setting cannot be taken away', D, '                    Some(AttrValue::Null) => None,\n                    Some(AttrValue::Int(value)) if (least..=most)', '                    Some(AttrValue::Null) => continue,\n                    Some(AttrValue::Int(value)) if (least..=most)'),
 ('any word is taken for a direction', D, 'Some(AttrValue::Str(dir)) if matches!(&**dir, "ltr" | "rtl") => {', 'Some(AttrValue::Str(dir)) => {'),
 ('a direction of the wrong kind is skipped', D, '                Some(_) => return Err(CommandError::BadArg(Arc::from(PAGE_DIRECTION))),', '                Some(_) => {}'),
 ('the reply says the sheet set from outside', B, '        let sheet = pages.geometry();\n        out.au(sheet.width);\n        out.au(sheet.height);', '        let sheet = a4();\n        out.au(sheet.width);\n        out.au(sheet.height);'),
 ('the reply swaps width and height', B, '        out.au(sheet.width);\n        out.au(sheet.height);', '        out.au(sheet.height);\n        out.au(sheet.width);'),
]
