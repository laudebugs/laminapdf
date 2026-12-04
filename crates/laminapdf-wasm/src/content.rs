//! The objects a page draws, for an editor (the extract and text modules, with the
//! viewer): `contentObjects`, `textRuns`, `hitTest`, `hitTestRect` and `addBlob`. The
//! `editContent` and `editText` ops change them through `apply`.

use laminapdf::{ContentObjectKind, ContentTextRun, ObjectRef, PageObject, PointPt, RectPt, TextRunRef};
use serde::Serialize;
use wasm_bindgen::prelude::*;

use crate::convert::{from_js, to_js};
use crate::document::WasmDocument;
use crate::error::{JsResult, lamina_error};

/// One object of a page, as `contentObjects` lists it.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct PageObjectJs {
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

#[wasm_bindgen(typescript_custom_section)]
const PAGE_OBJECT_TS: &str = r#"
/** One object a page draws, in painting order (later ones over earlier ones). */
export type PageObjectJs = {
  /** Its name for an edit: its ordinal and the hash of its bytes. */
  object: ObjectRef;
  /** What it draws. */
  kind: "path" | "text" | "image" | "form" | "xobject" | "shading";
  /** Its box in page space, `[x0, y0, x1, y1]`, before clipping; absent when it draws nothing. */
  bounds?: [number, number, number, number];
  /** Why it can't be moved, deleted or reordered (`clipping-path`, …); absent when it can. */
  readOnly?: string;
  /** The alternative text of the `Figure` the object belongs to; absent when no single figure owns it or the figure has none. */
  alt?: string;
  /** Whether a clipping path clips the object (`setClip` with no clip releases it). */
  clipped: boolean;
  /** Whether the object draws under a mask: a soft mask its graphics state sets, or an image's own `/SMask` or `/Mask` (`removeMask` takes it off). */
  masked: boolean;
};
"#;

/// A path's points and paint, as `pathDetails` gives them.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct PathDetailsJs {
    path: laminapdf::PathOutline,
    #[serde(skip_serializing_if = "Option::is_none")]
    fill: Option<laminapdf::PaintSetting>,
    #[serde(skip_serializing_if = "Option::is_none")]
    stroke: Option<laminapdf::PaintSetting>,
    line_width: f64,
    dash: Vec<f64>,
}

#[wasm_bindgen(typescript_custom_section)]
const PATH_DETAILS_TS: &str = r#"
/** A path's outline in page space and how it paints, for an editor's edit points and inspector. */
export type PathDetailsJs = {
  /** The outline: steps in page space, points in points from the top left. */
  path: PathOutline;
  /** The fill; absent when it is not a device colour (a pattern or an ICC-based colour). */
  fill?: PaintSetting;
  /** The stroke; absent as the fill is. */
  stroke?: PaintSetting;
  /** The line's width in page points. */
  lineWidth: number;
  /** The dash lengths in page points; empty for a solid line. */
  dash: number[];
};
"#;

/// One run of text of a page, as `textRuns` lists it.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ContentTextRunJs {
    run: TextRunRef,
    text: String,
    bounds: [f64; 4],
    font_name: String,
    font_size: f64,
    line: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    read_only: Option<&'static str>,
}

#[wasm_bindgen(typescript_custom_section)]
const CONTENT_TEXT_RUN_TS: &str = r#"
/** One run of text a page shows: one font and size on one baseline, within one text object. */
export type ContentTextRunJs = {
  /** Its name for an `editText` op: the text object and its glyphs `start..end`. */
  run: TextRunRef;
  /** The text it shows. */
  text: string;
  /** The box around its glyphs in page space, `[x0, y0, x1, y1]`. */
  bounds: [number, number, number, number];
  /** The font's `/BaseFont`. */
  fontName: string;
  /** The size its glyphs are drawn at, in points. */
  fontSize: number;
  /** The line it is on, an index into the page's lines in the order the page draws them. */
  line: number;
  /** Why it can't be edited (`type3-font`, `glyphs-out-of-order`, …); absent when it can. */
  readOnly?: string;
};
"#;

