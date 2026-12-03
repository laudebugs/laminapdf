//! [`StripMetadata`](super::StripMetadata)'s removals: the Info dictionary, the XMP packet,
//! every other `/Metadata` stream, `/PieceInfo`, `/LastModified` and thumbnails, in any
//! dictionary at any depth (ISO 32000-2 §14.3, §14.5, §12.3.4, §14.6).

use std::collections::{BTreeMap, BTreeSet};

use laminapdf_cos::{Object, tolerant};
use laminapdf_model::set_catalog_entry;
use laminapdf_model::xmp::PacketState;

use super::report::{Removed, RemovedKind, SanitiseReport, SanitiseWarning};
use super::walk::{Budget, delete, dict_of, edit_every_dict, every_object, exists, name, number, reference_counts};
use crate::error::Result;

pub(super) fn strip(doc: &mut laminapdf_model::Document, report: &mut SanitiseReport, budget: &Budget) -> Result<()> {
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
    // An object is deleted with its key only when that key was its one reference and it is what
    // the key says it holds; otherwise only the key goes (a `/Thumb` that is also the page's
    // image, a malformed `/Metadata` naming the page tree), and the rewrite drops what nothing
    // references any more.
    let counts = reference_counts(doc, budget)?;
    let mut dropped: BTreeMap<u32, usize> = BTreeMap::new();
    let mut doomed: BTreeSet<u32> = BTreeSet::new();
    // The streams a `/Metadata` key named: each must be gone once nothing else names it, and one
    // something else still names fails the op rather than ship its packet.
    let mut named: BTreeSet<u32> = BTreeSet::new();
    let mut trailer = doc.trailer().clone();
    if let Some(info) = trailer.remove("Info") {
        doc.cos_mut().edit().set_trailer(trailer);
        report.metadata.push(Removed::new(RemovedKind::Info, number(&info)));
        if let Some(num) = number(&info) {
            *dropped.entry(num).or_default() += 1;
            if counts.get(&num) == Some(&1) && is(doc, num, Holds::Info)? {
                doomed.insert(num);
            }
        }
    }
    let catalog_num = doc.trailer().get("Root").and_then(number);
    if let Some(xmp) = doc.catalog()?.get("Metadata").cloned() {
        set_catalog_entry(&mut doc.cos_mut().edit(), "Metadata", None)?;
        report
            .metadata
            .push(Removed::new(RemovedKind::Xmp, number(&xmp)).held_by(catalog_num));
        if let Some(num) = number(&xmp) {
            named.insert(num);
            *dropped.entry(num).or_default() += 1;
            if counts.get(&num) == Some(&1) && is(doc, num, Holds::Metadata)? {
                doomed.insert(num);
            }
        }
    }
    // Then every dictionary of every object, its direct ones too, whatever its `/Type` says.
    let mut candidates: Vec<(u32, Holds)> = Vec::new();
    let found = &mut report.metadata;
    edit_every_dict(doc, budget, |_, dict, holder| {
        let mut changed = false;
        for (key, kind) in KEYS {
            let Some(value) = dict.remove(key) else { continue };
            changed = true;
            let object = number(&value);
            if let Some(n) = object {
                *dropped.entry(n).or_default() += 1;
                match kind {
                    RemovedKind::MetadataStream => {
                        named.insert(n);
                        candidates.push((n, Holds::Metadata));
                    }
                    RemovedKind::Thumbnail => candidates.push((n, Holds::Image)),
                    _ => {}
                }
            }
            found.push(Removed::new(kind, object).held_by(Some(holder)));
        }
        Ok(changed)
    })?;
    for (num, holds) in candidates {
        if counts.get(&num) == Some(&1) && is(doc, num, holds)? {
            doomed.insert(num);
        }
    }
    for num in &doomed {
        delete(doc, *num)?;
    }
    // A metadata stream (typed `/Metadata`, or an XML packet) nothing references any more
    // still holds its packet.
    for (num, object) in every_object(doc, budget)? {
        let left = counts
            .get(&num)
            .copied()
            .unwrap_or(0)
            .saturating_sub(dropped.get(&num).copied().unwrap_or(0));
        let packet = match &*object {
            Object::Stream(_) => is(doc, num, Holds::Metadata)?,
            other => match dict_of(other) {
                Some(d) => name(doc, d, "Type")?.as_deref() == Some(b"Metadata"),
                None => false,
            },
        };
        // One still referenced elsewhere stays, and the scan after the removals fails the op.
        if left == 0 && packet {
            report
                .metadata
                .push(Removed::new(RemovedKind::MetadataStream, Some(num)));
            delete(doc, num)?;
        }
    }
    still_named(doc, &named, &counts, &dropped, budget)
}

