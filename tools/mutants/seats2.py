"""Bugs planted in: the seat that only comments, the sealed message to the application, fields
settled once their party signed, three dashes for a rule."""
CMD = 'cargo test -q -p ed-product-clm -p ed-bind-wasm -p ed-clm-server --test pages --test session --test server'
C = 'products/clm/src/lib.rs'
S = 'products/clm/server/src/lib.rs'
F = 'plugins/field/src/lib.rs'
R = 'plugins/rule/src/lib.rs'
MUTANTS = [
 ('one seated to comment writes any range', 'products/clm/src/lib.rs', 'Op::PutRange { id, kind: made, .. } => *made == kind && id.actor() == actor,', 'Op::PutRange { id, .. } => id.actor() == actor,'),
 ("one seated to comment changes another's comment", 'products/clm/src/lib.rs', 'let own = |id: ElemId| id.actor() == actor && state.range(id).is_some_and(|range| range.kind == kind);', 'let own = |id: ElemId| state.range(id).is_some_and(|range| range.kind == kind);'),
 ('one seated to comment takes nothing away', 'products/clm/src/lib.rs', '            few && !named.is_empty()', '            false && few && !named.is_empty()'),
 ('one seated to comment writes text', 'products/clm/src/lib.rs', '        _ => false,\n    }\n}', '        _ => true,\n    }\n}'),
 ('there is no seat that only comments', 'products/clm/src/lib.rs', '            "commenter" => Self::Commenter,\n', ''),
 ('the message to the application carries no seal', 'products/clm/server/src/lib.rs', 'let sealed = seal.map_or_else(String::new, |seal| format!("x-editor-signature: {seal}\\r\\n"));', 'let sealed = String::new();'),
 ('a message that is refused is not sent again', 'products/clm/server/src/lib.rs', '            for again in 0..TRIES {', '            for again in 0..TRIES.min(1) {'),
 ('a message that was taken is sent again', 'products/clm/server/src/lib.rs', '                if handed(&host, &message) {\n                    break;\n                }', '                handed(&host, &message);'),
 ('any answer counts as taken', 'products/clm/server/src/lib.rs', "status.split(' ').nth(1).is_some_and(|code| code.starts_with('2'))", 'true'),
 ("a settled field is still its party's to fill", 'plugins/field/src/lib.rs', '                && !settled(&props);', '                && true;'),
 ('a settled field is filled again', 'plugins/field/src/lib.rs', '    if settled(&now) && refills && !unsettles {\n        return Err(CommandError::BadArg(Arc::from("value")));\n    }\n', ''),
 ('a settled field cannot be unsettled and filled in one command', 'plugins/field/src/lib.rs', '    if settled(&now) && refills && !unsettles {', '    if settled(&now) && refills {'),
 ("settling one party's fields settles everyone's", 'plugins/field/src/lib.rs', 'let theirs = party.as_ref().is_none_or(|party| text(props, PARTY) == Some(party));', 'let theirs = true;'),
 ('an empty field is settled', 'plugins/field/src/lib.rs', 'let filled = text(props, FIELD).is_some() && text(props, VALUE).is_some();', 'let filled = text(props, FIELD).is_some();'),
 ('only a settled field says so, and none does', 'plugins/field/src/lib.rs', '            if settled(props) {\n                field = field.with("settled", AttrValue::Bool(true));\n            }\n', ''),
 ('two dashes are a rule', 'plugins/rule/src/lib.rs', 'if !fits || (from, to) != (2, 2) || tx.doc().text(node).as_deref() != Some("--") {', 'if !fits || tx.doc().text(node).as_deref() != Some("--") {'),
 ('dashes after words are a rule', 'plugins/rule/src/lib.rs', 'if !fits || (from, to) != (2, 2) || tx.doc().text(node).as_deref() != Some("--") {', 'if !fits || from != to {'),
 ('the dashes stay in the rule', 'plugins/rule/src/lib.rs', '            tx.delete_text(node, 0, 2)?;\n', ''),
]
