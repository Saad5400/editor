//! The contract editor's set of plugins. The only place the set is named.

use std::sync::Arc;

use ed_api::Plugin;

pub use ed_plugin_document as document;
pub use ed_plugin_editing as editing;
pub use ed_plugin_marks as marks;
pub use ed_plugin_paragraph as paragraph;

pub fn plugins() -> Vec<Arc<dyn Plugin>> {
    vec![document::plugin(), paragraph::plugin(), marks::plugin(), editing::plugin()]
}
