"""Bugs planted in what a file says it is called and who wrote it."""
CMD = 'cargo test -q -p ed-docx -p ed-bind-server -p ed-clm-server'
D = 'crates/docx/src/lib.rs'
P = 'crates/pdf/src/lib.rs'
A = 'bindings/server/src/api.rs'
V = 'products/clm/server/src/lib.rs'
MUTANTS = [
 ('a Word file has the part though nothing is said', D, "    (title.is_some() || author.is_some()).then(|| {", "    true.then(|| {"),
 ('blanks count as a name', D, "said.map(str::trim).filter(|said| !said.is_empty()).map(part::safe)", "said.map(part::safe)"),
 ('signs in a name are written as they are', D, "said.map(str::trim).filter(|said| !said.is_empty()).map(part::safe)", "said.map(str::trim).filter(|said| !said.is_empty()).map(str::to_owned)"),
 ('the author alone is not enough for the part', D, "    (title.is_some() || author.is_some()).then(|| {", "    title.is_some().then(|| {"),
 ('nothing names the part', D, '            r#"<Relationship Id="rId2" Type="http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties" Target="docProps/core.xml"/>"#,', '            "",'),
 ('the kind of the part is not said', D, '            r#"<Override PartName="/docProps/core.xml" ContentType="application/vnd.openxmlformats-package.core-properties+xml"/>"#,', '            "",'),
 ('the PDF says no author', P, "            about = about.authors(vec![author]);\n", ''),
 ('the PDF says no title', P, "            about = about.title(title);\n", ''),
 ('the author alone says nothing in the PDF', P, "    if title.is_some() || author.is_some() {\n        let mut about = krilla", "    if title.is_some() {\n        let mut about = krilla"),
 ('a name of any length', A, "words.len() <= LONGEST_ABOUT && !words", "!words"),
 ('a name over several lines', A, "words.len() <= LONGEST_ABOUT && !words.chars().any(char::is_control) =>", "words.len() <= LONGEST_ABOUT =>"),
 ('what is no word is taken as nothing', A, "            Some(_) => return None,\n        };\n    }\n    let [title, author] = about;", "            Some(_) => None,\n        };\n    }\n    let [title, author] = about;"),
 ('the title is taken for the author', A, 'zip(["title", "author"])', 'zip(["author", "title"])'),
 ('the Word file is not told its author', V, "                author: wanted.author.as_deref(),", "                author: None,"),
 ('the PDF is not told its author', V, "            author: wanted.author.clone(),", "            author: None,"),
 ('the PDF is called by its first title whatever is said', V, "title: wanted.title.clone().or_else(|| found.titles.first().map(|(_, text, ..)| text.clone())),", "title: found.titles.first().map(|(_, text, ..)| text.clone()),"),
]
