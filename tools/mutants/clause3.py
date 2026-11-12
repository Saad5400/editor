"""Bugs planted in what comes over of a clause the old editor showed without its title."""
CMD = 'cargo test -q -p ed-clm-import'
I = 'products/clm/import/src/lib.rs'
MUTANTS = [
 ('the old hidden title comes over shown', I, '            title.attrs.push((ed_api::HIDDEN, AttrValue::Bool(true)));\n', ''),
 ('every old title comes over hidden', I, 'if attrs.get("isTitleHidden").and_then(Value::as_bool) == Some(true) {', 'if attrs.get("isTitleHidden").and_then(Value::as_bool).is_some() {'),
]
