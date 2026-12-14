//! The contracts' profile (`--profile clm`), built with the feature `clm`: what `ed_clm_cli` makes of
//! the old editor's JSON and of the values CLM fills its fields with.

use std::sync::Arc;

use ed_api::Plugin;
use ed_api::inline::Fonts;
use ed_api::model::{Document, Policy};
use ed_bind_server::Reader;
use serde_json::Value;

use crate::profile::{Fill, FontsAt, Profile};
use crate::verbs::Failure;

#[derive(Debug)]
pub struct Clm;

impl Profile for Clm {
    fn name(&self) -> &'static str {
        "clm"
    }

    fn plugins(&self) -> Vec<Arc<dyn Plugin>> {
        ed_clm_cli::product::plugins()
    }

    fn reader(&self, fonts: Option<Arc<Fonts>>) -> Option<Arc<Reader>> {
        Some(ed_clm_cli::reader_in(fonts))
    }

    fn answer(&self, want: &str, doc: &Document, fonts: FontsAt<'_>) -> Option<Result<Value, Failure>> {
        (want == "old").then(|| fonts().map(|fonts| ed_clm_cli::writer_in(Some(fonts))(doc)))
    }

    fn written(&self) -> fn(&str) -> Option<Vec<u8>> {
        ed_clm_cli::import::picture_bytes
    }

    fn seat(&self, name: &str) -> Option<Arc<dyn Policy>> {
        let seat = ed_clm_cli::product::Seat::named(name)?;
        Some(Arc::new(ed_clm_cli::product::Seats::new(seat)))
    }

    fn outsider_fill(&self, request: &Value) -> Result<Fill, Failure> {
        let values = ed_clm_cli::values_in(request).map_err(Failure::Refused)?;
        Ok(Box::new(move |tx, registry| ed_clm_cli::fill_leniently(tx, registry, &values)))
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_page_of_a_pdf_is_named_as_the_import_names_it() {
        assert_eq!(ed_clm_cli::import::PDF_PAGE, crate::PDF_PAGE);
    }
}
