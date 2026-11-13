"""Bugs planted in what an application does to the document itself: blocks by their ids, text picked by name, files of the old editor read by the server."""
CMD = 'cargo test -q -p ed-product-clm --test pages a_block_nobody && cargo test -q -p ed-bind-server --test rooms the_application_makes && cargo test -q -p ed-clm-server the_server_makes'
P = 'plugins/paragraph/src/lib.rs'
H = 'bindings/server/src/lib.rs'
A = 'bindings/server/src/api.rs'
MUTANTS = [
 ('an id finds no block', P, "    blocks.iter().copied().find(named).or_else(own)", "    blocks.iter().copied().find(named)"),
 ('an id that is no block of text finds something', P, "    let own = || name.parse::<NodeId>().ok().filter(|id| blocks.contains(id));", "    let own = || name.parse::<NodeId>().ok();"),
 ('asked by a name, every block is told', P, "        if only.is_some_and(|only| only != Some(node)) {", "        if false {"),
 ('picked with nothing said, only a caret', P, "        (None, None) => (0, end),", "        (None, None) => (0, 0),"),
 ('picked from the start whatever is said', P, "        (from, to) => (from.unwrap_or(0), to.or(from).unwrap_or(0)),", "        (_, to) => (0, to.unwrap_or(0)),"),
 ('with only a start said, picked to the end', P, "        (from, to) => (from.unwrap_or(0), to.or(from).unwrap_or(0)),", "        (from, to) => (from.unwrap_or(0), to.unwrap_or(end)),"),
 ('an end past the text is not held back', P, "        Some(AttrValue::Int(at)) => Ok(Some(u64::try_from(*at).unwrap_or(0).min(end))),", "        Some(AttrValue::Int(at)) => Ok(Some(u64::try_from(*at).unwrap_or(0))),"),
 ('ends said the wrong way round stay so', P, "    let (anchor, head) = (at(from.min(to))?, at(from.max(to))?);", "    let (anchor, head) = (at(from)?, at(to)?);"),
 ('anyone brings a file in', H, "        self.keeper(doc, pass)?;\n        let Some(reader) = &self.reader else {", "        let Some(reader) = &self.reader else {"),
 ('what was left out is not told', H, "        Ok(Some(left_out))", "        Ok(Some(BTreeMap::new()))"),
 ('a file sent as a string is read with its quotes', A, "        Value::String(file) => Some(file.clone()),\n        file => Some(file.to_string()),", "        file => Some(file.to_string()),"),
 ('a server with no reader says the document was made', A, "                Ok(None) => (404, json!({ \"error\": \"this server reads no files written another way\" })),\n", ""),
]
