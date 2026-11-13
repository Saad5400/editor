//! The contract editor for the browser: the bridge over this product's plugins, and nothing else.

ed_bind_wasm::export!(
    ed_product_clm::plugins,
    ed_product_clm::blank,
    ed_product_clm::blank_by,
    ed_product_clm::seated
);

#[wasm_bindgen]
impl Engine {
    /// The document as it stands, written out as the editor CLM used before stored its documents:
    /// that JSON, as text. For what of the application still reads contracts so.
    pub fn old_json(&self) -> String {
        ed_clm_export::export(self.0.view().editor().view()).to_string()
    }
}
