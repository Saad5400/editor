"""Bugs planted in: the seat that only comments, the sealed message to the application, fields
settled once their party signed, three dashes for a rule."""
CMD = 'cargo test -q -p ed-product-clm -p ed-bind-wasm -p ed-clm-server --test pages --test session --test print'
C = 'products/clm/src/lib.rs'
S = 'products/clm/server/src/lib.rs'
F = 'plugins/field/src/lib.rs'
R = 'plugins/rule/src/lib.rs'
MUTANTS = [
 ('one seated to comment writes any range', C, 'Op::PutRange { id, kind: made, .. } => *made == kind && id.actor() == actor,', 'Op::PutRange { id, .. } => id.actor() == actor,'),
 ("one seated to comment changes another's comment", C, 'let own = |id: ElemId| id.actor() == actor && state.range(id).is_some_and(|range| range.kind == kind);', 'let own = |id: ElemId| state.range(id).is_some_and(|range| range.kind == kind);'),
 ('one seated to comment takes nothing away', C, '            few && !named.is_empty()', '            false && few && !named.is_empty()'),
 ('one seated to comment writes text', C, '        _ => false,\n    }\n}', '        _ => true,\n    }\n}'),
 ('there is no seat that only comments', C, '            "commenter" => Self::Commenter,\n', ''),
 ('the message to the application carries no seal', S, 'let sealed = seal.map_or_else(String::new, |seal| format!("x-editor-signature: {seal}\\r\\n"));', 'let sealed = String::new();'),
 ('a message that is refused is not sent again', S, '            for again in 0..TRIES {', '            for again in 0..1 {'),
 ('a message that was taken is sent again', S, '                if handed(&host, &message) {\n                    break;\n                }', '                handed(&host, &message);'),
 ('any answer counts as taken', S, "status.split(' ').nth(1).is_some_and(|code| code.starts_with('2'))", 'true'),
 ("a settled field is still its party's to fill", F, "                && !settled(&props);", "                && true;"),
 ('a settled field is filled again', F, '    if settled(&now) && refills && !unsettles {\n        return Err(CommandError::BadArg(Arc::from("value")));\n    }\n', ''),
 ('a settled field cannot be unsettled and filled in one command', F, '    if settled(&now) && refills && !unsettles {', '    if settled(&now) && refills {'),
 ("settling one party's fields settles everyone's", F, 'let theirs = party.as_ref().is_none_or(|party| text(props, PARTY) == Some(party));', 'let theirs = true;'),
 ('an empty field is settled', F, 'let filled = text(props, FIELD).is_some() && text(props, VALUE).is_some();', 'let filled = text(props, FIELD).is_some();'),
 ('settled again, the fields are a change', F, '            if theirs && filled && !settled(props) {', '            if theirs && filled {'),
 ('only a settled field says so, and none does', F, '            if settled(props) {\n                field = field.with("settled", AttrValue::Bool(true));\n            }\n', ''),
 ('two dashes are a rule', R, "if !fits || (from, to) != (2, 2) || tx.doc().text(node).as_deref() != Some(\"--\") {", "if !fits || tx.doc().text(node).as_deref() != Some(\"--\") {"),
 ('dashes after words are a rule', R, "if !fits || (from, to) != (2, 2) || tx.doc().text(node).as_deref() != Some(\"--\") {", "if !fits || from != to {"),
 ('the dashes stay in the rule', R, '            tx.delete_text(node, 0, 2)?;\n', ''),
]
