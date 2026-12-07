//! What the annotations the pending edits wrote break of the document's PDF/A or PDF/UA claim
//! (E4 plan §3). Only annotations in the overlay are checked, so a file's own faults are never
//! reported as the edit's; the warnings never block the edit or the save.

use laminapdf_cos::{ObjRef, Object};
use laminapdf_model::xmp::PacketState;
use laminapdf_model::{AnnotFlags, AnnotSubtype};

use super::redraw::{appearance_resources, appearance_states};
use super::{every_annotation, object_dict};
use crate::error::Result;
use crate::metadata::{ColorRules, ConformanceWarning, colors_fit, output_intent};

/// The flags PDF/A forbids on an annotation (ISO 19005-2 §6.3.2).
const PDFA_FORBIDDEN: u32 =
    AnnotFlags::INVISIBLE | AnnotFlags::HIDDEN | AnnotFlags::NO_VIEW | AnnotFlags::TOGGLE_NO_VIEW;

/// The warnings for the annotations the overlay holds, one per kind of fault, each naming its
/// annotations in page order.
pub(crate) fn warnings(doc: &laminapdf_model::Document) -> Result<Vec<ConformanceWarning>> {
    let PacketState::Parsed(packet) = doc.xmp()? else {
        return Ok(Vec::new());
    };
    let (pdfa_part, claims_ua) = (packet.pdfa_part(), packet.pdfua_part() == Some(1));
    if pdfa_part.is_none() && !claims_ua {
        return Ok(Vec::new());
    }
    let mut found = Found::default();
    let rules = match pdfa_part {
        Some(part) => ColorRules::of(output_intent(doc)?, part),
        None => None,
    };
    for (_, annots) in every_annotation(doc)? {
        for annot in annots {
            // Popups belong to their parent, and links have checks of their own.
            if matches!(annot.subtype, AnnotSubtype::Popup | AnnotSubtype::Link) {
                continue;
            }
            let Some(r) = annot.id.as_lamina_id().obj_ref() else {
                continue;
            };
            if doc.overlay().get(r.num).is_none() {
                continue;
            }
            let Some(dict) = object_dict(doc, r)? else { continue };
            // An appearance an edit drew, such as an image stamp's picture; one the file brought is
            // the file's own.
            if let Some(rules) = rules
                && !new_appearance_fits(doc, &dict, rules)?
            {
                found.off_intent.push(annot.id.to_string());
            }
            let breaks_pdfa_flags =
                pdfa_part.is_some() && (!annot.flags.has(AnnotFlags::PRINT) || annot.flags.0 & PDFA_FORBIDDEN != 0);
            if annot.subtype == AnnotSubtype::Widget {
                let faults = widget_faults(doc, r, &dict, claims_ua, pdfa_part.is_some())?;
                let id = annot.id.to_string();
                if breaks_pdfa_flags {
                    found.flags.push(id.clone());
                }
                if faults.unembedded {
                    found.unembedded.push(id.clone());
                }
                if faults.untagged {
                    found.untagged.push(id);
                }
                if let Some(field) = faults.unlabelled
                    && !found.unlabelled.contains(&field)
                {
                    found.unlabelled.push(field);
                }
                continue;
            }
            let id = annot.id.to_string();
            if claims_ua {
                let empty = match dict.get("Contents") {
                    Some(Object::String(s)) => s.bytes.is_empty(),
                    _ => true,
                };
                if empty {
                    found.untitled.push(id.clone());
                }
                // Only a new annotation is the edit's to place: one the file already had and an
                // edit changed is as tagged as the file left it.
                let new = i64::from(r.num) >= doc.size_floor();
                if new && dict.get("StructParent").is_none() {
                    found.untagged.push(id.clone());
                }
            }
            if breaks_pdfa_flags {
                found.flags.push(id.clone());
            }
            // A text box or a dynamic stamp whose drawing uses a font that isn't embedded, as a
            // standard 14 font isn't; one given by its bytes is embedded as a subset, a standard
            // stamp's name is drawn as paths, and another app's mark keeps its own fonts until it
            // is drawn again.
            if pdfa_part.is_some()
                && matches!(annot.subtype, AnnotSubtype::FreeText | AnnotSubtype::Stamp)
                && !fonts_embedded(doc, &dict)?
            {
                found.unembedded.push(id.clone());
            }
            if pdfa_part == Some(1) && is_transparent(doc, &dict)? {
                found.transparent.push(id);
            }
        }
    }
    Ok(found.into_warnings())
}