impl From<&ContentTextRun> for ContentTextRunJs {
    fn from(run: &ContentTextRun) -> Self {
        Self {
            run: run.run,
            text: run.text.clone(),
            bounds: rect(&run.bounds),
            font_name: run.font_name.clone(),
            font_size: run.font_size,
            line: run.line,
            read_only: run.read_only.map(laminapdf::NotEditable::as_str),
        }
    }
}

/// What one match of a `replaceText` op would do, as `planReplaceText` lists them.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ReplacementPlanJs {
    index: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    report: Option<laminapdf::TextEditReport>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<laminapdf::Diagnostic>,
}

#[wasm_bindgen(typescript_custom_section)]
const REPLACEMENT_PLAN_TS: &str = r#"
/** What one match of a `replaceText` op would do: its `report`, or the `error` that makes it one to skip. */
export type ReplacementPlanJs = {
  /** Its place among the op's `edits`. */
  index: number;
  /** What replacing it would do; absent when it can't be replaced. */
  report?: TextEditReport;
  /** Why it can't be replaced (`content-not-editable`, `missing-glyph`, …); absent when it can. */
  error?: Diagnostic;
};
"#;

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

impl From<&PageObject> for PageObjectJs {
    fn from(object: &PageObject) -> Self {
        Self {
            object: object.object,
            kind: kind_name(object.kind),
            bounds: object.bounds.as_ref().map(rect),
            read_only: object.read_only.map(laminapdf::NotEditable::as_str),
            alt: object.alt.clone(),
            clipped: object.clipped,
            masked: object.masked,
        }
    }
}

#[wasm_bindgen]
impl WasmDocument {
    /// The objects page `index` draws, in painting order (the extract and text modules).
    ///
    /// # Errors
    /// `page-index-out-of-range`, `data-pending` and the reading errors.
    #[wasm_bindgen(js_name = contentObjects, unchecked_return_type = "PageObjectJs[]")]
    pub fn content_objects(&self, index: u32) -> JsResult<JsValue> {
        let objects = self
            .shared()
            .borrow()
            .content_objects(index)
            .map_err(|e| lamina_error(&e))?;
        Ok(to_js(&objects.iter().map(PageObjectJs::from).collect::<Vec<_>>()))
    }

    /// The points and the paint of the path `object` on page `index` (the extract and text modules).
    ///
    /// # Errors
    /// `invalid-argument` for a value that isn't an object name; as `contentObjects`;
    /// `content-object-stale` and `content-not-editable` (the object isn't a path).
    #[wasm_bindgen(js_name = pathDetails, unchecked_return_type = "PathDetailsJs")]
    pub fn path_details(
        &self,
        index: u32,
        #[wasm_bindgen(unchecked_param_type = "ObjectRef")] object: &JsValue,
    ) -> JsResult<JsValue> {
        let object: ObjectRef = from_js(object, "object")?;
        let details = self
            .shared()
            .borrow()
            .path_details(index, object)
            .map_err(|e| lamina_error(&e))?;
        Ok(to_js(&PathDetailsJs {
            path: details.path,
            fill: details.fill,
            stroke: details.stroke,
            line_width: details.line_width,
            dash: details.dash,
        }))
    }

    /// The runs of text page `index` shows, in the order the page draws them (the extract and text modules).
    ///
    /// # Errors
    /// As `contentObjects`.
    #[wasm_bindgen(js_name = textRuns, unchecked_return_type = "ContentTextRunJs[]")]
    pub fn text_runs(&self, index: u32) -> JsResult<JsValue> {
        let runs = self.shared().borrow().text_runs(index).map_err(|e| lamina_error(&e))?;
        Ok(to_js(&runs.iter().map(ContentTextRunJs::from).collect::<Vec<_>>()))
    }

