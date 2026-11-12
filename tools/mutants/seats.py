"""Bugs planted in who may fill which field."""
CMD = 'cargo test -q -p ed-product-clm --test pages'
F = 'plugins/field/src/lib.rs'
S = 'products/clm/src/lib.rs'
MUTANTS = [
 ('any operation is filling', F, '    let Op::SetPropsOn { elems, changes } = op else {\n        return false;\n    };', '    let Op::SetPropsOn { elems, changes } = op else {\n        return true;\n    };'),
 ('any property may be changed', F, '        } else {\n            return false;\n        };\n        match value {', '        } else {\n            LONGEST_DATA\n        };\n        match value {'),
 ('the words shown may be as long as a value', F, '        } else if *prop == key(SHOWN) {\n            LONGEST_NAME', '        } else if *prop == key(SHOWN) {\n            LONGEST_VALUE'),
 ('a value may be as long as anything kept', F, '        let longest = if *prop == key(VALUE) {\n            LONGEST_VALUE', '        let longest = if *prop == key(VALUE) {\n            LONGEST_DATA'),
 ('a value cannot be taken away', F, '        match value {\n            None => true,\n            Some(AttrValue::Str(text)) => plain(text, longest),\n            Some(_) => false,', '        match value {\n            None => false,\n            Some(AttrValue::Str(text)) => plain(text, longest),\n            Some(_) => false,'),
 ('a value may be anything', F, '            Some(AttrValue::Str(text)) => plain(text, longest),\n            Some(_) => false,', '            Some(AttrValue::Str(text)) => plain(text, longest),\n            Some(_) => true,'),
 ('words of any length and sign are a value', F, '            Some(AttrValue::Str(text)) => plain(text, longest),\n            Some(_) => false,', '            Some(AttrValue::Str(_)) => true,\n            Some(_) => false,'),
 ('one change that fits is enough', F, '    if !changes.iter().all(fits) {', '    if !changes.iter().any(fits) {'),
 ('what is changed is not looked at', F, '    if !changes.iter().all(fits) {\n        return false;\n    }\n', ''),
 ('any field of a party is its own', F, 'text(&props, FIELD).is_some() && text(&props, PARTY).is_some_and(|who| &**who == party);', 'text(&props, FIELD).is_some() && text(&props, PARTY).is_some();'),
 ('a party whose name starts the same is the same', F, 'text(&props, PARTY).is_some_and(|who| &**who == party);', 'text(&props, PARTY).is_some_and(|who| who.starts_with(party));'),
 ('every field is the party\'s', F, 'text(&props, FIELD).is_some() && text(&props, PARTY).is_some_and(|who| &**who == party);', 'text(&props, FIELD).is_some();'),
 ('every character counts as its field', F, '            if fills {\n', '            if fills || !props.is_empty() {\n'),
 ('characters nobody has may be filled', F, '    theirs == elems.len()\n', '    true\n'),
 ('a party is seated by the rules', S, '            Some(party) => field::fills(op, state, party),', '            Some(_) => self.rules.allows(actor, op, state),'),
 ('a party may also do what the rules let it', S, '            Some(party) => field::fills(op, state, party),', '            Some(party) => field::fills(op, state, party) || self.rules.allows(actor, op, state),'),
 ('everyone fills as the party', S, '            None => self.rules.allows(actor, op, state),', '            None => self.parties.values().any(|party| field::fills(op, state, party)),'),
 ('nobody is seated as a party', S, '        self.parties.insert(actor, Arc::from(party));\n', ''),
]
