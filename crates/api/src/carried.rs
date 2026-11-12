//! What an object or a block is, written out for a clipboard so that it is put in again as itself:
//! a name, and what whoever puts it in is told — `name?key=k:value&…`, each value saying its kind
//! first: a word (`s:`), a whole number (`i:`), yes or no (`b:1`, `b:0`).

use std::sync::Arc;

use ed_model::AttrValue;

use crate::Args;

/// Written out under a name. What says nothing is left out.
#[must_use]
pub fn write(name: &str, told: &[(&str, AttrValue)]) -> String {
    let mut out = String::from(name);
    let mut sign = '?';
    for (key, value) in told {
        let (kind, value) = match value {
            AttrValue::Str(word) => ('s', word.to_string()),
            AttrValue::Int(number) => ('i', number.to_string()),
            AttrValue::Bool(yes) => ('b', String::from(if *yes { "1" } else { "0" })),
            AttrValue::Null => continue,
        };
        out.push(sign);
        sign = '&';
        out.push_str(key);
        out.push('=');
        out.push(kind);
        out.push(':');
        // The three signs that part one value from the next are written as numbers.
        for c in value.chars() {
            match c {
                '%' => out.push_str("%25"),
                '&' => out.push_str("%26"),
                '=' => out.push_str("%3D"),
                c => out.push(c),
            }
        }
    }
    out
}

/// Read back: the name, and what is told. Nothing for what does not read so, and nothing for what
/// says a name for the application (`id`): that is not a clipboard's to say.
#[must_use]
pub fn read(said: &str) -> Option<(&str, Args)> {
    let (name, rest) = said.split_once('?').unwrap_or((said, ""));
    let mut args = Args::new();
    for pair in rest.split('&').filter(|pair| !pair.is_empty()) {
        let (key, value) = pair.split_once('=')?;
        let (kind, value) = value.split_once(':')?;
        let value = value.replace("%26", "&").replace("%3D", "=").replace("%25", "%");
        let value = match kind {
            "s" => AttrValue::Str(Arc::from(value)),
            "i" => AttrValue::Int(value.parse().ok()?),
            "b" => AttrValue::Bool(value == "1"),
            _ => return None,
        };
        if key == "id" {
            return None;
        }
        args = args.with(key, value);
    }
    Some((name, args))
}
