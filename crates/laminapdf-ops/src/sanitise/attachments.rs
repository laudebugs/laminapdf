//! [`StripAttachments`](super::StripAttachments)'s removals: the `/EmbeddedFiles` name tree,
//! every `/AF` entry, `FileAttachment` annotations, a portfolio's `/Collection`, and the file
//! specifications and embedded streams themselves (ISO 32000-2 §7.11.4, §14.13, §12.3.5).

use std::collections::BTreeSet;

use laminapdf_cos::tolerant;
use laminapdf_model::{PageId, set_names_entry};

use super::annotations;
use super::report::{Removed, RemovedKind, SanitiseReport};
use super::walk::{Budget, delete, dict_of, edit_every_dict, number};
use crate::error::Result;

pub(super) fn strip(
    doc: &mut laminapdf_model::Document,
    report: &mut SanitiseReport,
    pages: &mut BTreeSet<PageId>,
    budget: &mut Budget,
) -> Result<()> {
    // The disclosure scan's own list, so every file `laminapdf reveal` names is named here.
    let files = doc.disclosure()?.attachments;
    let catalog = doc.catalog()?;
    if let Some(names) = catalog.get("Names")
        && let Some(names) = tolerant(doc.cos().deref(names))?
        && names.as_dict().is_some_and(|d| d.contains_key("EmbeddedFiles"))
    {
        set_names_entry(&mut doc.cos_mut().edit(), "EmbeddedFiles", None)?;
    }
    let (annots, touched) = annotations::remove(doc, annotations::file_attachments, false, budget)?;
    report.attachments.extend(annots);
    pages.extend(touched);
    let specs: BTreeSet<u32> = files.iter().filter_map(|f| f.object).collect();
    // Each file specification's embedded streams, read before the walk below takes its `/EF`.
    let mut streams: Vec<u32> = Vec::new();
    for num in &specs {
        budget.charge()?;
        let ef = tolerant(doc.object(*num))?
            .as_deref()
            .and_then(dict_of)
            .and_then(|spec| spec.get("EF").cloned());
        if let Some(ef) = ef
            && let Some(ef) = tolerant(doc.cos().deref(&ef))?
            && let Some(ef) = ef.as_dict()
        {
            streams.extend(ef.iter().filter_map(|(_, v)| number(v)));
        }
    }
    // Every `/AF`, and every embedded file a direct file specification holds (in an action, a
    // direct annotation), in any dictionary at any depth.
    let found = &mut report.attachments;
    edit_every_dict(doc, budget, |_, dict, holder| {
        let mut changed = false;
        if let Some(af) = dict.remove("AF") {
            found.push(Removed::new(RemovedKind::AssociatedFiles, number(&af)).held_by(Some(holder)));
            changed = true;
        }
        if let Some(ef) = dict.remove("EF") {
            if !specs.contains(&holder) {
                found.push(Removed::new(RemovedKind::EmbeddedFile, number(&ef)).held_by(Some(holder)));
            }
            changed = true;
        }
        if let Some(collection) = dict.remove("Collection") {
            found.push(Removed::new(RemovedKind::Collection, number(&collection)).held_by(Some(holder)));
            changed = true;
        }
        Ok(changed)
    })?;
    for file in files {
        report
            .attachments
            .push(Removed::new(RemovedKind::EmbeddedFile, file.object));
        if let Some(num) = file.object {
            delete(doc, num)?;
        }
    }
    for stream in streams {
        delete(doc, stream)?;
    }
    Ok(())
}