/// Fails when a stream a removed `/Metadata` key named is still named by something else, unless
/// it is positively typed as something else (an image, a form, a font file…) and its data
/// doesn't read as a packet either: the save would write it. The type decides without reading
/// the data, so a packet the sniff can't read (compressed past a limit, UTF-16, a bare RDF
/// block) still fails the op.
fn still_named(
    doc: &mut laminapdf_model::Document,
    named: &BTreeSet<u32>,
    counts: &BTreeMap<u32, usize>,
    dropped: &BTreeMap<u32, usize>,
    budget: &Budget,
) -> Result<()> {
    let mut kept = 0;
    for &num in named {
        let left = counts
            .get(&num)
            .copied()
            .unwrap_or(0)
            .saturating_sub(dropped.get(&num).copied().unwrap_or(0));
        if left == 0 || !exists(doc, num)? {
            continue;
        }
        let Some(object) = tolerant(doc.object(num))? else {
            continue;
        };
        let Object::Stream(st) = &*object else { continue };
        if is(doc, num, Holds::Metadata)? || !typed_other(doc, &st.dict)? || holds_xmp(doc, st, budget)? {
            kept += 1;
        }
    }
    if kept > 0 {
        return Err(crate::error::Error::SanitiseIncomplete(kept));
    }
    Ok(())
}

/// Whether a stream's dictionary says it is something other than metadata, with the keys that
/// kind needs, so one key added to a packet's stream doesn't pass it off: an image, a form or
/// PostScript XObject, a font file (`/Subtype`, or a positive `/Length1`), an embedded file, a
/// tiling pattern, a function, a mesh shading, or an object or cross-reference stream. Names
/// are read through references.
fn typed_other(doc: &laminapdf_model::Document, dict: &laminapdf_cos::Dict) -> Result<bool> {
    let kind = name(doc, dict, "Type")?;
    let subtype = name(doc, dict, "Subtype")?;
    let has = |keys: &[&str]| keys.iter().all(|k| dict.contains_key(k));
    let by_kind = match kind.as_deref() {
        Some(b"EmbeddedFile") => true,
        Some(b"ObjStm") => has(&["N", "First"]),
        Some(b"XRef") => has(&["W", "Size"]),
        _ => false,
    };
    let by_subtype = match subtype.as_deref() {
        Some(b"Image") => has(&["Width", "Height"]),
        Some(b"Form") => has(&["BBox"]),
        Some(b"PS" | b"Type1C" | b"CIDFontType0C" | b"OpenType") => true,
        _ => false,
    };
    Ok(by_kind
        || by_subtype
        || dict.get_int("Length1").is_some_and(|n| n > 0)
        || (has(&["PatternType", "BBox", "XStep", "YStep"]))
        || has(&["FunctionType", "Domain"])
        || has(&["ShadingType", "ColorSpace"]))
}

/// How much of a stream [`holds_xmp`] decodes.
const SNIFF_BYTES: usize = 64 * 1024;

/// Whether the first [`SNIFF_BYTES`] of a stream's decoded data read as XMP or RDF, as bytes or
/// with their NULs dropped (UTF-16 and UTF-32 text); a stream that can't be decoded counts as
/// one that does. Each 4 KiB read is charged to `budget`.
fn holds_xmp(doc: &laminapdf_model::Document, st: &laminapdf_cos::Stream, budget: &Budget) -> Result<bool> {
    budget.charge()?;
    let Some((data, _)) = tolerant(doc.decode_stream_prefix(st, SNIFF_BYTES))? else {
        return Ok(true);
    };
    for _ in 0..data.len() / 4096 {
        budget.charge()?;
    }
    let narrow: Vec<u8> = data.iter().copied().filter(|b| *b != 0).collect();
    let markers: [&[u8]; 5] = [
        b"xmpmeta",
        b"<?xpacket",
        b"adobe:ns:meta",
        b"rdf:RDF",
        b"22-rdf-syntax-ns",
    ];
    Ok([data.as_slice(), narrow.as_slice()]
        .iter()
        .any(|bytes| markers.iter().any(|m| bytes.windows(m.len()).any(|w| w == *m))))
}

/// What a removed key says its object holds.
#[derive(Clone, Copy)]
enum Holds {
    /// The document information: a dictionary.
    Info,
    /// A metadata stream: a stream typed `/Metadata` or of subtype `/XML`.
    Metadata,
    /// A thumbnail: a stream that is no other kind of object (untyped, or an image).
    Image,
}

/// Whether object `num` is what `holds` says, its `/Type` and `/Subtype` read through a
/// reference.
fn is(doc: &laminapdf_model::Document, num: u32, holds: Holds) -> Result<bool> {
    let Some(object) = tolerant(doc.object(num))? else {
        return Ok(false);
    };
    Ok(match (holds, &*object) {
        (Holds::Info, Object::Dict(d)) => d.get("Type").is_none(),
        (Holds::Metadata, Object::Stream(st)) => {
            name(doc, &st.dict, "Type")?.as_deref() == Some(b"Metadata")
                || name(doc, &st.dict, "Subtype")?.as_deref() == Some(b"XML")
        }
        (Holds::Image, Object::Stream(st)) => {
            matches!(name(doc, &st.dict, "Type")?.as_deref(), None | Some(b"XObject"))
                && matches!(name(doc, &st.dict, "Subtype")?.as_deref(), None | Some(b"Image"))
        }
        _ => false,
    })
}

/// The keys [`strip`] takes out of every dictionary, each with what it holds.
const KEYS: [(&str, RemovedKind); 4] = [
    ("Metadata", RemovedKind::MetadataStream),
    ("PieceInfo", RemovedKind::PieceInfo),
    ("Thumb", RemovedKind::Thumbnail),
    ("LastModified", RemovedKind::LastModified),
];
