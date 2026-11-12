"""Bugs planted in suggestions being told, answered, started and laid over the pages."""
CMD = 'cargo test -q -p ed-bind-wasm --test session what_is_suggested'
P = 'plugins/suggest/src/lib.rs'
W = 'bindings/wasm/src/lib.rs'
MUTANTS = [
 ('a closed suggestion is told', P, 'let open = doc.suggestions().filter(|(_, suggestion)| suggestion.status == Status::Open);', 'let open = doc.suggestions();'),
 ('asked for one, all are told', P, 'let asked = open.filter(|(id, _)| only.is_none_or(|only| only == Some(*id)));', 'let asked = open.filter(|_| true);'),
 ('a suggestion that holds nothing is told', P, '    if inserted.is_empty() && deleted.is_empty() && joins.is_empty() && !changed {\n        return None;\n    }\n', ''),
 ('what was written is told as what would go', P, 'let mut said = Args::new().with("id", word(&name(id))).with("inserted", word(&inserted));\n    said = said.with("deleted", word(&deleted))', 'let mut said = Args::new().with("id", word(&name(id))).with("inserted", word(&deleted));\n    said = said.with("deleted", word(&inserted))'),
 ('who made it is not told', P, '    if let Some(AttrValue::Str(who)) = &suggestion.data {\n        said = said.with("who", AttrValue::Str(Arc::clone(who)));\n    }\n', ''),
 ('a suggestion is told at the start of its block', P, 'first = first.or(Some((node, offset)));', 'first = first.or(Some((node, 0)));'),
 ('what would go is told where nothing was written, without its place', P, 'let at = wrote_at.or(takes_at).or_else(|| joins.first().map(|block| (*block, 0)));', 'let at = wrote_at.or_else(|| joins.first().map(|block| (*block, 0)));'),
 ('only the first piece of the text is told', P, '                text.push_str(&words);\n                first = first.or', '                if first.is_none() {\n                    text.push_str(&words);\n                }\n                first = first.or'),
 ('the two numbers of an id change places', P, 'format!("{}.{}", id.actor().get(), id.counter())', 'format!("{}.{}", id.counter(), id.actor().get())'),
 ('accepting rejects', P, "r.command(&Name::new(ACCEPT), |tx, args| resolve(tx, args, true))?;", "r.command(&Name::new(ACCEPT), |tx, args| resolve(tx, args, false))?;"),
 ('rejecting accepts', P, "r.command(&Name::new(REJECT), |tx, args| resolve(tx, args, false))?;", "r.command(&Name::new(REJECT), |tx, args| resolve(tx, args, true))?;"),
 ('with no id nothing is answered', P, '''        None | Some(AttrValue::Null) => tx
            .doc()
            .suggestions()
            .filter(|(_, found)| found.status == Status::Open)
            .map(|(id, _)| id)
            .collect(),''', '        None | Some(AttrValue::Null) => Vec::new(),'),
 ('with an id every open one is answered', P, '            vec![id]\n', '            tx.doc().suggestions().map(|(id, _)| id).collect()\n'),
 ("a name that is no suggestion's answers nothing, quietly", P, '            if tx.doc().suggestion(id).is_none() {\n                return Err(bad());\n            }\n', ''),
 ('a name that cannot be read answers every open one', P, 'let id = named(name).ok_or_else(bad)?;', 'let Some(id) = named(name) else { return resolve(tx, &Args::new(), accept) };'),
 ('suggesting asked for, the user writes as before', W, '                self.suggests = on;', '                self.suggests = false;'),
 ('the name given is not kept', W, 'self.suggests_as = (on && !who.is_empty()).then(|| AttrValue::Str(Arc::from(who)));', 'self.suggests_as = None;'),
 ('suggesting turned off, the user still suggests', W, '                if !on {\n                    self.view.edit(Editor::stop_suggesting);\n                }\n', ''),
 ('writing after the caret was put elsewhere goes on in the same suggestion', W, '        if current.is_none() || (self.elsewhere && !empty) {', '        if current.is_none() {'),
 ('every command opens a suggestion of its own', W, '        if current.is_none() || (self.elsewhere && !empty) {', '        if true {'),
 ('a click does not say the caret is elsewhere', W, '                self.elsewhere |= !extend;\n                moved(self.view.press(motion, extend))', '                moved(self.view.press(motion, extend))'),
 ('what was written is not laid over', W, '            cover(&suggestion.inserted(), INSERTED);\n', ''),
 ('what would go is laid over in green', W, 'ed_model::Proposed::Delete(elems) => cover(elems, TAKEN_OUT),', 'ed_model::Proposed::Delete(elems) => cover(elems, INSERTED),'),
 ('closed suggestions stay laid over', W, 'for (_, suggestion) in doc.suggestions().filter(|(_, found)| found.status == ed_model::Status::Open) {', 'for (_, suggestion) in doc.suggestions() {'),
 ('the colours are not made again when the document changes', W, '        if done.contains(&Done::Changed) {\n            self.mark_suggested();\n        }\n', ''),
 ('what would go has no line through it', W, 'struck: color == TAKEN_OUT });', 'struck: false });'),
 ('what was written has a line through it', W, 'struck: color == TAKEN_OUT });', 'struck: true });'),
 ('the line through struck text is as thick as its box', 'crates/engine/src/view.rs', 'let line = Rect { y: rect.y.plus(down), height: STRIKE, ..*rect };', 'let line = Rect { y: rect.y.plus(down), ..*rect };'),
 ('the line through struck text is at its top', 'crates/engine/src/view.rs', 'let line = Rect { y: rect.y.plus(down), height: STRIKE, ..*rect };', 'let line = Rect { height: STRIKE, ..*rect };'),
]
