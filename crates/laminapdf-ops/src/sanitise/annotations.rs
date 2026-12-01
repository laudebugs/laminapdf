//! [`StripAnnotations`](super::StripAnnotations)'s removals, and the `FileAttachment`
//! annotations [`StripAttachments`](super::StripAttachments) removes: annotations with their
//! popups and replies, through the same path [`DeleteAnnot`](crate::DeleteAnnot) takes.

use laminapdf_model::{AnnotId, AnnotLink, AnnotSubtype, PageId};

use super::report::{Removed, RemovedKind};
use crate::annot::{every_annotation, remove_annotations};
use crate::error::Result;

/// Whether an annotation carries no comment of its own: a link, a widget or a popup, which
/// `laminapdf reveal` doesn't count.
fn plain(link: &AnnotLink) -> bool {
    matches!(
        link.subtype,
        AnnotSubtype::Link | AnnotSubtype::Widget | AnnotSubtype::Popup
    )
}

/// Removes every annotation `chosen` picks, with the popups that belong to them, whatever
/// their flags say (a `Locked` comment is still a comment the person asked to remove). Returns
/// the items removed and the pages whose `/Annots` changed.
pub(super) fn remove(
    doc: &mut laminapdf_model::Document,
    chosen: impl Fn(&AnnotLink) -> bool,
) -> Result<(Vec<Removed>, Vec<PageId>)> {
    let all = every_annotation(doc)?;
    let picked: Vec<&AnnotLink> = all.iter().flat_map(|(_, a)| a).filter(|a| chosen(a)).collect();
    let mut doomed: Vec<AnnotId> = picked.iter().map(|a| a.id.clone()).collect();
    // A popup shows its parent's comment: it goes with the parent, named either way.
    for (_, links) in &all {
        for link in links {
            let parented = link.parent.as_ref().is_some_and(|p| doomed.contains(p))
                || picked.iter().any(|a| a.popup.as_ref() == Some(&link.id));
            if link.subtype == AnnotSubtype::Popup && parented && !doomed.contains(&link.id) {
                doomed.push(link.id.clone());
            }
        }
    }
    if doomed.is_empty() {
        return Ok((Vec::new(), Vec::new()));
    }
    let mut removed = Vec::new();
    for (index, (_, links)) in all.iter().enumerate() {
        for link in links.iter().filter(|l| doomed.contains(&l.id)) {
            removed.push(
                Removed::new(RemovedKind::Annotation, link.id.as_lamina_id().obj_ref().map(|r| r.num))
                    .at(u32::try_from(index).ok())
                    .of_subtype(Some(String::from_utf8_lossy(link.subtype.name()).into_owned())),
            );
        }
    }
    let pages = remove_annotations(doc, &all, &doomed)?;
    Ok((removed, pages))
}

/// Every comment and markup annotation (all but links, widgets and popups), except unapplied
/// redactions: removing one hides nothing and drops the only sign that the redaction never
/// happened (decided by the owner, #907).
pub(super) fn comments(link: &AnnotLink) -> bool {
    !plain(link) && link.subtype != AnnotSubtype::Redact
}

/// The unapplied redactions [`comments`] keeps, by object number.
pub(super) fn redactions(doc: &laminapdf_model::Document) -> Result<Vec<u32>> {
    Ok(every_annotation(doc)?
        .iter()
        .flat_map(|(_, links)| links)
        .filter(|l| l.subtype == AnnotSubtype::Redact)
        .filter_map(|l| l.id.as_lamina_id().obj_ref().map(|r| r.num))
        .collect())
}

/// `FileAttachment` annotations.
pub(super) fn file_attachments(link: &AnnotLink) -> bool {
    link.subtype == AnnotSubtype::FileAttachment
}
