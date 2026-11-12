"""Bugs planted in quotes: blocks set in with a line down their side."""
CMD = 'cargo test -q -p ed-product-clm -p ed-bind-wasm -p ed-docx --test pages --test session --test file -- a_quote_is_set_in quotes_that_follow paragraph'
Q = 'plugins/quote/src/lib.rs'
I = 'crates/inline/src/para.rs'
H = 'crates/html/src/lib.rs'
D = 'crates/docx/src/part.rs'
P = 'plugins/paste/src/lib.rs'
MUTANTS = [
 ('a quote is not set in', Q, "                style.indent_start = style.indent_start.plus(ROOM);\n", ''),
 ('a quote has no line', Q, "                style.barred = Some((COLOR, style.indent_start.plus(LINE_AT)));\n", ''),
 ('the line stands at the edge', Q, "style.barred = Some((COLOR, style.indent_start.plus(LINE_AT)));", "style.barred = Some((COLOR, style.indent_start));"),
 ('blocks all quoted stay quoted', Q, "tx.set_attr(block.id(), key(), (!all).then_some(AttrValue::Bool(true)))?;", "tx.set_attr(block.id(), key(), Some(AttrValue::Bool(true)))?;"),
 ('one quote among those picked makes all plain', Q, "let all = blocks.iter().all(|block| is_quote(block));", "let all = blocks.iter().any(|block| is_quote(block));"),
 ('a quote with words in it ends at the key for a new block', Q, "let fits = from == 0 && to == 0 && (!empty || tx.doc().text_len(node) == Some(0));", "let fits = from == 0 && to == 0;"),
 ('the key that takes back unquotes anywhere in the block', Q, "let fits = from == 0 && to == 0 && (!empty || tx.doc().text_len(node) == Some(0));", "let fits = from == to && (!empty || tx.doc().text_len(node) == Some(0));"),
 ('the marker stays in the quote', Q, "    tx.delete_text(node, 0, 1)?;\n    tx.set_attr(node, key(), Some(AttrValue::Bool(true)))?;", "    tx.set_attr(node, key(), Some(AttrValue::Bool(true)))?;"),
 ('a marker after words starts a quote', Q, 'if !fits || (from, to) != (1, 1) || tx.doc().text(node).as_deref() != Some(">") {', 'if !fits || from != to || !tx.doc().text(node).is_some_and(|text| text.ends_with(\'>\')) {'),
 ('a marker in a quote is taken away again', Q, "found.kind() == plain && !is_quote(&found)", "found.kind() == plain"),
 ('the line is at the left whichever way the block reads', I, "let x = if self.rtl { at.x.plus(at.width).minus(far).minus(BAR) } else { at.x.plus(far) };", "let x = at.x.plus(far);"),
 ('the line is as tall as the page', I, "list.push(Item::Fill { rect: Rect { x, y: at.y, width: BAR, height: self.span(rows) }, color });", "list.push(Item::Fill { rect: Rect { x, y: at.y, width: BAR, height: at.height }, color });"),
 ('the line is not drawn', I, "            list.push(Item::Fill { rect: Rect { x, y: at.y, width: BAR, height: self.span(rows) }, color });\n", "            let _ = (x, color);\n"),
 ('a quote is copied as paragraphs', H, "        let quote = matches!(piece, Piece::Text(passage) if passage.block.barred.is_some());", "        let quote = false;"),
 ('a quote at the end is left open', H, "    if quoted {\n        out.push_str(\"</blockquote>\");\n    }\n", ''),
 ('every quoted block is a quote of its own', H, "            quoted = quote;\n", "            quoted = false;\n"),
 ('a quote has no border in Word', D, "if let Some((color, _)) = block.barred {", "if let Some((color, _)) = block.barred.filter(|_| false) {"),
 ('the border is at the left in Word whichever way the block reads', D, 'let side = if passage.rtl { "right" } else { "left" };', 'let side = "left";'),
 ('a quote brought is plain', P, "tx.set_attr(node, key(quote::QUOTE), words.quote.then_some(AttrValue::Bool(true)))?;", "tx.set_attr(node, key(quote::QUOTE), None)?;"),
 ('what is brought into a quote is a quote', P, "    tx.set_attr(node, key(quote::QUOTE), words.quote.then_some(AttrValue::Bool(true)))?;\n", "    if words.quote {\n        tx.set_attr(node, key(quote::QUOTE), Some(AttrValue::Bool(true)))?;\n    }\n"),
 ('a quote that is no yes or no is taken for none', P, '            Some(_) => return Err(bad(&format!("{under}quote"))),', '            Some(_) => false,'),
]
