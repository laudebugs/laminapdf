//! Redaction marks (ISO 32000-2 §12.5.6.23): [`MarkRedaction`] writes one `Redact` annotation
//! over text quads or an area, with the look the overlay will have once applied (`/IC`,
//! `/OverlayText`, `/Repeat`, `/DA`) and an appearance that draws the outline only, so the text
//! stays readable until the marks are applied (E12 plan §2).
//!
//! A mark holds geometry and a look, never text: no `/Contents`, no `/RO`, nothing the person
//! marked. Editing the look is [`UpdateAnnot`](super::UpdateAnnot) with
//! [`AnnotSpecPatch::Redact`](super::AnnotSpecPatch::Redact); review is
//! [`SetReviewState`](super::SetReviewState); deleting is [`DeleteAnnot`](super::DeleteAnnot).

use laminapdf_cos::{Dict, Object, PdfString};
use laminapdf_model::{PageId, UserSpacePoint, UserSpaceRect};
use laminapdf_syntax::text::{decode_text_string, encode_text_string};
use serde::{Deserialize, Serialize};

use super::add::{AddAnnot, AnnotCommon};
use super::geom::{self, AnnotColor, numbers_of, quad_points, rect_of};
use super::spec::AnnotSpec;
use crate::error::Result;
use crate::op::Effect;
use crate::outline::Rgb;
use crate::wire;

/// The longest overlay text a mark takes, in characters: a label such as "Redacted" or an
/// exemption code, not a passage.
const MAX_OVERLAY_TEXT: usize = 256;

/// What a redaction mark covers, in user space: the quads of marked text (one per line, as a
/// selection gives them) or an area drawn on the page.
///
/// On the wire the kind is the `type` field: `{ "type": "text", "quads": [ … ] }` or
/// `{ "type": "area", "rect": { "x0": …, "y0": …, "x1": …, "y1": … } }`.
///
/// Added in 0.9.0.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[non_exhaustive]
pub enum RedactArea {
    /// Marked text: at least one quad, four corners each, upper left, upper right, lower left,
    /// lower right (`/QuadPoints`).
    Text {
        /// The quads.
        #[serde(with = "wire::quads")]
        #[cfg_attr(feature = "tsify", tsify(type = "{ x: number; y: number }[][]"))]
        quads: Vec<[UserSpacePoint; 4]>,
    },
    /// An area of the page (`/Rect`, with no `/QuadPoints`).
    Area {
        /// The area.
        #[serde(with = "wire::user_space_rect")]
        #[cfg_attr(
            feature = "tsify",
            tsify(type = "{ x0: number; y0: number; x1: number; y1: number }")
        )]
        rect: UserSpaceRect,
    },
}

// Sound: a mark holding a coordinate that isn't finite is refused before it writes
// (`invalid-op`), and ops are compared only after they parse.
impl Eq for RedactArea {}

impl RedactArea {
    /// The marked text's quads.
    ///
    /// Added in 0.9.0.
    #[must_use]
    pub const fn text(quads: Vec<[UserSpacePoint; 4]>) -> Self {
        Self::Text { quads }
    }

    /// The area `rect`.
    ///
    /// Added in 0.9.0.
    #[must_use]
    pub const fn area(rect: UserSpaceRect) -> Self {
        Self::Area { rect }
    }

    /// The boxes the mark covers, each as four corners in user space: the quads of a text
    /// mark, the rectangle of an area.
    ///
    /// Added in 0.9.0.
    #[must_use]
    pub fn quads(&self) -> Vec<[UserSpacePoint; 4]> {
        match self {
            Self::Text { quads } => quads.clone(),
            Self::Area { rect } => {
                let p = UserSpacePoint::new;
                vec![[
                    p(rect.x0, rect.y1),
                    p(rect.x1, rect.y1),
                    p(rect.x0, rect.y0),
                    p(rect.x1, rect.y0),
                ]]
            }
        }
    }

    /// Whether the geometry is there and finite, and an area isn't empty.
    pub(crate) fn is_valid(&self) -> bool {
        match self {
            Self::Text { quads } => !quads.is_empty() && geom::finite(quads.iter().flatten().copied()),
            Self::Area { rect } => geom::finite(geom::corners(rect)) && rect.x1 > rect.x0 && rect.y1 > rect.y0,
        }
    }
}

/// How an applied mark looks: the box's fill (`/IC`), the text shown in it (`/OverlayText`) and
/// whether that text repeats to fill the box (`/Repeat`).
///
/// Added in 0.9.0.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[non_exhaustive]
pub struct RedactLook {
    /// The fill, black when absent.
    #[serde(default = "black")]
    #[cfg_attr(feature = "tsify", tsify(optional))]
    pub fill: Rgb,
    /// The text shown in the box, such as "Redacted"; at most 256 characters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "tsify", tsify(optional))]
    pub overlay_text: Option<String>,
    /// Whether the overlay text repeats to fill the box.
    #[serde(default)]
    pub repeat: bool,
}

