//! Field suggestions across the boundary: `WasmDocument.suggestFields(page)` (the extract and text
//! modules, so the base module stays in its size budget). A suggestion is data; the caller makes
//! the `createField` op that accepts it.

use laminapdf::extract::{FieldSuggestion, SuggestedKind, SuggestionReason};
use serde::Serialize;
use tsify::Tsify;
use wasm_bindgen::prelude::*;

use crate::convert::to_js;
use crate::document::WasmDocument;
use crate::error::{JsResult, lamina_error};

/// What kind of field a suggestion would make.
#[derive(Debug, Clone, Copy, Serialize, Tsify)]
#[serde(rename_all = "camelCase")]
pub(crate) enum SuggestedKindJs {
    Text,
    Date,
    CheckBox,
    Radio,
    Signature,
}

/// What the detector saw that made it suggest a field.
#[derive(Debug, Clone, Copy, Serialize, Tsify)]
#[serde(rename_all = "camelCase")]
pub(crate) enum SuggestionReasonJs {
    ClosedBox,
    ShadedBox,
    CaptionedCell,
    Comb,
    Underline,
    Underscores,
    Dots,
    SmallSquare,
}

/// A field the page seems to ask for.
#[derive(Debug, Serialize, Tsify)]
#[serde(rename_all = "camelCase")]
pub(crate) struct FieldSuggestionJs {
    pub kind: SuggestedKindJs,
    /// Where it would go: `[x, y, width, height]` in top-left page points (ADR 0027).
    pub bbox: [f64; 4],
    /// The text beside it; absent when none is near.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[tsify(optional)]
    pub label: Option<String>,
    pub reason: SuggestionReasonJs,
    /// Whether the field is tall enough for several lines.
    pub multiline: bool,
    /// The radio group a `radio` suggestion belongs to: the same number on each button of a
    /// group, counted from 0 on the page.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[tsify(optional)]
    pub group: Option<u32>,
    /// The question over a radio group, on each of its buttons.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[tsify(optional)]
    pub question: Option<String>,
}

impl From<&FieldSuggestion> for FieldSuggestionJs {
    fn from(s: &FieldSuggestion) -> Self {
        Self {
            kind: match s.kind {
                SuggestedKind::Date => SuggestedKindJs::Date,
                SuggestedKind::CheckBox => SuggestedKindJs::CheckBox,
                SuggestedKind::Radio => SuggestedKindJs::Radio,
                SuggestedKind::Signature => SuggestedKindJs::Signature,
                _ => SuggestedKindJs::Text,
            },
            bbox: [
                s.rect.x0.get(),
                s.rect.y0.get(),
                s.rect.width().get(),
                s.rect.height().get(),
            ],
            label: s.label.clone(),
            reason: match s.reason {
                SuggestionReason::ShadedBox => SuggestionReasonJs::ShadedBox,
                SuggestionReason::CaptionedCell => SuggestionReasonJs::CaptionedCell,
                SuggestionReason::Comb => SuggestionReasonJs::Comb,
                SuggestionReason::Underline => SuggestionReasonJs::Underline,
                SuggestionReason::Underscores => SuggestionReasonJs::Underscores,
                SuggestionReason::Dots => SuggestionReasonJs::Dots,
                SuggestionReason::SmallSquare => SuggestionReasonJs::SmallSquare,
                _ => SuggestionReasonJs::ClosedBox,
            },
            multiline: s.multiline,
            group: s.group,
            question: s.question.clone(),
        }
    }
}

#[wasm_bindgen]
impl WasmDocument {
    /// The fields page `page` (0-based) seems to ask for, as a flat form does (the extract and
    /// text modules): boxes, ruled lines, runs of underscores and small squares, each with its
    /// kind, its box, the text beside it and what made it a field. Areas an existing widget
    /// covers get none.
    ///
    /// # Errors
    /// `page-index-out-of-range`, `data-pending` and the reading errors.
    #[wasm_bindgen(js_name = suggestFields, unchecked_return_type = "FieldSuggestionJs[]")]
    pub fn suggest_fields(&self, page: usize) -> JsResult<JsValue> {
        let found = self
            .shared()
            .borrow()
            .suggest_fields(page)
            .map_err(|e| lamina_error(&e))?;
        let out: Vec<FieldSuggestionJs> = found.iter().map(FieldSuggestionJs::from).collect();
        Ok(to_js(&out))
    }
}