/// What the annotations broke, each fault by the IDs it names, in page order.
#[derive(Default)]
struct Found {
    untitled: Vec<String>,
    untagged: Vec<String>,
    flags: Vec<String>,
    transparent: Vec<String>,
    unembedded: Vec<String>,
    off_intent: Vec<String>,
    unlabelled: Vec<String>,
}

impl Found {
    /// One warning per kind of fault, in the order the codes list them.
    fn into_warnings(self) -> Vec<ConformanceWarning> {
        let mut out = Vec::new();
        if !self.untitled.is_empty() {
            out.push(ConformanceWarning::AnnotWithoutContents {
                annotations: self.untitled,
            });
        }
        if !self.untagged.is_empty() {
            out.push(ConformanceWarning::AnnotNotTagged {
                annotations: self.untagged,
            });
        }
        if !self.unlabelled.is_empty() {
            out.push(ConformanceWarning::FieldLabelMissing {
                fields: self.unlabelled,
            });
        }
        if !self.flags.is_empty() {
            out.push(ConformanceWarning::PdfaAnnotFlags {
                annotations: self.flags,
            });
        }
        if !self.transparent.is_empty() {
            out.push(ConformanceWarning::PdfaTransparency {
                annotations: self.transparent,
                pages: Vec::new(),
            });
        }
        if !self.unembedded.is_empty() {
            out.push(ConformanceWarning::PdfaFontNotEmbedded {
                annotations: self.unembedded,
                pages: Vec::new(),
            });
        }
        if !self.off_intent.is_empty() {
            out.push(ConformanceWarning::PdfaColorSpace {
                annotations: self.off_intent,
                pages: Vec::new(),
            });
        }
        out
    }
}

/// What an edit broke of the claims in a widget.
struct WidgetFaults {
    /// A fill drew it again in a standard 14 face, given no font to embed (PDF/A).
    unembedded: bool,
    /// A new widget has no place in the structure tree (PDF/UA-1).
    untagged: bool,
    /// The ID of the new widget's field when it has no label (PDF/UA-1).
    unlabelled: Option<String>,
}

/// The faults of widget `r` (dictionary `dict`): the form's other checks are the form's own. A
/// widget a creation made joins the structure tree and its field has a label (ISO 14289-1
/// §7.18.1, §7.18.4).
fn widget_faults(
    doc: &laminapdf_model::Document,
    r: ObjRef,
    dict: &laminapdf_cos::Dict,
    claims_ua: bool,
    claims_pdfa: bool,
) -> Result<WidgetFaults> {
    let drawn_now = new_normal_appearance(doc, dict)?.is_some();
    let created = claims_ua && i64::from(r.num) >= doc.size_floor();
    Ok(WidgetFaults {
        unembedded: claims_pdfa && drawn_now && !fonts_embedded(doc, dict)?,
        untagged: created && dict.get("StructParent").is_none(),
        unlabelled: if created { unlabelled_field(doc, r, dict)? } else { None },
    })
}

/// The ID of the field `widget` belongs to when it has no `/TU`. The entry isn't inherited
/// (Table 226), so only the field's own dictionary counts: the widget when it is merged with its
/// field, else its `/Parent`.
fn unlabelled_field(
    doc: &laminapdf_model::Document,
    widget: ObjRef,
    dict: &laminapdf_cos::Dict,
) -> Result<Option<String>> {
    let (field, field_dict) = match dict.get("Parent").and_then(Object::as_ref) {
        Some(parent) if dict.get("T").is_none() => (parent, object_dict(doc, parent)?.unwrap_or_default()),
        _ => (widget, dict.clone()),
    };
    Ok(field_dict
        .get("TU")
        .is_none()
        .then(|| laminapdf_model::FieldId::object(field).to_string()))
}

/// Whether the normal appearances an edit wrote paint only in the colour spaces `rules` allow: the
/// `/AP /N` stream, or each state's stream when `/N` is a dictionary of states (a check box's
/// `/Yes` and `/Off`). An appearance the file brought (an object before the file's last) passes.
fn new_appearance_fits(doc: &laminapdf_model::Document, dict: &laminapdf_cos::Dict, rules: ColorRules) -> Result<bool> {
    let normal = match dict.get("AP") {
        Some(ap) => doc.deref(ap)?.as_dict().and_then(|ap| ap.get("N")).cloned(),
        None => None,
    };
    let new = |o: &Object| o.as_ref().is_some_and(|r| i64::from(r.num) >= doc.size_floor());
    let Some(normal) = normal else { return Ok(true) };
    let states = doc.deref(&normal)?;
    let streams: Vec<Object> = match &*states {
        Object::Stream(_) if new(&normal) => vec![normal.clone()],
        // A dictionary of states written now holds new streams; one the file brought may still
        // gain a state an edit drew.
        Object::Dict(states) => states.iter().map(|(_, s)| s.clone()).filter(|s| new(s)).collect(),
        _ => Vec::new(),
    };
    for stream in &streams {
        if !colors_fit(doc, stream, rules, None)? {
            return Ok(false);
        }
    }
    Ok(true)
}