    /// What an `editText` op would do, without doing it: the characters the run's font can't
    /// draw, the font that would draw each and how much wider the line would grow (the extract
    /// and text modules).
    ///
    /// # Errors
    /// `invalid-argument` for a value that isn't an `editText` op's arguments; as applying it:
    /// `content-object-stale`, `content-not-editable`, `missing-glyph`, `unknown-blob`.
    #[wasm_bindgen(js_name = planEditText, unchecked_return_type = "TextEditReport")]
    pub fn plan_edit_text(&self, #[wasm_bindgen(unchecked_param_type = "EditText")] op: &JsValue) -> JsResult<JsValue> {
        let op: laminapdf::EditText = from_js(op, "op")?;
        let report = self
            .shared()
            .borrow()
            .plan_edit_text(&op)
            .map_err(|e| lamina_error(&e))?;
        Ok(to_js(&report))
    }

    /// What each match of a `replaceText` op would do, without doing it: its report, or the
    /// error that makes it a match to skip, in the order of the op's `edits` (the extract and
    /// text modules).
    ///
    /// # Errors
    /// `invalid-argument` for a value that isn't a `replaceText` op's arguments; `unknown-blob`.
    #[wasm_bindgen(js_name = planReplaceText, unchecked_return_type = "ReplacementPlanJs[]")]
    pub fn plan_replace_text(
        &self,
        #[wasm_bindgen(unchecked_param_type = "ReplaceText")] op: &JsValue,
    ) -> JsResult<JsValue> {
        let op: laminapdf::ReplaceText = from_js(op, "op")?;
        let plans = self
            .shared()
            .borrow()
            .plan_replace_text(&op)
            .map_err(|e| lamina_error(&e))?;
        let listed: Vec<ReplacementPlanJs> = plans
            .into_iter()
            .enumerate()
            .map(|(index, plan)| match plan {
                Ok(report) => ReplacementPlanJs {
                    index,
                    report: Some(report),
                    error: None,
                },
                Err(e) => ReplacementPlanJs {
                    index,
                    report: None,
                    error: Some(e.diagnostic()),
                },
            })
            .collect();
        Ok(to_js(&listed))
    }

    /// The objects of page `index` whose box holds the point `(x, y)` in page space, or comes
    /// within 2 points of it, topmost first.
    ///
    /// # Errors
    /// As `contentObjects`.
    #[wasm_bindgen(js_name = hitTest, unchecked_return_type = "ObjectRef[]")]
    pub fn hit_test(&self, index: u32, x: f64, y: f64) -> JsResult<JsValue> {
        let found = self
            .shared()
            .borrow()
            .hit_test(index, PointPt::from_points(x, y))
            .map_err(|e| lamina_error(&e))?;
        Ok(to_js(&found))
    }

    /// The objects of page `index` whose box meets `rect` (`[x0, y0, x1, y1]` in page space),
    /// topmost first.
    ///
    /// # Errors
    /// `invalid-argument` for a value that isn't four numbers; as `contentObjects`.
    #[wasm_bindgen(js_name = hitTestRect, unchecked_return_type = "ObjectRef[]")]
    pub fn hit_test_rect(
        &self,
        index: u32,
        #[wasm_bindgen(unchecked_param_type = "[number, number, number, number]")] rect: &JsValue,
    ) -> JsResult<JsValue> {
        let [x0, y0, x1, y1]: [f64; 4] = from_js(rect, "rect")?;
        let area = RectPt::new(
            laminapdf::Pt::new(x0),
            laminapdf::Pt::new(y0),
            laminapdf::Pt::new(x1),
            laminapdf::Pt::new(y1),
        );
        let found = self
            .shared()
            .borrow()
            .hit_test_rect(index, &area)
            .map_err(|e| lamina_error(&e))?;
        Ok(to_js(&found))
    }
}
