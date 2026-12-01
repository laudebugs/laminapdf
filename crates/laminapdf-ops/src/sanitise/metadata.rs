//! [`StripMetadata`](super::StripMetadata)'s removals: the Info dictionary, the XMP packet,
//! every other `/Metadata` stream, `/PieceInfo`, `/LastModified` and thumbnails, in any
//! dictionary at any depth (ISO 32000-2 §14.3, §14.5, §12.3.4, §14.6).

use laminapdf_model::set_catalog_entry;
use laminapdf_model::xmp::PacketState;

use super::report::{Removed, RemovedKind, SanitiseReport, SanitiseWarning};
use std::collections::BTreeSet;

use super::walk::{Budget, delete, dict_of, edit_every_dict, every_object, number};
use crate::error::Result;

pub(super) fn strip(
    doc: &mut laminapdf_model::Document,
    report: &mut SanitiseReport,
    budget: &mut Budget,
) -> Result<()> {
    // A packet that can't be read claims nothing the file could lose.
    if let Ok(PacketState::Parsed(packet)) = doc.xmp() {
        let claim = SanitiseWarning::ConformanceClaimRemoved {
            pdfa: packet.pdfa_part(),
            pdfua: packet.pdfua_part(),
        };
        if packet.pdfa_part().is_some() || packet.pdfua_part().is_some() {
            report.warnings.push(claim);
        }
    }
    let mut trailer = doc.trailer().clone();
    if let Some(info) = trailer.remove("Info") {
        doc.cos_mut().edit().set_trailer(trailer);
        report.metadata.push(Removed::new(RemovedKind::Info, number(&info)));
        if let Some(num) = number(&info) {
            delete(doc, num)?;
        }
    }
    let catalog_num = doc.trailer().get("Root").and_then(number);
    if let Some(xmp) = doc.catalog()?.get("Metadata").cloned() {
        set_catalog_entry(&mut doc.cos_mut().edit(), "Metadata", None)?;
        report
            .metadata
            .push(Removed::new(RemovedKind::Xmp, number(&xmp)).held_by(catalog_num));
        if let Some(num) = number(&xmp) {
            delete(doc, num)?;
        }
    }
    // Then every dictionary of every object, its direct ones too, whatever its `/Type` says.
    let mut doomed: BTreeSet<u32> = BTreeSet::new();
    let found = &mut report.metadata;
    edit_every_dict(doc, budget, |_, dict, holder| {
        let mut changed = false;
        for (key, kind) in KEYS {
            let Some(value) = dict.remove(key) else { continue };
            changed = true;
            let object = number(&value);
            // `/PieceInfo` and `/LastModified` are the holder's own data; a metadata stream or
            // a thumbnail is an object of its own, deleted so nothing else can still reach it.
            if matches!(kind, RemovedKind::MetadataStream | RemovedKind::Thumbnail) {
                doomed.extend(object);
            }
            found.push(Removed::new(kind, object).held_by(Some(holder)));
        }
        Ok(changed)
    })?;
    for num in &doomed {
        delete(doc, *num)?;
    }
    // A metadata stream nothing references any more still holds its packet.
    for (num, object) in every_object(doc, budget)? {
        if dict_of(&object).is_some_and(|d| d.get_name("Type") == Some(b"Metadata")) && !doomed.contains(&num) {
            report
                .metadata
                .push(Removed::new(RemovedKind::MetadataStream, Some(num)));
            delete(doc, num)?;
        }
    }
    Ok(())
}

/// The keys [`strip`] takes out of every dictionary, each with what it holds.
const KEYS: [(&str, RemovedKind); 4] = [
    ("Metadata", RemovedKind::MetadataStream),
    ("PieceInfo", RemovedKind::PieceInfo),
    ("Thumb", RemovedKind::Thumbnail),
    ("LastModified", RemovedKind::LastModified),
];
