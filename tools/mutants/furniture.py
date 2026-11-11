"""Bugs planted in the lines at the head and foot of every page."""
CMD = 'cargo test -q -p ed-product-clm -p ed-bind-wasm --test pages --test session'
D = 'plugins/document/src/lib.rs'
P = 'crates/layout/src/pages.rs'
L = 'crates/layout/src/layout.rs'
MUTANTS = [
 ('pages are numbered from nought', P, '                number: page.saturating_add(1),', '                number: page,'),
 ('every page is said to be the last', P, '                number: page.saturating_add(1),', '                number: self.pages.len(),'),
 ('what stands on every page is not drawn', P, '            self.layouts.furniture(&sheet, &mut list);\n', ''),
 ('only the first plugin furnishes a page', L, '        for furnish in &self.furniture {\n            furnish(sheet, list);\n        }', '        for furnish in self.furniture.iter().skip(1) {\n            furnish(sheet, list);\n        }'),
 ('the number of pages stands where the number should', D, 'template.replace("{page}", &number.to_string()).replace("{pages}", &pages.to_string())', 'template.replace("{page}", &pages.to_string()).replace("{pages}", &pages.to_string())'),
 ('the head line is drawn at the foot', D, '            furnish(sheet, true, list);\n            furnish(sheet, false, list);', '            furnish(sheet, false, list);\n            furnish(sheet, false, list);'),
 ('the foot line is not drawn', D, '            furnish(sheet, true, list);\n            furnish(sheet, false, list);', '            furnish(sheet, true, list);'),
 ('the foot line stands at the top of its margin', D, 'let y = Au(top.0.saturating_add(margin.0.saturating_sub(row.height.0).div_euclid(2)));', 'let y = top;'),
 ('the foot line stands in the top margin', D, '(geometry.bottom, geometry.height.minus(geometry.bottom))', '(geometry.bottom, Au::ZERO)'),
 ('a line told to start stands in the middle', D, '        Some(AttrValue::Str(word)) if &**word == "start" => 0,\n', ''),
 ('a line told to end stands in the middle', D, '        Some(AttrValue::Str(word)) if &**word == "end" => slack,\n', ''),
 ('a line stands at the start unless told', D, '        _ => slack.div_euclid(2),', '        _ => 0,'),
 ('a sheet from the right has its lines placed from the left', D, '    let x = if geometry.rtl {\n        geometry\n', '    let x = if false {\n        geometry\n'),
 ('the place of a line is measured over the whole sheet', D, 'let slack = geometry.body().inline.0.saturating_sub(row.line.width.0);', 'let slack = geometry.width.0.saturating_sub(row.line.width.0);'),
 ('a line may be of any length', D, 'if !text.is_empty() && text.len() <= LONGEST && !text.chars().any(char::is_control) =>', 'if !text.is_empty() && !text.chars().any(char::is_control) =>'),
 ('a line may hold a line end', D, 'if !text.is_empty() && text.len() <= LONGEST && !text.chars().any(char::is_control) =>', 'if !text.is_empty() && text.len() <= LONGEST =>'),
 ('a line may be empty', D, 'if !text.is_empty() && text.len() <= LONGEST && !text.chars().any(char::is_control) =>', 'if text.len() <= LONGEST && !text.chars().any(char::is_control) =>'),
 ('any word places a line', D, 'Some(AttrValue::Str(word)) if matches!(&**word, "start" | "center" | "end") => {', 'Some(AttrValue::Str(word)) => {'),
 ('the place stays when the line goes', D, '    Ok((text.clone(), align.filter(|_| text.is_some())))', '    Ok((text.clone(), align))'),
 ('the header command sets the footer', D, '[(SET_HEADER, HEADER, HEADER_ALIGN), (SET_FOOTER, FOOTER, FOOTER_ALIGN)]', '[(SET_HEADER, FOOTER, HEADER_ALIGN), (SET_FOOTER, FOOTER, FOOTER_ALIGN)]'),
]
