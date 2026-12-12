//! Languages side by side: a table that says its languages holds one passage a row, in one
//! language a column (ADR 0067).

use std::sync::Arc;
mod commands;

use ed_api::model::{AttrValue, Node};
use ed_api::{AttrSpec, Name, Plugin, RegisterError, Registrar, Scope, ValueType, attr_key};
use ed_plugin_table as table;

pub const ID: &str = "languages";
/// On a table: the languages of its columns, from the side its page starts at, as BCP 47 codes
/// with a space between two; `x-c1`, `x-c2`… for columns of free text that are never translated.
pub const LANGUAGES: &str = table::COLUMN_NAMES;
/// On a table of languages: the part of the document it is of, which the host names.
pub const PART: &str = "table-part";
/// On a table of languages: the room between its columns, `sm` or `lg`.
pub const GAP: &str = table::COLUMN_GAP;
/// On a cell of a table of languages: its language.
pub const LANG: &str = "cell-lang";
/// On a cell a translation filled: the language it was translated from.
pub const FROM: &str = "cell-from";
/// On a cell a translation filled: what the host made of the source's text and of its own then.
pub const SOURCE_DIGEST: &str = "cell-source-digest";
pub const OWN_DIGEST: &str = "cell-own-digest";
/// On a row's first cell: the one language the row shows, or `all` for its languages one under the
/// other; nothing for side by side.
pub const SHOW: &str = table::ROW_SHOW;

/// The names this plugin gives tables and the names it gives their cells.
pub const ON_TABLE: [&str; 3] = [LANGUAGES, PART, GAP];
pub const ON_CELL: [&str; 5] = [LANG, FROM, SOURCE_DIGEST, OWN_DIGEST, SHOW];

/// Languages written from the right.
const RTL: [&str; 10] = ["ar", "he", "fa", "ur", "ps", "yi", "ckb", "sd", "ug", "dv"];

/// Whether a language is written from the right; a custom column says nothing.
pub fn rtl(lang: &str) -> Option<bool> {
    if lang.starts_with("x-c") {
        return None;
    }
    Some(RTL.contains(&lang.split('-').next().unwrap_or("")))
}

/// The languages a table says, in column order; none for an ordinary table.
pub fn languages(table: &Node) -> Vec<Arc<str>> {
    match table.attr(attr_key(&Name::new(LANGUAGES))) {
        Some(AttrValue::Str(said)) => said.split_whitespace().map(Arc::from).collect(),
        _ => Vec::new(),
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Languages;

pub fn plugin() -> Arc<dyn Plugin> {
    Arc::new(Languages)
}

impl Plugin for Languages {
    fn id(&self) -> Name {
        Name::new(ID)
    }

    fn requires(&self) -> Vec<Name> {
        vec![Name::new(table::ID)]
    }

    fn register(&self, r: &mut Registrar<'_>) -> Result<(), RegisterError> {
        for (names, on) in [(&ON_TABLE[..], table::NODE), (&ON_CELL[..], table::CELL)] {
            for name in names {
                let on = Scope::Only(vec![Name::new(on)]);
                r.attr(AttrSpec { name: Name::new(name), value: ValueType::Str, on })?;
            }
        }
        // A clause and its translations beside it have one number.
        r.label_through(|node| !languages(node).is_empty());
        commands::register(r)?;
        Ok(())
    }
}
