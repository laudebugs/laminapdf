//! [`AddAnnot`]: a new annotation with its appearance, its Popup for a note, its group for a text
//! correction, and its place in the structure tree in a tagged file.

use laminapdf_cos::{Dict, ObjRef, Object, PdfString};
use laminapdf_model::{AnnotFlags, AnnotId, PageFrame, PageId, PdfDate, PointPt, UserSpaceRect};
use serde::{Deserialize, Serialize};

use super::appearance::{AppearanceRequest, Appearances, IntentSpace};
use super::geom::quad_points;
use super::geom::{AnnotColor, Opacity};
use super::spec::{AnnotSpec, CaretSymbol, Note};
use super::{Found, every_annotation, object_dict, set_text, tags};
use crate::error::{Error, Result};
use crate::link::append_annot;

/// What `invalid-op` says of a spec whose geometry is missing or out of range.
pub(crate) const INVALID_GEOMETRY: &str =
    "an annotation's geometry is missing, not finite or out of range (a markup needs quads, a polygon three vertices)";
use crate::op::Effect;
use crate::outline::target;
use crate::pages::edit_dict;
use crate::wire;

/// The entries every annotation has, whatever its kind (ISO 32000-2 Tables 166 and 170). Every
/// value is in the payload, never from a clock or a setting, so the op gives the same file
/// wherever it is applied.
///
/// Added in 0.3.0.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[non_exhaustive]
pub struct AnnotCommon {
    /// `/Contents`: the comment, or for a mark the text a screen reader reads.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "tsify", tsify(optional))]
    pub contents: Option<String>,
    /// `/T`: the author.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "tsify", tsify(optional))]
    pub author: Option<String>,
    /// `/Subj`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "tsify", tsify(optional))]
    pub subject: Option<String>,
    /// `/CreationDate`.
    #[serde(default, skip_serializing_if = "Option::is_none", with = "wire::opt_date")]
    #[cfg_attr(feature = "tsify", tsify(optional, type = "string"))]
    pub created: Option<PdfDate>,
    /// `/M`, the modification date.
    #[serde(default, skip_serializing_if = "Option::is_none", with = "wire::opt_date")]
    #[cfg_attr(feature = "tsify", tsify(optional, type = "string"))]
    pub modified: Option<PdfDate>,
    /// `/C`; the mark's usual colour when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "tsify", tsify(optional))]
    pub color: Option<AnnotColor>,
    /// The opacity, opaque when absent.
    #[serde(default, skip_serializing_if = "Opacity::is_opaque")]
    #[cfg_attr(feature = "tsify", tsify(optional))]
    pub opacity: Opacity,
    /// `/F`, all the flags at once (Table 167); Print when absent, and for a note `NoZoom` and
    /// `NoRotate` too, as Acrobat writes them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "tsify", tsify(optional))]
    pub flags: Option<u32>,
    /// An annotation on the same page to group with (`/IRT` with `/RT /Group`, §12.5.6.2): the
    /// group shows, moves and is deleted as one, as a text correction's strike-out and caret
    /// are.
    #[serde(default, skip_serializing_if = "Option::is_none", with = "wire::opt_annot_id")]
    #[cfg_attr(feature = "tsify", tsify(optional, type = "string"))]
    pub group_with: Option<AnnotId>,
    /// A Popup for the comment: where it opens and whether it starts open. A note gets one
    /// anyway, beside its icon; this places it. Another kind gets one only when this is set, as
    /// a comment imported from Acrobat keeps its own.
    ///
    /// Added in 0.7.0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "tsify", tsify(optional))]
    pub popup: Option<PopupSpec>,
}

