//! Objects added to pages as content, across the boundary: `addedObjects` lists what a page
//! holds, and `pageMarks` the watermarks, backgrounds, headers, footers and Bates numbers. The SDK writes the ops that add, change and remove them itself, as JSON, so every
//! module with the builder carries only this listing.

use wasm_bindgen::prelude::*;

use crate::convert::to_js;
use crate::document::WasmDocument;
use crate::error::{JsResult, lamina_error};

#[wasm_bindgen]
impl WasmDocument {
    /// The objects Lamina PDF added to page `page`, in the order they paint: those behind the
    /// page's content first.
    ///
    /// # Errors
    /// `page-index-out-of-range`; reading errors.
    #[wasm_bindgen(js_name = addedObjects, unchecked_return_type = "AddedObject[]")]
    pub fn added_objects(&self, page: u32) -> JsResult<JsValue> {
        let objects = self
            .shared()
            .borrow()
            .added_objects(page)
            .map_err(|e| lamina_error(&e))?;
        Ok(to_js(&objects))
    }

    /// The page marks Lamina PDF added to page `page`, in the order they paint: backgrounds
    /// first.
    ///
    /// # Errors
    /// `page-index-out-of-range`; reading errors.
    #[wasm_bindgen(js_name = pageMarks, unchecked_return_type = "PageMarkInfo[]")]
    pub fn page_marks(&self, page: u32) -> JsResult<JsValue> {
        let marks = self.shared().borrow().page_marks(page).map_err(|e| lamina_error(&e))?;
        Ok(to_js(&marks))
    }

    /// The bytes of the picture the page mark `id` on page `page` shows, as they were given when
    /// it was added or last updated (a JPEG or PNG file); `undefined` for a mark with no picture
    /// kept, or an `id` that is not a content ID.
    ///
    /// # Errors
    /// `page-index-out-of-range`; reading errors.
    #[wasm_bindgen(js_name = pageMarkPicture, unchecked_return_type = "Uint8Array<ArrayBuffer> | undefined")]
    pub fn page_mark_picture(&self, page: u32, id: &str) -> JsResult<JsValue> {
        let Some(id) = laminapdf::ContentId::new(id) else {
            return Ok(JsValue::UNDEFINED);
        };
        let picture = self
            .shared()
            .borrow()
            .page_mark_picture(page, &id)
            .map_err(|e| lamina_error(&e))?;
        Ok(picture.map_or(JsValue::UNDEFINED, |bytes| {
            js_sys::Uint8Array::from(bytes.as_slice()).into()
        }))
    }
}
