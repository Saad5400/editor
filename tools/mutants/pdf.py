"""Bugs planted in the PDF exporter and in the text kept with each run of glyphs."""
CMD = 'cargo test -q -p ed-product-clm --test pages pages_are_written && cargo xtask pdf-test'
F = 'crates/pdf/src/lib.rs'
A = 'crates/inline/src/para.rs'
D = 'crates/display/src/lib.rs'
MUTANTS = [
 ('lengths are taken as points', F, "    (f64::from(length.0) / 64.0) as f32", "    f64::from(length.0) as f32"),
 ('every colour is black', F, 'Fill { paint: rgb::Color::new(red, green, blue).into(), opacity, ..Fill::default() }', 'Fill { opacity, ..Fill::default() }'),
 ('red and blue are swapped', F, 'rgb::Color::new(red, green, blue)', 'rgb::Color::new(blue, green, red)'),
 ('glyphs stand on one another', F, '        let advance = pt(Au(next.0.saturating_sub(glyph.x.0))) / em;', '        let advance = 0.0;'),
 ('advances are not in parts of the size', F, '        let advance = pt(Au(next.0.saturating_sub(glyph.x.0))) / em;', '        let advance = pt(Au(next.0.saturating_sub(glyph.x.0)));'),
 ('no glyph has a text', F, '        let range = ranges.and_then(|ranges| ranges.get(index)).map_or(0..0, |(from, to)| {', '        let range = ranges.and_then(|ranges| ranges.get(index)).filter(|_| false).map_or(0..0, |(from, to)| {'),
 ('a run starts at the left of the sheet', F, 'let start = Point::from_xy(pt(*x) + pt(first), pt(*y));', 'let start = Point::from_xy(pt(first), pt(*y));'),
 ('a run stands at the top of the sheet', F, 'let start = Point::from_xy(pt(*x) + pt(first), pt(*y));', 'let start = Point::from_xy(pt(*x) + pt(first), 0.0);'),
 ('glyphs are drawn at twelve points whatever their size', F, '                        pt(*size),\n                        false,', '                        12.0,\n                        false,'),
 ('a run is drawn without its text', F, '                        known.map_or("", |known| &known.text),', '                        "",'),
 ('boxes are not filled', F, '                        surface.draw_path(&path);\n', ''),
 ('a picture is drawn at the corner of the sheet', F, 'surface.push_transform(&Transform::from_translate(pt(rect.x), pt(rect.y)));', 'surface.push_transform(&Transform::from_translate(0.0, 0.0));'),
 ('a picture is not drawn', F, '                        surface.draw_image(image, size);\n', ''),
 ('only the first page is written', F, '    for list in pages {\n        let mut page', '    for list in pages.iter().take(1) {\n        let mut page'),
 ('a sheet of no size is written', F, 'let settings = PageSettings::from_wh(pt(width), pt(height)).ok_or(ExportError::Sheet)?;', 'let settings = PageSettings::from_wh(pt(width).max(1.0), pt(height).max(1.0)).ok_or(ExportError::Sheet)?;'),
 ('the text of a run is that of its first glyph only', A, '                    run.ranges.push(range);\n', '                    if run.ranges.is_empty() {\n                        run.ranges.push(range);\n                    }\n'),
 ('a run is drawn without the text it stands for', A, '            list.push_run(glyphs, &self.text, run.ranges);', '            list.push(glyphs);'),
 ('the text of a run is looked up by its place among the texts', D, 'let at = self.texts.binary_search_by_key(&item, |text| text.item).ok()?;', 'let at = item;'),
]