/// The annotation's normal appearance stream when an edit wrote it (it is past the file's last
/// object), else `None`.
fn new_normal_appearance(doc: &laminapdf_model::Document, dict: &laminapdf_cos::Dict) -> Result<Option<ObjRef>> {
    let normal = match dict.get("AP") {
        Some(ap) => doc
            .deref(ap)?
            .as_dict()
            .and_then(|ap| ap.get("N"))
            .and_then(Object::as_ref),
        None => None,
    };
    Ok(normal.filter(|n| i64::from(n.num) >= doc.size_floor()))
}

/// Whether every font the annotation's normal appearance uses is embedded: a Type 3 font, or one
/// whose descriptor (a Type 0 font's descendant's) holds a font program.
fn fonts_embedded(doc: &laminapdf_model::Document, dict: &laminapdf_cos::Dict) -> Result<bool> {
    all_embedded(doc, appearance_resources(doc, dict, "Font")?)
}

/// Whether every font a Form XObject's own `/Resources` name is embedded, as
/// [`fonts_embedded`] judges them: the fonts a flattened appearance brings to its page.
pub(crate) fn form_fonts_embedded(doc: &laminapdf_model::Document, form: &laminapdf_cos::Stream) -> Result<bool> {
    let resolve = |value: Option<&Object>| -> Result<Option<laminapdf_cos::Dict>> {
        match value {
            Some(v) => Ok(doc.deref(v)?.as_dict().cloned()),
            None => Ok(None),
        }
    };
    let Some(fonts) = resolve(form.dict.get("Resources"))?
        .map(|r| resolve(r.get("Font")))
        .transpose()?
        .flatten()
    else {
        return Ok(true);
    };
    let mut entries = Vec::new();
    for (_, font) in fonts.iter() {
        entries.extend(resolve(Some(font))?);
    }
    all_embedded(doc, entries)
}

/// Whether each of `fonts` is a Type 3 font or has a font program in its descriptor (a Type 0
/// font's descendant's).
pub(crate) fn all_embedded(doc: &laminapdf_model::Document, fonts: Vec<laminapdf_cos::Dict>) -> Result<bool> {
    let resolve = |value: Option<&Object>| -> Result<Option<laminapdf_cos::Dict>> {
        match value {
            Some(v) => Ok(doc.deref(v)?.as_dict().cloned()),
            None => Ok(None),
        }
    };
    for font in fonts {
        let font = match font.get_name("Subtype") {
            Some(b"Type3") => continue,
            Some(b"Type0") => {
                let first = match font.get("DescendantFonts").map(|d| doc.deref(d)).transpose()? {
                    Some(d) => d.as_array().and_then(|a| a.first()).cloned(),
                    None => None,
                };
                match resolve(first.as_ref())? {
                    Some(descendant) => descendant,
                    None => return Ok(false),
                }
            }
            _ => font,
        };
        let Some(descriptor) = resolve(font.get("FontDescriptor"))? else {
            return Ok(false);
        };
        if !["FontFile", "FontFile2", "FontFile3"]
            .iter()
            .any(|k| descriptor.get(k).is_some())
        {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Whether the annotation or its appearance uses transparency, which PDF/A-1 forbids
/// (ISO 19005-1 §6.4): a `/CA` below 1, or an ExtGState with an opacity below 1 or a blend mode
/// other than Normal.
fn is_transparent(doc: &laminapdf_model::Document, dict: &laminapdf_cos::Dict) -> Result<bool> {
    let below_one = |v: Option<&Object>| v.and_then(Object::as_f64).is_some_and(|v| v < 1.0);
    if below_one(dict.get("CA")) {
        return Ok(true);
    }
    Ok(appearance_states(doc, dict)?.iter().any(|gs| {
        below_one(gs.get("ca"))
            || below_one(gs.get("CA"))
            || gs
                .get_name("BM")
                .is_some_and(|bm| bm != b"Normal".as_slice() && bm != b"Compatible".as_slice())
    }))
}
