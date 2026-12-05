//! Edit mode's reads' answers in `@laminapdf/sdk`'s JSON shapes: the objects a page draws, a
//! path's points and paint, and the runs of text a page shows. The wasm crate writes the same
//! shapes for the web reader (`laminapdf-wasm`'s `content.rs`); the engine can't link that crate,
//! so these mirror them field for field, and the tests in `query.rs` pin the names the webview
//! reads. `addedObjects` and `planEditText` answer the façade's own types, which serialise in the
//! SDK's shape already.

use laminapdf::{
    ContentObjectKind, ContentTextRun, NotEditable, ObjectRef, PageObject, PaintSetting, PathDetails, PathOutline,
    RectPt, TextRunRef,
};
use serde::Serialize;

/// One object a page draws (`PageObjectJs`).
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PageObjectData {
    object: ObjectRef,
    kind: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    bounds: Option<[f64; 4]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    read_only: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    alt: Option<String>,
    clipped: bool,
    masked: bool,
}

impl From<&PageObject> for PageObjectData {
    fn from(object: &PageObject) -> Self {
        Self {
            object: object.object,
            kind: kind_name(object.kind),
            bounds: object.bounds.as_ref().map(rect),
            read_only: object.read_only.map(NotEditable::as_str),
            alt: object.alt.clone(),
            clipped: object.clipped,
            masked: object.masked,
        }
    }
}

/// A path's points and paint (`PathDetailsJs`).
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PathDetailsData {
    path: PathOutline,
    #[serde(skip_serializing_if = "Option::is_none")]
    fill: Option<PaintSetting>,
    #[serde(skip_serializing_if = "Option::is_none")]
    stroke: Option<PaintSetting>,
    line_width: f64,
    dash: Vec<f64>,
}

impl From<PathDetails> for PathDetailsData {
    fn from(details: PathDetails) -> Self {
        Self {
            path: details.path,
            fill: details.fill,
            stroke: details.stroke,
            line_width: details.line_width,
            dash: details.dash,
        }
    }
}

/// One run of text a page shows (`ContentTextRunJs`).
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TextRunData {
    run: TextRunRef,
    text: String,
    bounds: [f64; 4],
    font_name: String,
    font_size: f64,
    line: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    read_only: Option<&'static str>,
}

impl From<&ContentTextRun> for TextRunData {
    fn from(run: &ContentTextRun) -> Self {
        Self {
            run: run.run,
            text: run.text.clone(),
            bounds: rect(&run.bounds),
            font_name: run.font_name.clone(),
            font_size: run.font_size,
            line: run.line,
            read_only: run.read_only.map(NotEditable::as_str),
        }
    }
}

/// The kind's name on the wire.
const fn kind_name(kind: ContentObjectKind) -> &'static str {
    match kind {
        ContentObjectKind::Path => "path",
        ContentObjectKind::Text => "text",
        ContentObjectKind::Image => "image",
        ContentObjectKind::Form => "form",
        ContentObjectKind::Shading => "shading",
        _ => "xobject",
    }
}

fn rect(r: &RectPt) -> [f64; 4] {
    [r.x0.get(), r.y0.get(), r.x1.get(), r.y1.get()]
}
