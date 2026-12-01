//! The post-removal scan over what the save will write: every object the trailer reaches, as the
//! full writer reaches it (every trailer key but `/ID` and the cross-reference keys), with every
//! dictionary inside it, checked against what each category removes. It reads the structure
//! itself, wherever it sits, so a place the disclosure scan doesn't list can't hide anything.

use std::collections::BTreeSet;

use laminapdf_cos::{Dict, Object, tolerant};
use laminapdf_model::TargetCheck;

use super::SanitiseCategory;
use super::walk::{Budget, number};
use crate::error::Result;

/// The trailer keys the format defines (ISO 32000-2 §7.5.5, §7.5.8.2): the document's own and
/// the cross-reference section's. A sanitise drops every other key.
pub(super) const TRAILER_KEYS: [&str; 13] = [
    "Root",
    "Info",
    "Encrypt",
    "ID",
    "Size",
    "Prev",
    "XRefStm",
    "Type",
    "W",
    "Index",
    "Filter",
    "DecodeParms",
    "Length",
];

/// Annotation subtypes the annotations category keeps: links, widgets, popups (checked
/// separately) and unapplied redactions (#907).
const KEPT_ANNOTATIONS: [&[u8]; 4] = [b"Link", b"Widget", b"Popup", b"Redact"];

/// Action types the active-content category removes wherever they are reachable.
const OUTWARD: [&[u8]; 7] = [
    b"JavaScript",
    b"Launch",
    b"SubmitForm",
    b"ImportData",
    b"GoToR",
    b"URI",
    b"RichMediaExecute",
];

/// How many things the save would still write in `categories`.
pub(super) fn residue(
    doc: &laminapdf_model::Document,
    categories: &[SanitiseCategory],
    budget: &Budget,
) -> Result<usize> {
    let has = |c| categories.contains(&c);
    let mut left = 0_usize;
    if has(SanitiseCategory::Metadata) && doc.trailer().contains_key("Info") {
        left += 1;
    }
    if has(SanitiseCategory::History) {
        left += doc
            .trailer()
            .iter()
            .filter(|(k, _)| !TRAILER_KEYS.iter().any(|t| t.as_bytes() == k.as_bytes()))
            .count();
    }
    let mut seen: BTreeSet<u32> = BTreeSet::new();
    let mut targets = TargetCheck::new();
    let mut stack: Vec<Object> = doc
        .trailer()
        .iter()
        .filter(|(k, _)| !matches!(k.as_bytes(), b"ID" | b"Size" | b"Prev" | b"XRefStm"))
        .map(|(_, v)| v.clone())
        .collect();
    // Only what can hold more is walked and charged: references (each object once), dictionaries,
    // streams and arrays; numbers, names and strings are skipped as they are met.
    let container = |v: &Object| {
        matches!(
            v,
            Object::Ref(_) | Object::Array(_) | Object::Dict(_) | Object::Stream(_)
        )
    };
    while let Some(obj) = stack.pop() {
        if let Object::Ref(r) = &obj
            && !seen.insert(r.num)
        {
            continue;
        }
        budget.charge()?;
        let value = match &obj {
            Object::Ref(r) => match tolerant(doc.object(r.num))? {
                Some(v) => (*v).clone(),
                None => continue,
            },
            other => other.clone(),
        };
        match value {
            Object::Array(items) => stack.extend(items.into_iter().filter(container)),
            Object::Dict(d) => {
                left += found(doc, &d, false, &has, &mut targets, budget)?;
                stack.extend(d.iter().map(|(_, v)| v).filter(|v| container(v)).cloned());
            }
            Object::Stream(s) => {
                left += found(doc, &s.dict, true, &has, &mut targets, budget)?;
                stack.extend(s.dict.iter().map(|(_, v)| v).filter(|v| container(v)).cloned());
            }
            _ => {}
        }
    }
    Ok(left)
}

/// What one dictionary still holds of the categories `has` names.
fn found(
    doc: &laminapdf_model::Document,
    d: &Dict,
    stream: bool,
    has: &dyn Fn(SanitiseCategory) -> bool,
    targets: &mut TargetCheck,
    budget: &Budget,
) -> Result<usize> {
    let keys = |keys: &[&str]| keys.iter().filter(|k| d.contains_key(k)).count();
    let mut left = 0;
    if has(SanitiseCategory::Metadata) {
        left += keys(&["Metadata", "PieceInfo", "Thumb", "LastModified"]);
        left += usize::from(d.get_name("Type") == Some(b"Metadata"));
        // An XMP packet without its `/Type`.
        left += usize::from(stream && d.get_name("Subtype") == Some(b"XML"));
    }
    if has(SanitiseCategory::Attachments) {
        left += keys(&["EF", "AF", "Collection", "EmbeddedFiles"]);
        left += usize::from(d.get_name("Type") == Some(b"EmbeddedFile"));
        left += usize::from(d.get_name("Subtype") == Some(b"FileAttachment"));
    }
    if has(SanitiseCategory::ActiveContent) {
        left += keys(&[
            "AA",
            "JS",
            "OnInstantiate",
            "Scripts",
            "RichMediaContent",
            "RichMediaSettings",
            "XFA",
            "NeedsRendering",
            "JavaScript",
        ]);
        // Checked here on their own, besides the shared target check below: a URL file
        // specification, a media clip whose data is a file name, a named action no standard
        // defines.
        left += usize::from(d.get_name("FS") == Some(b"URL"));
        left += usize::from(d.get_name("S") == Some(b"MCD") && matches!(d.get("D"), Some(Object::String(_))));
        if d.get_name("S") == Some(b"Named")
            && !matches!(
                d.get_name("N"),
                Some(b"NextPage" | b"PrevPage" | b"FirstPage" | b"LastPage")
            )
        {
            left += 1;
        }
        if d.contains_key("S") && super::active::reaches_outside(doc, d, targets, budget)? {
            left += 1;
        }
        if let Some(open) = d.get("OpenAction")
            && tolerant(doc.cos().deref(open))?.is_some_and(|o| o.as_dict().is_some())
        {
            left += 1;
        }
        if let Some(s) = d.get("S")
            && let Some(Object::Name(n)) = tolerant(doc.cos().deref(s))?.as_deref()
            && OUTWARD.contains(&n.as_bytes())
        {
            left += 1;
        }
    }
    if has(SanitiseCategory::Annotations)
        && d.contains_key("Rect")
        && let Some(subtype) = d.get_name("Subtype")
    {
        let kept = KEPT_ANNOTATIONS.contains(&subtype);
        // A popup stays only for a parent that stays, which the walk then checks itself.
        let orphan = subtype == b"Popup" && d.get("Parent").and_then(number).is_none();
        left += usize::from(!kept || orphan);
    }
    Ok(left)
}
