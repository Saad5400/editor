//! What one application adds to the program (`--profile <name>`): its set of plugins, the format of
//! another editor it reads and writes, how the pictures written into its documents are read, and what
//! its copy for outsiders is filled with. [`Standard`] adds nothing: every plugin, and snapshots only.

use std::collections::BTreeMap;
use std::sync::Arc;

use ed_api::inline::Fonts;
use ed_api::model::{AllowAll, Document, Policy};
use ed_api::{Plugin, Registry, Tx};
use ed_bind_server::Reader;
use serde_json::Value;

use crate::verbs::Failure;

/// What fills the fields of a copy for outsiders, as a request said.
pub type Fill = Box<dyn FnOnce(&mut Tx<'_>, &Registry)>;

/// The fonts a profile is handed when what it answers needs them: `--fonts`, read once.
pub type FontsAt<'a> = &'a dyn Fn() -> Result<Arc<Fonts>, Failure>;

pub trait Profile: Send + Sync {
    /// The name `--profile` selects it by.
    fn name(&self) -> &'static str;

    /// The plugins its documents are made of.
    fn plugins(&self) -> Vec<Arc<dyn Plugin>>;

    /// What reads another editor's documents into this one's (`import`, and `old` in `replace-blocks`).
    fn reader(&self, _fonts: Option<Arc<Fonts>>) -> Option<Arc<Reader>> {
        None
    }

    /// What it answers when `want` is asked of a document beyond what the plugins answer.
    fn answer(&self, _want: &str, _doc: &Document, _fonts: FontsAt<'_>) -> Option<Result<Value, Failure>> {
        None
    }

    /// A picture written into its own address (`data:`), as the documents of this profile write them.
    fn written(&self) -> fn(&str) -> Option<Vec<u8>> {
        written_picture
    }

    /// What the holder of a seat of this name may do, for `save`; `None` for no seat, who may do nothing.
    fn seat(&self, name: &str) -> Option<Arc<dyn Policy>> {
        (name == "writer").then(|| Arc::new(AllowAll) as Arc<dyn Policy>)
    }

    /// What fills the fields of the copy for outsiders, from the request: `values` by the fields' names,
    /// words or `null` to empty one.
    fn outsider_fill(&self, request: &Value) -> Result<Fill, Failure> {
        let words = |value: &Value| match value {
            Value::Null => Some(None),
            Value::String(text) => Some(Some(text.clone())),
            _ => None,
        };
        let values: BTreeMap<String, Option<String>> = match request.get("values") {
            None | Some(Value::Null) => BTreeMap::new(),
            Some(Value::Object(fields)) => fields
                .iter()
                .map(|(id, value)| Some((id.clone(), words(value)?)))
                .collect::<Option<_>>()
                .ok_or_else(|| Failure::Refused("values are words or null".to_owned()))?,
            Some(_) => return Err(Failure::Refused("values are an object by the fields' names".to_owned())),
        };
        Ok(Box::new(move |tx, _| crate::fill_leniently(tx, &values)))
    }
}

/// Every plugin of the editor, documents as snapshots only.
#[derive(Debug)]
pub struct Standard;

impl Profile for Standard {
    fn name(&self) -> &'static str {
        "standard"
    }

    fn plugins(&self) -> Vec<Arc<dyn Plugin>> {
        vec![
            ed_plugin_document::plugin(),
            ed_plugin_paragraph::plugin(),
            ed_plugin_heading::plugin(),
            ed_plugin_list::plugin(),
            ed_plugin_table::plugin(),
            ed_plugin_languages::plugin(),
            ed_plugin_marks::plugin(),
            ed_plugin_image::plugin(),
            ed_plugin_field::plugin(),
            ed_plugin_clause::plugin(),
            ed_plugin_rule::plugin(),
            ed_plugin_quote::plugin(),
            ed_plugin_note::plugin(),
            ed_plugin_suggest::plugin(),
            ed_plugin_comment::plugin(),
            ed_plugin_editing::plugin(),
            ed_plugin_paste::plugin(),
        ]
    }
}

/// The profiles this program was built with: [`Standard`] first, the default.
pub fn profiles() -> Vec<&'static dyn Profile> {
    vec![
        &Standard,
        #[cfg(feature = "clm")]
        &crate::clm::Clm,
    ]
}

/// A picture written into its own address: `data:image/…;base64,…`.
pub fn written_picture(src: &str) -> Option<Vec<u8>> {
    let written = src.get(src.find(";base64,")?.saturating_add(8)..)?;
    ed_api::inline::picture_address(src).then(|| ed_bind_server::pass::unbase64_usual(written)).flatten()
}
