//! What the contracts' editor adds to `editor-cli` (`ed_bind_cli`, `--profile clm`): the old editor's
//! JSON read and written, and the fields of a copy for outsiders filled as CLM fills them.

use std::collections::BTreeMap;
use std::sync::Arc;

use ed_api::Registry;
use ed_api::inline::Fonts;
use serde_json::Value;

pub use ed_clm_import as import;
pub use ed_product_clm as product;

/// What reads a document as the old editor stored it — its JSON — into one of this editor's.
pub fn reader() -> Arc<ed_bind_server::Reader> {
    reader_in(None)
}

/// As [`reader`], with the fonts the documents are set in: what floated over the old pages is put on
/// the page it stood on by where the blocks stand in those fonts.
pub fn reader_in(fonts: Option<Arc<Fonts>>) -> Arc<ed_bind_server::Reader> {
    Arc::new(move |file: &[u8]| {
        let json = core::str::from_utf8(file).map_err(|error| error.to_string())?;
        let read = ed_clm_import::import_in(json, fonts.clone());
        let (document, report) = read.map_err(|why| format!("{why:?}"))?;
        Ok((document, report.left_out))
    })
}

/// What writes a document out as the old editor stored it — its JSON — for what of the
/// application still reads contracts so.
pub fn writer() -> Arc<ed_bind_server::Writer> {
    writer_in(None)
}

/// As [`writer`], with the fonts the documents are set in: what floats is said to stand on the page
/// its block stands on in those fonts.
pub fn writer_in(fonts: Option<Arc<Fonts>>) -> Arc<ed_bind_server::Writer> {
    Arc::new(move |doc: &ed_api::model::Document| ed_clm_export::export_in(doc, fonts.as_ref()))
}

/// What a field of a copy for outsiders is filled with: its value (`None` empties it) and, when said, the
/// name the application keeps for it (`Some(None)` takes it away).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Filled {
    pub value: Option<String>,
    pub reference: Option<Option<String>>,
}

/// What a request says to fill fields with, under `values`, by the fields' names: words, `null` to
/// empty the field, or `{"value": words | null, "reference_id": words | null}`.
pub fn values_in(said: &Value) -> Result<BTreeMap<String, Filled>, String> {
    let words = |value: Option<&Value>| match value {
        None | Some(Value::Null) => Some(None),
        Some(Value::String(text)) => Some(Some(text.clone())),
        Some(_) => None,
    };
    let filled = |value: &Value| match value {
        Value::Object(said) => Some(Filled {
            value: words(said.get("value"))?,
            reference: said
                .get("reference_id")
                .map(|reference| words(Some(reference)))
                .map_or(Some(None), |said| said.map(Some))?,
        }),
        other => Some(Filled { value: words(Some(other))?, reference: None }),
    };
    match said.get("values") {
        None | Some(Value::Null) => Ok(BTreeMap::new()),
        Some(Value::Object(fields)) => fields
            .iter()
            .map(|(id, value)| Some((id.clone(), filled(value)?)))
            .collect::<Option<_>>()
            .ok_or_else(|| "values are words, null, or {value, reference_id}".to_owned()),
        Some(_) => Err("values are an object by the fields' names".to_owned()),
    }
}

/// Fill fields by their names as `ContractVariableInjectionService::inject` fills them, passing over any
/// the document has not or that will not take what is said.
pub fn fill_leniently(tx: &mut ed_api::Tx<'_>, registry: &Registry, values: &BTreeMap<String, Filled>) {
    use ed_api::model::AttrValue;
    let asked =
        registry.ask(&ed_api::Name::new(ed_product_clm::field::FIELDS), tx.doc(), &ed_api::Args::new());
    let data: BTreeMap<String, Option<String>> = asked
        .unwrap_or_default()
        .iter()
        .filter_map(|told| match (told.said.get("id"), told.said.get("data")) {
            (Some(AttrValue::Str(id)), Some(AttrValue::Str(data))) => {
                Some((id.to_string(), Some(data.to_string())))
            }
            (Some(AttrValue::Str(id)), _) => Some((id.to_string(), None)),
            _ => None,
        })
        .collect();
    let word = |text: &str| AttrValue::Str(Arc::from(text));
    for (id, filled) in values {
        let Some(now) = data.get(id) else { continue };
        let value = filled.value.as_deref().map_or(AttrValue::Null, word);
        let mut args = ed_api::Args::new().with("id", word(id)).with("value", value);
        if let Some(reference) = &filled.reference {
            args = args.with(
                "data",
                referenced(now.as_deref(), reference.as_deref()).map_or(AttrValue::Null, |data| word(&data)),
            );
        }
        let _ = tx.run(ed_product_clm::field::SET_FIELD, &args);
    }
}

/// A field's data (`description`, `settings`, `reference_id`, as the import keeps them) with its
/// `reference_id` said again; `None` when nothing is left.
fn referenced(data: Option<&str>, reference: Option<&str>) -> Option<String> {
    let mut kept = data
        .and_then(|data| serde_json::from_str::<serde_json::Value>(data).ok())
        .and_then(|data| data.as_object().cloned())
        .unwrap_or_default();
    match reference.filter(|reference| !reference.is_empty()) {
        Some(reference) => kept.insert("reference_id".to_owned(), serde_json::Value::from(reference)),
        None => kept.remove("reference_id"),
    };
    (!kept.is_empty()).then(|| serde_json::Value::Object(kept).to_string())
}