const fn black() -> Rgb {
    Rgb::new(0, 0, 0)
}

impl Default for RedactLook {
    fn default() -> Self {
        Self {
            fill: black(),
            overlay_text: None,
            repeat: false,
        }
    }
}

impl RedactLook {
    /// A box filled with `fill`, with no overlay text.
    ///
    /// Added in 0.9.0.
    #[must_use]
    pub const fn new(fill: Rgb) -> Self {
        Self {
            fill,
            overlay_text: None,
            repeat: false,
        }
    }

    /// The same look with `text` shown in the box, once or repeated.
    ///
    /// Added in 0.9.0.
    #[must_use]
    pub fn with_overlay_text(mut self, text: impl Into<String>, repeat: bool) -> Self {
        self.overlay_text = Some(text.into());
        self.repeat = repeat;
        self
    }

    fn is_valid(&self) -> bool {
        self.overlay_text
            .as_ref()
            .is_none_or(|t| t.chars().count() <= MAX_OVERLAY_TEXT)
    }

    /// The look a mark's keys give: `/IC` as RGB (black when absent or in another colour space),
    /// `/OverlayText` and `/Repeat`.
    pub(crate) fn read(dict: &Dict) -> Self {
        let fill = match dict.get("IC") {
            Some(Object::Array(values)) => Rgb::from_pdf(values).unwrap_or_else(black),
            _ => black(),
        };
        let overlay_text = match dict.get("OverlayText") {
            Some(Object::String(s)) => Some(decode_text_string(&s.bytes)),
            _ => None,
        };
        Self {
            fill,
            overlay_text,
            repeat: matches!(dict.get("Repeat"), Some(Object::Bool(true))),
        }
    }
}

/// A redaction mark's spec, as [`AnnotSpec::Redact`] holds it: what it covers and how it will
/// look once applied. Made by [`MarkRedaction`]; [`AddAnnot`] refuses it.
///
/// Added in 0.9.0.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[non_exhaustive]
pub struct Redact {
    /// What it covers.
    pub area: RedactArea,
    /// How it looks once applied.
    #[serde(default)]
    pub look: RedactLook,
}

impl Redact {
    /// A mark over `area` with `look`.
    ///
    /// Added in 0.9.0.
    #[must_use]
    pub const fn new(area: RedactArea, look: RedactLook) -> Self {
        Self { area, look }
    }

    pub(crate) fn is_valid(&self) -> bool {
        self.area.is_valid() && self.look.is_valid()
    }

    /// The same mark with its quads in Acrobat's order.
    pub(crate) fn normalised(&self) -> Self {
        let area = match &self.area {
            RedactArea::Text { quads } => RedactArea::Text {
                quads: quads.iter().map(|q| geom::acrobat_order(*q)).collect(),
            },
            area @ RedactArea::Area { .. } => area.clone(),
        };
        Self {
            area,
            look: self.look.clone(),
        }
    }

    /// The keys only a mark has: `/QuadPoints` for text, `/IC`, `/OverlayText`, `/Repeat` and
    /// `/DA` (the overlay text in Helvetica, black on a light fill and white on a dark one). An
    /// area's extent is its `/Rect`, which the appearance gives. No `/RO`: applying draws the
    /// overlay from these keys.
    pub(crate) fn write(&self, dict: &mut Dict) {
        match &self.area {
            RedactArea::Text { quads } => {
                dict.insert("QuadPoints", quad_points(quads));
            }
            RedactArea::Area { .. } => {
                dict.remove("QuadPoints");
            }
        }
        let fill = self.look.fill;
        let channel = |v: u8| Object::rounded(f64::from(v) / 255.0, 4);
        dict.insert(
            "IC",
            Object::Array(vec![channel(fill.r), channel(fill.g), channel(fill.b)]),
        );
        match &self.look.overlay_text {
            Some(text) => {
                dict.insert(
                    "OverlayText",
                    Object::String(PdfString::literal(encode_text_string(text))),
                );
            }
            None => {
                dict.remove("OverlayText");
            }
        }
        dict.insert("Repeat", Object::Bool(self.look.repeat));
        let luminance = 0.2126 * f64::from(fill.r) + 0.7152 * f64::from(fill.g) + 0.0722 * f64::from(fill.b);
        let ink = if luminance < 128.0 { "1 g" } else { "0 g" };
        dict.insert(
            "DA",
            Object::String(PdfString::literal(format!("/Helv 0 Tf {ink}").into_bytes())),
        );
    }

