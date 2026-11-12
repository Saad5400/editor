"""Bugs planted in what was built last: fields that are chosen from, the rows at a table's head
shown again, what is under review in the Word file, another wording for a clause."""
CMD = 'cargo test -q -p ed-product-clm -p ed-docx -p ed-bind-wasm --test pages --test file --test session'
F = 'plugins/field/src/lib.rs'
T = 'plugins/table/src/layout.rs'
TL = 'plugins/table/src/lib.rs'
L = 'crates/layout/src/paint.rs'
D = 'crates/docx/src/part.rs'
DL = 'crates/docx/src/lib.rs'
A = 'crates/api/src/prose.rs'
C = 'plugins/clause/src/lib.rs'
K = 'plugins/comment/src/lib.rs'
MUTANTS = [
 ('a field chosen from takes any value', 'plugins/field/src/lib.rs', '    if kind != "multi" {\n        return known(value);\n    }', '    if kind != "multi" {\n        return true;\n    }'),
 ('of several, anything may be chosen', 'plugins/field/src/lib.rs', '!twice && picked.iter().all(|one| known(one))', '!twice'),
 ('of several, one may be chosen twice', 'plugins/field/src/lib.rs', '!twice && picked.iter().all(|one| known(one))', 'picked.iter().all(|one| known(one))'),
 ('a kind that is not chosen from is held to the choices', 'plugins/field/src/lib.rs', '    if !CHOSEN.contains(&kind) {\n        return true;\n    }\n', ''),
 ('the value is checked against the choices as they were', 'plugins/field/src/lib.rs', 'chosen(after(KIND).as_deref(), after(CHOICES).as_deref(), after(VALUE).as_deref())', 'chosen(after(KIND).as_deref(), text(now, CHOICES).map(|said| &**said), after(VALUE).as_deref())'),
 ('a field is put in with a value that is none of its choices', 'plugins/field/src/lib.rs', '    if !fits(&Props::default(), &changes) {\n        return Err(CommandError::BadArg(Arc::from("value")));\n    }\n', ''),
 ('a choice said twice is taken', 'plugins/field/src/lib.rs', 'if twice || choices.len() > MOST_CHOICES || choices.iter().any(|choice| choice.is_empty()) {', 'if choices.len() > MOST_CHOICES || choices.iter().any(|choice| choice.is_empty()) {'),
 ('an empty choice is taken', 'plugins/field/src/lib.rs', 'if twice || choices.len() > MOST_CHOICES || choices.iter().any(|choice| choice.is_empty()) {', 'if twice || choices.len() > MOST_CHOICES {'),
 ('the room around a choice is kept', 'plugins/field/src/lib.rs', 'let choices: Vec<&str> = text.split(BETWEEN).map(str::trim).collect();', 'let choices: Vec<&str> = text.split(BETWEEN).collect();'),
 ('what was chosen of several is shown with the sign between', 'plugins/field/src/lib.rs', '                && value.contains(BETWEEN) =>', '                && value.contains(BETWEEN)\n                && false =>'),
 ('the choices are not told', 'plugins/field/src/lib.rs', '                ("choices", CHOICES),\n            ];', '            ];'),
 ('the head rows are never shown again', 'plugins/table/src/layout.rs', 'if head == 0 || first < head || !within || !short {', 'if true {'),
 ('the rows shown again take no room', 'plugins/table/src/layout.rs', '            self.block = self.block.plus(padded(table.heights.get(r).copied().unwrap_or(Au::ZERO)));\n        }\n    }\n\n    /// The colour a cell says', '        }\n    }\n\n    /// The colour a cell says'),
 ('the cells shown again are text of the page', 'plugins/table/src/layout.rs', '            let shown = self.placed.split_off(before);\n            self.echo.extend(shown);\n', ''),
 ('only the first of the head rows is shown again', 'plugins/table/src/layout.rs', '        for (r, row) in rows.iter().enumerate().take(head) {\n            let before = self.placed.len();', '        for (r, row) in rows.iter().enumerate().take(head.min(1)) {\n            let before = self.placed.len();'),
 ('what is shown again is not drawn', 'crates/layout/src/paint.rs', '        for echo in payload.echoes() {', '        for echo in payload.echoes().iter().take(0) {'),
 ('a table may show six rows again', 'plugins/table/src/lib.rs', 'Some(AttrValue::Int(rows)) if (1..=MOST_HEADER).contains(rows) => Some(AttrValue::Int(*rows)),', 'Some(AttrValue::Int(rows)) if *rows >= 1 => Some(AttrValue::Int(*rows)),'),
 ('the Word file marks no row to be shown again', 'crates/docx/src/part.rs', 'let again = if number < grid.header { "<w:tblHeader/>" } else { "" };', 'let again = "";'),
 ('the Word file marks every row to be shown again', 'crates/docx/src/part.rs', 'let again = if number < grid.header { "<w:tblHeader/>" } else { "" };', 'let again = "<w:tblHeader/>";'),
 ('prose does not say how many rows a table shows again', 'plugins/table/src/lib.rs', 'header: header_of(node),', 'header: 0,'),
 ('what a suggestion wrote is written as what it would take out', 'crates/docx/src/part.rs', 'if *change == Change::Written { "w:ins" } else { "w:del" }', 'if *change == Change::Written { "w:del" } else { "w:ins" }'),
 ('what would go is written as plain text inside its change', 'crates/docx/src/part.rs', '            part.taken_out = tag == Some("w:del");\n', ''),
 ('the file to sign shows what is under review', 'crates/docx/src/part.rs', 'let change = stretch.change.as_ref().filter(|_| self.sources.review && !part.numbers);', 'let change = stretch.change.as_ref();'),
 ('every change has the same number', 'crates/docx/src/part.rs', '                self.changes = self.changes.saturating_add(1);\n', ''),
 ("a note's stretch never ends", 'crates/docx/src/part.rs', '                if mark.end {\n                    let _ = write!(', '                if false {\n                    let _ = write!('),
 ('the notes at the end of a block are not marked', 'crates/docx/src/part.rs', '        mark(part, passage.text.len());\n', ''),
 ('the file to sign marks the notes', 'crates/docx/src/part.rs', 'let noted = self.sources.review && !part.numbers;', 'let noted = true;'),
 ('the notes have no part of their own', 'crates/docx/src/lib.rs', '    if noted {\n        all.push(("word/comments.xml".to_owned(), text(part::notes(&prose.notes))));\n    }\n', ''),
 ('the file to sign carries the notes', 'crates/docx/src/lib.rs', 'let noted = sources.review && !prose.notes.is_empty();', 'let noted = !prose.notes.is_empty();'),
 ("a note's lines run together", 'crates/docx/src/part.rs', "        for line in note.text.split('\\n') {", '        for line in [&*note.text] {'),
 ('prose takes what would go for what was written', 'crates/api/src/prose.rs', '                cover(elems, Change::TakenOut);', '                cover(elems, Change::Written);'),
 ('prose passes over what a suggestion wrote', 'crates/api/src/prose.rs', '        cover(&suggestion.inserted(), Change::Written);\n', ''),
 ('closed suggestions are told as changes', 'crates/api/src/prose.rs', 'for (_, suggestion) in doc.suggestions().filter(|(_, found)| found.status == Status::Open) {', 'for (_, suggestion) in doc.suggestions() {'),
 ('text is not cut where a note starts', 'crates/api/src/prose.rs', '        edges.extend(cuts.marks.iter().map(|(at, ..)| *at));\n', ''),
 ('a note ends where it starts', 'crates/api/src/prose.rs', 'cuts.entry(to.container).or_default().marks.push((to.offset, true, notes.len()));', 'cuts.entry(to.container).or_default().marks.push((from.offset, true, notes.len()));'),
 ('who suggested is not told', 'crates/api/src/prose.rs', '            Some(ed_model::AttrValue::Str(who)) => Arc::clone(who),\n            _ => Arc::from(""),', '            _ => Arc::from(""),'),
 ('comments are no notes for prose', 'plugins/comment/src/lib.rs', '            standing(doc).filter_map(|(_, range)| note(range)).collect()', '            standing(doc).take(0).filter_map(|(_, range)| note(range)).collect()'),
 ('a shorter wording leaves the old blocks', 'plugins/clause/src/lib.rs', '            (None, Some(block)) => {\n                tx.delete_node(*block)?;\n            }', '            (None, Some(_)) => {}'),
 ('the lines of a longer wording are no blocks of the clause', 'plugins/clause/src/lib.rs', '                tx.set_attr(made, key(CLAUSE), name.clone())?;\n                rewrite(tx, made, line)?;', '                rewrite(tx, made, line)?;'),
 ('new lines come in the wrong order', 'plugins/clause/src/lib.rs', '                rewrite(tx, made, line)?;\n                last = made;', '                rewrite(tx, made, line)?;'),
 ("a wording's name is always set", 'plugins/clause/src/lib.rs', '    if let Some(variant) = variant {\n        tx.set_attr(title, key(VARIANT), variant)?;\n    }', '    tx.set_attr(title, key(VARIANT), variant.flatten())?;'),
 ("the title's words are not changed", 'plugins/clause/src/lib.rs', '    if let Some(words) = heading {\n        rewrite(tx, title, words)?;\n    }\n', ''),
 ('a tab is taken in a wording', 'plugins/clause/src/lib.rs', "let lines_only = |text: &str| text.chars().all(|c| !c.is_control() || c == '\\n');", 'let lines_only = |_: &str| true;'),
 ('a title of two lines is taken', 'plugins/clause/src/lib.rs', "Some(AttrValue::Str(title)) if plain(title, LONGEST_DATA) && !title.contains('\\u{FFFC}') => {", 'Some(AttrValue::Str(title)) => {'),
 ('the body of a clause is told with its title in it', 'plugins/clause/src/lib.rs', '            .filter(|node| !is_title(node))\n            .map(|node| doc.text(node.id()).unwrap_or_default())', '            .map(|node| doc.text(node.id()).unwrap_or_default())'),
 ('asked for one clause, all are told', 'plugins/clause/src/lib.rs', 'for id in clauses(doc).into_iter().filter(|id| only.is_none_or(|only| only == id)) {', 'for id in clauses(doc) {'),
 ('a row is picked from its second cell', 'plugins/table/src/lib.rs', 'let from = at.text(first_row, at.slot(first_row, 0).col);', 'let from = at.text(first_row, at.col);'),
 ('picking a row picks the whole table', 'plugins/table/src/lib.rs', 'let (first_row, last_row) = if whole { (0, at.rows.len().saturating_sub(1)) } else { (at.row, at.row) };', 'let (first_row, last_row) = (0, at.rows.len().saturating_sub(1));'),
 ('a row is picked up to the start of its last cell', 'plugins/table/src/lib.rs', '    let end = tx.doc().text_len(to).unwrap_or(0);\n    let doc = tx.doc();', '    let end = 0;\n    let doc = tx.doc();'),
]
