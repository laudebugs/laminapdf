//! [`StripAttachments`](super::StripAttachments)'s removals: the `/EmbeddedFiles` name tree,
//! every `/AF` entry, `FileAttachment` annotations, a portfolio's `/Collection`, and the file
//! specifications and embedded streams themselves (ISO 32000-2 §7.11.4, §14.13, §12.3.5).

use std::collections::BTreeSet;

use laminapdf_cos::tolerant;
use laminapdf_model::{PageId, set_catalog_entry, set_names_entry};

use super::annotations;
use super::report::{Removed, RemovedKind, SanitiseReport};
use super::walk::{delete, dict_of, direct_annotations, every_object, number, take_keys};
use crate::error::Result;

pub(super) fn strip(
    doc: &mut laminapdf_model::Document,
    report: &mut SanitiseReport,
    pages: &mut BTreeSet<PageId>,
) -> Result<()> {
    // The disclosure scan's own list, so every file `laminapdf reveal` names is named here.
    let files = doc.disclosure()?.attachments;
    let catalog_num = doc.trailer().get("Root").and_then(number);
    let catalog = doc.catalog()?;
    if let Some(names) = catalog.get("Names")
        && let Some(names) = tolerant(doc.cos().deref(names))?
        && names.as_dict().is_some_and(|d| d.contains_key("EmbeddedFiles"))
    {
        set_names_entry(&mut doc.cos_mut().edit(), "EmbeddedFiles", None)?;
    }
    if let Some(collection) = catalog.get("Collection") {
        report
            .attachments
            .push(Removed::new(RemovedKind::Collection, number(collection)).held_by(catalog_num));
        set_catalog_entry(&mut doc.cos_mut().edit(), "Collection", None)?;
    }
    let (annots, touched) = annotations::remove(doc, annotations::file_attachments)?;
    report.attachments.extend(annots);
    pages.extend(touched);
    for (num, object) in every_object(doc)? {
        if !dict_of(&object).is_some_and(|d| d.contains_key("AF")) {
            continue;
        }
        if let Some(Some(af)) = take_keys(doc, num, &["AF"])?.into_iter().next() {
            report
                .attachments
                .push(Removed::new(RemovedKind::AssociatedFiles, number(&af)).held_by(Some(num)));
        }
    }
    direct_annotations(doc, |_, dict, page| {
        Ok(match dict.remove("AF") {
            Some(af) => {
                report
                    .attachments
                    .push(Removed::new(RemovedKind::AssociatedFiles, number(&af)).held_by(Some(page)));
                true
            }
            None => false,
        })
    })?;
    for file in files {
        report
            .attachments
            .push(Removed::new(RemovedKind::EmbeddedFile, file.object));
        let Some(num) = file.object else { continue };
        // The embedded streams go with their specification, which nothing else should name.
        let ef = tolerant(doc.object(num))?
            .as_deref()
            .and_then(dict_of)
            .and_then(|spec| spec.get("EF").cloned());
        let streams: Vec<u32> = match ef {
            Some(ef) => tolerant(doc.cos().deref(&ef))?
                .and_then(|ef| ef.as_dict().map(|d| d.iter().filter_map(|(_, v)| number(v)).collect()))
                .unwrap_or_default(),
            None => Vec::new(),
        };
        delete(doc, num)?;
        for stream in streams {
            delete(doc, stream)?;
        }
    }
    Ok(())
}