impl AnnotCommon {
    /// The common entries an annotation dictionary holds: `/Contents`, `/T`, `/Subj`, the
    /// dates, `/C`, `/CA` and `/F`. An entry of the wrong type or a date that doesn't parse is
    /// left out. The group and the Popup name other objects, so they are left to the caller.
    ///
    /// ```
    /// use laminapdf_cos::{Dict, Object, PdfString};
    /// use laminapdf_ops::AnnotCommon;
    ///
    /// let mut entries = Dict::new();
    /// entries.insert("T", Object::String(PdfString::literal(b"Ada".to_vec())));
    /// entries.insert("F", Object::Integer(4));
    /// let common = AnnotCommon::from_entries(&entries);
    /// assert_eq!((common.author.as_deref(), common.flags), (Some("Ada"), Some(4)));
    /// ```
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub fn from_entries(entries: &Dict) -> Self {
        let text = |key| match entries.get(key) {
            Some(Object::String(s)) => Some(laminapdf_syntax::text::decode_text_string(&s.bytes)),
            _ => None,
        };
        let date = |key| text(key).and_then(|d| d.parse::<PdfDate>().ok());
        Self {
            contents: text("Contents"),
            author: text("T"),
            subject: text("Subj"),
            created: date("CreationDate"),
            modified: date("M"),
            color: entries
                .get("C")
                .and_then(super::geom::numbers_of)
                .and_then(|c| AnnotColor::from_components(&c)),
            opacity: entries
                .get("CA")
                .and_then(Object::as_f64)
                .and_then(Opacity::new)
                .unwrap_or_default(),
            flags: entries
                .get("F")
                .and_then(Object::as_int)
                .and_then(|f| u32::try_from(f).ok()),
            group_with: None,
            popup: None,
        }
    }
}

/// Where a comment's Popup opens (`/Rect`) and whether it starts open (`/Open`).
///
/// Added in 0.7.0.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[non_exhaustive]
pub struct PopupSpec {
    /// Its box, in user space.
    #[serde(with = "wire::user_space_rect")]
    #[cfg_attr(
        feature = "tsify",
        tsify(type = "{ x0: number; y0: number; x1: number; y1: number }")
    )]
    pub rect: UserSpaceRect,
    /// Whether it shows when the file opens.
    #[serde(default)]
    pub open: bool,
}

// Sound: `AddAnnot` refuses a Popup with a coordinate that isn't finite (`invalid-op`), as it
// refuses such a spec, and ops are compared only after they parse.
impl Eq for PopupSpec {}

impl PopupSpec {
    /// A Popup over `rect`, open or closed.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub const fn new(rect: UserSpaceRect, open: bool) -> Self {
        Self { rect, open }
    }
}

/// Adds an annotation to `page`: a text markup, a note or a caret ([`AnnotSpec`]), with an
/// appearance stream drawn by the document's [`Appearances`] and the common entries of
/// [`AnnotCommon`]. A note also gets its Popup, and any comment one when
/// [`AnnotCommon::popup`] places it, listed on the page after it.
///
/// The new annotation's ID is in [`Applied::created_annotations`](crate::Applied::created_annotations).
/// `nm` is its `/NM`, a name for matching it in exchanged comments; its identity is its ID.
///
/// In a tagged document the annotation becomes an `Annot` element holding an object reference
/// to it, placed after the element that owns the first of `marked` (the MCIDs of the content
/// under it), else last in the document element; the page gets `/Tabs /S`.
///
/// A spec with no quads or a coordinate that isn't finite is `invalid-op`; a `group_with` that
/// names no annotation on the page is `unknown-annotation`; a document without a generator is
/// `appearance-unavailable`.
///
/// On the wire: `{ "op": "addAnnot", "args": { "page": "p3.0", "spec": { "type": "textMarkup",
/// "kind": "highlight", "quads": [[{ "x": 72, "y": 714 }, { "x": 180, "y": 714 }, { "x": 72,
/// "y": 700 }, { "x": 180, "y": 700 }]] } } }`.
///
/// Added in 0.3.0.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[non_exhaustive]
pub struct AddAnnot {
    /// The page.
    #[serde(with = "wire::page_id")]
    #[cfg_attr(feature = "tsify", tsify(type = "string"))]
    pub page: PageId,
    /// The mark and its geometry.
    pub spec: AnnotSpec,
    /// The common entries.
    #[serde(default, skip_serializing_if = "is_default")]
    #[cfg_attr(feature = "tsify", tsify(optional))]
    pub common: AnnotCommon,
    /// Its `/NM`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "tsify", tsify(optional))]
    pub nm: Option<String>,
    /// The MCIDs of the page's content under it, in reading order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "tsify", tsify(optional))]
    pub marked: Vec<u32>,
}

fn is_default(common: &AnnotCommon) -> bool {
    *common == AnnotCommon::default()
}

impl AddAnnot {
    /// The op that adds `spec` to `page`, with no common entries, `/NM` or marked content.
    ///
    /// Added in 0.3.0.
    #[must_use]
    pub fn new(page: PageId, spec: AnnotSpec) -> Self {
        Self {
            page,
            spec,
            common: AnnotCommon::default(),
            nm: None,
            marked: Vec::new(),
        }
    }

