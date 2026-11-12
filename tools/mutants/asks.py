"""Bugs planted in the questions the application asks: the registry, the binding, the fields' answer."""
CMD = 'cargo test -q -p ed-engine -p ed-bind-wasm -p ed-product-clm --test plugins --test session --test pages'
R = 'crates/api/src/registry.rs'
T = 'crates/api/src/tx.rs'
W = 'bindings/wasm/src/lib.rs'
F = 'plugins/field/src/lib.rs'
MUTANTS = [
 ('two plugins may answer one question', R, '''        if let Some((first, _)) = self.build.answers.get(name) {
            return Err(RegisterError::DuplicateName {
                what: "question",
                name: name.clone(),
                first: first.clone(),
                second: self.plugin.clone(),
            });
        }
''', ''),
 ('the second is said to be the first', R, '''                what: "question",
                name: name.clone(),
                first: first.clone(),
                second: self.plugin.clone(),''', '''                what: "question",
                name: name.clone(),
                first: self.plugin.clone(),
                second: first.clone(),'''),
 ('an answer is not kept', R, '        self.build.answers.insert(name.clone(), (self.plugin.clone(), Arc::new(answer)));\n', ''),
 ('a question is asked without its arguments', R, 'self.answers.get(name).map(|(_, answer)| answer(doc, args))', 'self.answers.get(name).map(|(_, answer)| answer(doc, &crate::Args::new()))'),
 ('every question has an empty answer', R, 'self.answers.get(name).map(|(_, answer)| answer(doc, args))', 'Some(self.answers.get(name).map_or_else(Vec::new, |(_, answer)| answer(doc, args)))'),
 ('the owner of a question is its name', R, 'self.answers.iter().map(|(name, (owner, _))| (name, owner))', 'self.answers.iter().map(|(name, _)| (name, name))'),
 ('a request without arguments is read', W, 'let asked = input.str().map(Name::new).zip(args(&mut input));', 'let asked = input.str().map(Name::new).map(|name| (name, args(&mut input).unwrap_or_default()));'),
 ('an answer says it is none', W, '        out.word(1);\n        out.count(records.len());', '        out.word(0);\n        out.count(records.len());'),
 ('the count of records is one too many', W, '        out.count(records.len());\n        for record in &records {', '        out.count(records.len().saturating_add(1));\n        for record in &records {'),
 ('the names of a record are not written', W, '                out.bytes(name.as_bytes());\n                value(&mut out, found);\n            }\n        }\n        out.0\n    }\n\n    pub fn picked_text', '                value(&mut out, found);\n            }\n        }\n        out.0\n    }\n\n    pub fn picked_text'),
 ('only waiting fields are told always', F, 'let only_waiting = matches!(args.get("waiting"), Some(AttrValue::Bool(true)));', 'let only_waiting = true;'),
 ('waiting is never looked at', F, 'let only_waiting = matches!(args.get("waiting"), Some(AttrValue::Bool(true)));', 'let only_waiting = false;'),
 ('waiting said as no is yes', F, 'let only_waiting = matches!(args.get("waiting"), Some(AttrValue::Bool(true)));', 'let only_waiting = args.get("waiting").is_some();'),
 ('a filled field is waited for', F, '            if only_waiting && (filled || !must) {', '            if only_waiting && !must {'),
 ('a field that need not be filled is waited for', F, '            if only_waiting && (filled || !must) {', '            if only_waiting && filled {'),
 ('required is told as filled', F, '.with("required", AttrValue::Bool(must))', '.with("required", AttrValue::Bool(filled))'),
 ('filled is told as required', F, '.with("filled", AttrValue::Bool(filled))', '.with("filled", AttrValue::Bool(must))'),
 ('every field is said to float', F, 'AttrValue::Bool(far(props, X).zip(far(props, Y)).is_some())', 'AttrValue::Bool(true)'),
 ('a field with one distance is said to float', F, 'AttrValue::Bool(far(props, X).zip(far(props, Y)).is_some())', 'AttrValue::Bool(far(props, X).or(far(props, Y)).is_some())'),
 ('how far down is told as how far across', F, '.with("down", AttrValue::Int(i64::from(down.0)));', '.with("down", AttrValue::Int(i64::from(across.0)));'),
 ('the party is not told', F, '                ("party", PARTY),\n', ''),
 ('the kind is told as the name', F, '("type", KIND)', '("type", NAME)'),
 ('what the application keeps is not told', F, '                ("data", DATA),\n            ];', '            ];'),
 ('the words shown are told as the value', F, '("shown", SHOWN)', '("shown", VALUE)'),
 ('the fields answer nothing', F, '        r.answer(&Name::new(FIELDS), told)?;\n', ''),
]
