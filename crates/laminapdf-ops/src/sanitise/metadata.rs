//! [`StripMetadata`](super::StripMetadata)'s removals: the Info dictionary, the XMP packet,
//! object-level metadata streams, `/PieceInfo` and page thumbnails (ISO 32000-2 §14.3, §14.5,
//! §12.3.4).

use laminapdf_model::set_catalog_entry;
use laminapdf_model::xmp::PacketState;

use super::report::{Removed, RemovedKind, SanitiseReport, SanitiseWarning};
use super::walk::{delete, dict_of, every_object, exists, number, take_keys};
use crate::error::Result;

pub(super) fn strip(doc: &mut laminapdf_model::Document, report: &mut SanitiseReport) -> Result<()> {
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
    for (num, object) in every_object(doc)? {
        let Some(dict) = dict_of(&object) else { continue };
        if dict.get_name("Type") == Some(b"Metadata") {
            if !exists(doc, num)? {
                continue; // Deleted with the object that held it, and listed there.
            }
            // A metadata stream nothing references any more still holds its packet.
            report
                .metadata
                .push(Removed::new(RemovedKind::MetadataStream, Some(num)));
            delete(doc, num)?;
            continue;
        }
        let page = dict.get_name("Type") == Some(b"Page");
        let keys: &[&str] = if page {
            &["Metadata", "PieceInfo", "Thumb"]
        } else {
            &["Metadata", "PieceInfo"]
        };
        if !keys.iter().any(|k| dict.contains_key(k)) {
            continue;
        }
        let taken = take_keys(doc, num, keys)?;
        let kinds = [
            RemovedKind::MetadataStream,
            RemovedKind::PieceInfo,
            RemovedKind::Thumbnail,
        ];
        for (value, kind) in taken.into_iter().zip(kinds) {
            let Some(value) = value else { continue };
            let object = number(&value);
            // A `/PieceInfo` dictionary is the object's own data; a metadata stream or a
            // thumbnail is an object of its own, deleted so nothing else can still reach it.
            if kind != RemovedKind::PieceInfo
                && let Some(n) = object
            {
                delete(doc, n)?;
                // Listed under its own number once, not again by the walk.
                report
                    .metadata
                    .retain(|r| !(r.kind == kind && r.object == Some(n) && r.holder.is_none()));
            }
            report.metadata.push(Removed::new(kind, object).held_by(Some(num)));
        }
    }
    Ok(())
}