    /// The same op with `common`.
    ///
    /// Added in 0.3.0.
    #[must_use]
    pub fn with_common(mut self, common: AnnotCommon) -> Self {
        self.common = common;
        self
    }

    pub(crate) fn apply_to(
        &self,
        doc: &mut laminapdf_model::Document,
        appearances: Option<&dyn Appearances>,
        blobs: &crate::BlobStore,
    ) -> Result<Effect> {
        // A mark's payload has no text but its overlay's; this op's `/Contents` could carry the
        // text the mark covers.
        if matches!(self.spec, AnnotSpec::Redact(_)) {
            return Err(Error::InvalidOp("a redaction mark is made with markRedaction"));
        }
        self.write(doc, appearances, blobs)
    }

    /// The annotation's writes, for this op and for [`MarkRedaction`](crate::MarkRedaction).
    pub(crate) fn write(
        &self,
        doc: &mut laminapdf_model::Document,
        appearances: Option<&dyn Appearances>,
        blobs: &crate::BlobStore,
    ) -> Result<Effect> {
        let popup_valid = self.common.popup.is_none_or(|p| {
            [p.rect.x0, p.rect.y0, p.rect.x1, p.rect.y1]
                .iter()
                .all(|v| v.is_finite())
        });
        if !self.spec.is_valid() || !popup_valid {
            return Err(Error::InvalidOp(INVALID_GEOMETRY));
        }
        let appearances = appearances.ok_or(Error::AppearanceUnavailable)?;
        let page = target::page_ref(doc, &self.page)?;
        let group = match &self.common.group_with {
            Some(id) => Some(group_target(doc, &self.page, id)?),
            None => None,
        };
        let spec = self.spec.normalised();
        check_inputs(&spec, blobs)?;
        let request = AppearanceRequest {
            spec: &spec,
            color: self.common.color,
            opacity: self.common.opacity,
            intent: intent_space(doc)?,
            blobs: Some(blobs),
        };
        appearances.check(&request)?;
        let appearance = appearances.normal(&mut doc.cos_mut().edit(), &request)?;
        let mut dict = common_dict(spec.subtype(), page, &appearance.rect, appearance.normal);
        self.write_common(&mut dict, doc.is_pdf2()?);
        write_spec(&mut dict, &spec, self.common.color);
        let mut attached = Vec::new();
        if let AnnotSpec::FileAttachment(f) = &spec {
            let file = f.write_file(doc, blobs)?;
            dict.insert("FS", Object::Ref(file));
            // PDF/A-3 asks for the file to be associated with what holds it (ISO 19005-3 §6.8).
            if matches!(doc.xmp()?, laminapdf_model::xmp::PacketState::Parsed(p) if p.pdfa_part() == Some(3)) {
                dict.insert("AF", Object::Array(vec![Object::Ref(file)]));
            }
            attached.push(laminapdf_model::AttachmentId::object(file));
        }
        if let Some(group) = group {
            dict.insert("IRT", Object::Ref(group));
            dict.insert("RT", Object::name("Group"));
        }
        let annot = doc.cos_mut().edit().create(Object::Dict(dict))?;
        append_annot(doc, page, annot)?;
        let mut tagged = vec![annot];
        let placed = self.common.popup;
        let wanted = match (&spec, placed) {
            (_, Some(p)) => Some((p.rect, p.open)),
            (AnnotSpec::Note(note), None) => Some((popup_rect(&page_frame(doc, &self.page)?, note), note.open)),
            _ => None,
        };
        if let Some((rect, open)) = wanted {
            let popup = popup(doc, open, &rect, page, annot)?;
            edit_dict(doc, annot, |d| {
                d.insert("Popup", Object::Ref(popup));
            })?;
            append_annot(doc, page, popup)?;
            tagged.push(popup);
        }
        tags::tag(doc, page, &tagged, &self.marked)?;
        Ok(Effect {
            pages: vec![self.page.clone()],
            created_annotations: vec![AnnotId::object(annot)],
            created_attachments: attached,
            ..Effect::default()
        })
    }

