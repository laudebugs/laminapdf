//! [`StripAnnotations`](super::StripAnnotations)'s removals, and the `FileAttachment`
//! annotations [`StripAttachments`](super::StripAttachments) removes: annotations with their
//! popups and replies, through the same path [`DeleteAnnot`](crate::DeleteAnnot) takes.

use std::collections::BTreeSet;

use laminapdf_cos::{Object, tolerant};
use laminapdf_model::{AnnotId, AnnotLink, AnnotSubtype, PageId};

use super::report::{Removed, RemovedKind};
use super::walk::Budget;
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
/// their flags say (a `Locked` comment is still a comment the person asked to remove). With
/// `orphans`, a popup whose `/Parent` is missing or no kept annotation goes too: it shows a
/// comment, its own `/Contents` or one only its `/Parent` reaches. A kept annotation's `/IRT`
/// to one that went (or that no page lists) goes, so nothing kept reaches a removed comment.
/// Returns the items removed and the pages whose `/Annots` changed.
pub(super) fn remove(
    doc: &mut laminapdf_model::Document,
    chosen: impl Fn(&AnnotLink) -> bool,
    orphans: bool,
    budget: &mut Budget,
) -> Result<(Vec<Removed>, Vec<PageId>)> {
    let all = every_annotation(doc)?;
    let mut doomed: BTreeSet<AnnotId> = BTreeSet::new();
    let mut popups: BTreeSet<AnnotId> = BTreeSet::new();
    for link in all.iter().flat_map(|(_, a)| a) {
        budget.charge()?;
        if chosen(link) {
            doomed.insert(link.id.clone());
            popups.extend(link.popup.iter().cloned());
        }
    }
    let kept: BTreeSet<&AnnotId> = all
        .iter()
        .flat_map(|(_, a)| a)
        .filter(|l| !doomed.contains(&l.id))
        .map(|l| &l.id)
        .collect();
    // A popup shows its parent's comment: it goes with the parent, named either way.
    let mut gone_popups = Vec::new();
    for link in all.iter().flat_map(|(_, a)| a) {
        budget.charge()?;
        if link.subtype != AnnotSubtype::Popup || doomed.contains(&link.id) {
            continue;
        }
        let parent_gone = link.parent.as_ref().is_some_and(|p| doomed.contains(p));
        let orphaned = orphans && link.parent.as_ref().is_none_or(|p| !kept.contains(p) || *p == link.id);
        if parent_gone || orphaned || popups.contains(&link.id) {
            gone_popups.push(link.id.clone());
        }
    }
    doomed.extend(gone_popups);
    let mut removed = Vec::new();
    let mut replies = Vec::new();
    for (index, (_, links)) in all.iter().enumerate() {
        for link in links {
            budget.charge()?;
            if doomed.contains(&link.id) {
                removed.push(
                    Removed::new(RemovedKind::Annotation, link.id.as_lamina_id().obj_ref().map(|r| r.num))
                        .at(u32::try_from(index).ok())
                        .of_subtype(Some(String::from_utf8_lossy(link.subtype.name()).into_owned())),
                );
            } else if link
                .in_reply_to
                .as_ref()
                .is_some_and(|t| doomed.contains(t) || !kept.contains(t))
                && let Some(r) = link.id.as_lamina_id().obj_ref()
            {
                replies.push(r);
            }
        }
    }
    let doomed: Vec<AnnotId> = doomed.into_iter().collect();
    let pages = if doomed.is_empty() {
        Vec::new()
    } else {
        remove_annotations(doc, &all, &doomed)?
    };
    for r in replies {
        if let Some(Object::Dict(mut dict)) = tolerant(doc.object(r.num))?.as_deref().cloned()
            && dict.remove("IRT").is_some()
        {
            doc.cos_mut().edit().set(r, Object::Dict(dict))?;
        }
    }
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