    /// The mark a `Redact` annotation's keys describe: its quads when it has some, else its
    /// `/Rect` as an area; `None` with neither.
    pub(crate) fn read(dict: &Dict) -> Option<Self> {
        let quads: Vec<[UserSpacePoint; 4]> = dict
            .get("QuadPoints")
            .and_then(numbers_of)
            .map(|values| {
                let (quads, _) = values.as_chunks::<8>();
                quads
                    .iter()
                    .map(|[ax, ay, bx, by, cx, cy, dx, dy]| {
                        let p = UserSpacePoint::new;
                        geom::acrobat_order([p(*ax, *ay), p(*bx, *by), p(*cx, *cy), p(*dx, *dy)])
                    })
                    .collect()
            })
            .unwrap_or_default();
        let area = if quads.is_empty() {
            RedactArea::Area {
                rect: dict.get("Rect").and_then(rect_of)?,
            }
        } else {
            RedactArea::Text { quads }
        };
        Some(Self {
            area,
            look: RedactLook::read(dict),
        })
    }
}

/// A change to a mark's look, through [`UpdateAnnot`](super::UpdateAnnot): its fill, its
/// overlay text (`null` removes it) or whether the text repeats. The outline is drawn again.
///
/// Added in 0.9.0.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[non_exhaustive]
pub struct RedactPatch {
    /// The fill.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "tsify", tsify(optional))]
    pub fill: Option<Rgb>,
    /// The overlay text; `null` removes it.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "wire::double_option::deserialize"
    )]
    #[cfg_attr(feature = "tsify", tsify(optional, type = "string | null"))]
    pub overlay_text: Option<Option<String>>,
    /// Whether the overlay text repeats.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "tsify", tsify(optional))]
    pub repeat: Option<bool>,
}

impl RedactPatch {
    pub(crate) fn applied_to(&self, mark: &Redact) -> Redact {
        Redact {
            area: mark.area.clone(),
            look: RedactLook {
                fill: self.fill.unwrap_or(mark.look.fill),
                overlay_text: match &self.overlay_text {
                    Some(text) => text.clone(),
                    None => mark.look.overlay_text.clone(),
                },
                repeat: self.repeat.unwrap_or(mark.look.repeat),
            },
        }
    }
}

/// The outline every mark Lamina PDF draws has, as Acrobat draws an unapplied mark: red.
pub(crate) const OUTLINE: AnnotColor = AnnotColor::Rgb(1.0, 0.0, 0.0);

/// Marks text or an area of `page` for redaction: one `Redact` annotation (ISO 32000-2
/// §12.5.6.23) with `/QuadPoints` (text) or just its `/Rect` (an area), `/IC`, `/OverlayText`,
/// `/Repeat` and `/DA`, and an appearance that draws a red outline only. Nothing is removed:
/// that is what applying the marks does.
///
/// The mark holds geometry and its look, never the marked text: it writes no `/Contents` and
/// no `/RO`, and the op has no field that could carry text but the overlay's. Its ID is in
/// [`Applied::created_annotations`](crate::Applied::created_annotations); it starts with no
/// review state ("to review").
///
/// A mark with no quads, an empty area, a coordinate that isn't finite or an overlay text over
/// 256 characters is `invalid-op`; a document without a generator is `appearance-unavailable`.
///
/// On the wire: `{ "op": "markRedaction", "args": { "page": "p3.0", "area": { "type": "area",
/// "rect": { "x0": 72, "y0": 700, "x1": 200, "y1": 714 } }, "look": { "fill": "#000000" } } }`.
///
/// Added in 0.9.0.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[non_exhaustive]
pub struct MarkRedaction {
    /// The page.
    #[serde(with = "wire::page_id")]
    #[cfg_attr(feature = "tsify", tsify(type = "string"))]
    pub page: PageId,
    /// What the mark covers.
    pub area: RedactArea,
    /// How it looks once applied.
    #[serde(default)]
    #[cfg_attr(feature = "tsify", tsify(optional))]
    pub look: RedactLook,
    /// `/T`: who marked it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "tsify", tsify(optional))]
    pub author: Option<String>,
    /// `/NM`, a name for matching it in exchanged comments.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "tsify", tsify(optional))]
    pub nm: Option<String>,
}

impl MarkRedaction {
    /// The op that marks `area` of `page` with a black box and no overlay text.
    ///
    /// Added in 0.9.0.
    #[must_use]
    pub fn new(page: PageId, area: RedactArea) -> Self {
        Self {
            page,
            area,
            look: RedactLook::default(),
            author: None,
            nm: None,
        }
    }

    /// The same op with `look`.
    ///
    /// Added in 0.9.0.
    #[must_use]
    pub fn with_look(mut self, look: RedactLook) -> Self {
        self.look = look;
        self
    }

    pub(crate) fn apply_to(
        &self,
        doc: &mut laminapdf_model::Document,
        appearances: Option<&dyn super::Appearances>,
        blobs: &crate::BlobStore,
    ) -> Result<Effect> {
        let mut add = AddAnnot::new(
            self.page.clone(),
            AnnotSpec::Redact(Redact::new(self.area.clone(), self.look.clone())),
        );
        add.common = AnnotCommon {
            author: self.author.clone(),
            color: Some(OUTLINE),
            ..AnnotCommon::default()
        };
        add.nm.clone_from(&self.nm);
        add.write(doc, appearances, blobs)
    }
}