    /// The entries of [`AnnotCommon`] and `/NM`. `/CA` repeats the appearance's opacity for
    /// readers that draw from the keys, except in PDF 2.0, which tells readers to ignore it when
    /// they draw `/AP` (§12.5.2): the appearance alone carries it there.
    fn write_common(&self, dict: &mut Dict, pdf2: bool) {
        let c = &self.common;
        // A stamp or an attachment without a comment is described by its name (E5 plan §3).
        let contents = c.contents.clone().or_else(|| match &self.spec {
            AnnotSpec::Stamp(stamp) => stamp.default_contents(),
            AnnotSpec::FileAttachment(f) => Some(f.file.name.clone()),
            _ => None,
        });
        set_text(dict, "Contents", Some(&contents));
        set_text(dict, "T", Some(&c.author));
        set_text(dict, "Subj", Some(&c.subject));
        set_text(dict, "NM", Some(&self.nm));
        for (key, date) in [("CreationDate", &c.created), ("M", &c.modified)] {
            if let Some(date) = date {
                dict.insert(
                    key,
                    Object::String(PdfString::literal(date.to_pdf_string().into_bytes())),
                );
            }
        }
        if let Some(color) = c.color {
            dict.insert("C", color.to_object());
        }
        if c.opacity != Opacity::OPAQUE && !pdf2 {
            dict.insert("CA", Object::Real(c.opacity.get()));
        }
        let flags = c.flags.unwrap_or(match self.spec {
            AnnotSpec::Note(_) | AnnotSpec::FileAttachment(_) => {
                AnnotFlags::PRINT | AnnotFlags::NO_ZOOM | AnnotFlags::NO_ROTATE
            }
            _ => AnnotFlags::PRINT,
        });
        dict.insert("F", Object::Integer(i64::from(flags)));
    }
}

/// The entries every new annotation starts with.
fn common_dict(subtype: &str, page: ObjRef, rect: &UserSpaceRect, normal: ObjRef) -> Dict {
    [
        ("Type", Object::name("Annot")),
        ("Subtype", Object::name(subtype)),
        ("Rect", rect_object(rect)),
        ("P", Object::Ref(page)),
        ("AP", Object::Dict([("N", Object::Ref(normal))].into_iter().collect())),
    ]
    .into_iter()
    .collect()
}

/// `/Rect`'s array.
pub(crate) fn rect_object(r: &UserSpaceRect) -> Object {
    Object::Array(r.to_array().into_iter().map(Object::Real).collect())
}

/// `unknown-blob` when a text box's font, an image stamp's image or an attached file names bytes
/// the session wasn't given; `invalid-op` for an attached file without a name.
pub(crate) fn check_inputs(spec: &AnnotSpec, blobs: &crate::BlobStore) -> Result<()> {
    let named = match spec {
        AnnotSpec::Stamp(super::Stamp {
            stamp: super::StampKind::Image(id),
            ..
        }) => Some(*id),
        AnnotSpec::FileAttachment(f) => Some(f.file.file),
        _ => None,
    };
    if let Some(id) = named.filter(|id| blobs.get(id).is_none()) {
        return Err(Error::UnknownBlob(id));
    }
    if matches!(spec, AnnotSpec::FileAttachment(f) if f.file.name.is_empty()) {
        return Err(Error::InvalidOp("a file attachment's file needs a name"));
    }
    let AnnotSpec::FreeText(text) = spec else {
        return Ok(());
    };
    let font = match text.font {
        super::AnnotFont::Font(id) => Some(id),
        _ => None,
    };
    match font.iter().chain(&text.fallbacks).find(|id| blobs.get(id).is_none()) {
        Some(id) => Err(Error::UnknownBlob(*id)),
        None => Ok(()),
    }
}

/// The entries only this kind of mark has; `color` is the mark's, which a text box keeps in
/// `/DA`.
pub(crate) fn write_spec(dict: &mut Dict, spec: &AnnotSpec, color: Option<AnnotColor>) {
    match spec {
        AnnotSpec::TextMarkup(m) => {
            dict.insert("QuadPoints", quad_points(&m.quads));
        }
        AnnotSpec::Note(n) => {
            dict.insert("Name", Object::name(n.icon.name()));
            dict.insert("Open", Object::Bool(n.open));
        }
        AnnotSpec::Caret(c) => {
            let symbol = match c.symbol {
                CaretSymbol::None => "None",
                CaretSymbol::Paragraph => "P",
            };
            dict.insert("Sy", Object::name(symbol));
            if c.rotation == 0 {
                dict.remove("Rotate");
            } else {
                dict.insert("Rotate", Object::Integer(i64::from(c.rotation)));
            }
        }
        AnnotSpec::FreeText(text) => super::freetext::write(dict, text, color),
        AnnotSpec::Stamp(stamp) => stamp.write(dict),
        // The file specification is the add's to write: drawing the icon again keeps the file.
        AnnotSpec::FileAttachment(f) => {
            dict.insert("Name", Object::name(f.icon.name()));
        }
        AnnotSpec::Ink(_) | AnnotSpec::Shape(_) | AnnotSpec::Line(_) | AnnotSpec::Poly(_) => {
            if let Some(drawing) = spec.drawing() {
                super::drawing::write(dict, &drawing);
            }
        }
        AnnotSpec::Redact(mark) => mark.write(dict),
    }
}

/// A comment's Popup over `rect`, open or closed, printed with it, with its comment.
fn popup(
    doc: &mut laminapdf_model::Document,
    open: bool,
    rect: &UserSpaceRect,
    page: ObjRef,
    parent: ObjRef,
) -> Result<ObjRef> {
    // The note's comment, which a screen reader reads for the Popup too (ISO 14289-1 §7.18.1).
    let contents = object_dict(doc, parent)?.and_then(|d| d.get("Contents").cloned());
    let mut dict: Dict = [
        ("Type", Object::name("Annot")),
        ("Subtype", Object::name("Popup")),
        ("Rect", rect_object(rect)),
        ("P", Object::Ref(page)),
        ("Parent", Object::Ref(parent)),
        ("Open", Object::Bool(open)),
        (
            "F",
            Object::Integer(i64::from(
                AnnotFlags::PRINT | AnnotFlags::NO_ZOOM | AnnotFlags::NO_ROTATE,
            )),
        ),
    ]
    .into_iter()
    .collect();
    if let Some(contents) = contents {
        dict.insert("Contents", contents);
    }
    Ok(doc.cos_mut().edit().create(Object::Dict(dict))?)
}

/// Where a note's Popup goes, as the page is shown: right of the icon, its top level with the
/// icon's, or left of it when the page has no room on the right, and never past the page's top
/// or bottom. The icon keeps its upper-left corner at `at` however the page turns (`NoRotate`,
/// ISO 32000-2 §12.5.3), so the Popup is placed from there in page space.
fn popup_rect(frame: &PageFrame, note: &Note) -> UserSpaceRect {
    let corner = frame.to_page(note.at);
    let (width, height) = Note::POPUP;
    let (page_width, page_height) = (frame.width().get(), frame.height().get());
    // The icon is `ICON` user units wide, which a `/UserUnit` page shows larger.
    let right = corner.x.get() + Note::ICON * frame.user_unit();
    let left = if right + width <= page_width {
        right
    } else {
        (corner.x.get() - width).max(0.0)
    };
    let top = corner.y.get().clamp(0.0, (page_height - height).max(0.0));
    let start = frame.to_user_space(PointPt::from_points(left, top));
    let end = frame.to_user_space(PointPt::from_points(left + width, top + height));
    UserSpaceRect::from_corners(start.x, start.y, end.x, end.y)
}

/// The frame of the page `id`.
fn page_frame(doc: &laminapdf_model::Document, id: &PageId) -> Result<PageFrame> {
    let pages = doc.pages()?;
    let page = pages.by_id(id).ok_or_else(|| Error::UnknownPage(id.clone()))?;
    Ok(page.frame()?)
}

/// The annotation a new one groups with: an editable annotation on the same page.
fn group_target(doc: &laminapdf_model::Document, page: &PageId, id: &AnnotId) -> Result<ObjRef> {
    let all = every_annotation(doc)?;
    let found = Found::locate(&all, id)?;
    if found.page != *page {
        return Err(Error::InvalidOp("a group's annotations are on one page"));
    }
    Ok(found.object)
}

/// The device space of the output intent of a file that claims PDF/A (ISO 19005-2 §6.2.3): the
/// first `GTS_PDFA1` intent's profile's kind, by its header or else its `/N`. `None` for any
/// other file, or a profile that is neither RGB nor CMYK, which leaves colours as given.
pub(crate) fn intent_space(doc: &laminapdf_model::Document) -> Result<Option<IntentSpace>> {
    if crate::metadata::read_metadata(doc)?.pdfa.is_none() {
        return Ok(None);
    }
    Ok(match crate::metadata::output_intent(doc)? {
        crate::metadata::Intent::Rgb => Some(IntentSpace::Rgb),
        crate::metadata::Intent::Cmyk => Some(IntentSpace::Cmyk),
        _ => None,
    })
}
