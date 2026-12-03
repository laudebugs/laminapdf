//! The pass over every object: metadata streams, `/PieceInfo`, `/Thumb`, embedded files and
//! what holds them, the XMP packet, and the objects nothing references.

use std::collections::BTreeSet;

use laminapdf_cos::{Dict, Object, Result, tolerant};

use super::actions::EXTERNAL_DATA;
use super::{Scan, XmpPacket, len};
use crate::document::Document;
use crate::values::find_bytes as find;

impl Scan<'_> {
    /// Reads every in-use object once and classifies what it finds.
    pub(super) fn objects(&mut self, catalog: &Dict) -> Result<()> {
        let xmp_object = catalog.get("Metadata").and_then(Object::as_ref).map(|r| r.num);
        // A linearized file's hint streams (Annex F.3) carry `/S` and no `/Type`.
        let mut hints: Vec<u32> = Vec::new();
        for item in self.doc.each_object() {
            let (id, Some(obj)) = item? else {
                continue;
            };
            let num = id.num;
            let Some(dict) = obj.as_dict() else {
                continue;
            };
            if dict.get("Linearized").is_some() {
                self.out.linearization.get_or_insert(num);
            }
            if matches!(&*obj, Object::Stream(_)) && dict.get_int("S").is_some() && dict.get("Type").is_none() {
                hints.push(num);
            }
            let kind = self.doc.name_entry(dict, "Type")?;
            if kind.as_deref() == Some(b"Metadata") && Some(num) != xmp_object {
                self.out.metadata_streams.push(num);
            }
            // Its own dictionary or a direct one inside it (an annotation in `/Annots`), or a
            // stream whose data is read from another file.
            let external = matches!(&*obj, Object::Stream(s) if EXTERNAL_DATA.iter().any(|k| s.dict.contains_key(k)));
            if external || self.holds_active(&obj, 0)? {
                self.out.active_holders.push(num);
            }
            if dict.get("PieceInfo").is_some() {
                self.out.piece_info.push(num);
            }
            if dict.get("Thumb").is_some() && kind.as_deref() == Some(b"Page") {
                self.out.thumbnails.push(num);
            }
        }
        if let Some(meta) = catalog.get("Metadata") {
            self.out.xmp = self.xmp(meta)?;
        }
        // The linearization dictionary and hint streams sit outside the object graph by design.
        let mut structural: BTreeSet<u32> = self.out.linearization.into_iter().collect();
        if self.out.linearization.is_some() {
            structural.extend(hints);
        }
        self.out.unreferenced = unreferenced(self.doc, &structural)?;
        Ok(())
    }

    fn xmp(&self, meta: &Object) -> Result<Option<XmpPacket>> {
        let Some(stream) = self.read(meta)? else {
            return Ok(None);
        };
        let Object::Stream(stream) = &*stream else {
            return Ok(None);
        };
        let data = tolerant(self.doc.decode_stream(stream))?;
        let bytes = data.as_ref().map_or(stream.data.len(), Vec::len);
        let namespaces = data.as_deref().map(namespaces).unwrap_or_default();
        Ok(Some(XmpPacket {
            object: meta.as_ref().map(|r| r.num),
            bytes: len(bytes),
            namespaces,
        }))
    }
}

/// How deep [`Scan::holds_active`] looks into an object's own dictionaries and arrays.
const MAX_HOLDER_DEPTH: usize = 32;

impl Scan<'_> {
    /// Whether `obj`, or a direct dictionary inside it, holds active content outside an action:
    /// a 3D stream's `/OnInstantiate`, a rich-media `/Scripts` list or `/RichMediaContent`, named
    /// renditions (`/Names /Renditions`), a reference XObject's external file (a form with
    /// `/Ref`), an output intent's profile named by reference (`/DestOutputProfileRef`), an
    /// image's or form's `/OPI`, or a movie annotation whose movie is another file or on the
    /// web. `/Subtype` is read through a reference. Past [`MAX_HOLDER_DEPTH`] it looks no further: what a sanitise
    /// removes there it finds through its own walk.
    fn holds_active(&mut self, obj: &Object, depth: usize) -> Result<bool> {
        if depth > MAX_HOLDER_DEPTH {
            return Ok(false);
        }
        let dict = match obj {
            Object::Dict(d) => d,
            Object::Stream(s) => &s.dict,
            Object::Array(items) => {
                for item in items {
                    if self.holds_active(item, depth + 1)? {
                        return Ok(true);
                    }
                }
                return Ok(false);
            }
            _ => return Ok(false),
        };
        if [
            "OnInstantiate",
            "Scripts",
            "RichMediaContent",
            "Renditions",
            "DestOutputProfileRef",
        ]
        .iter()
        .any(|k| dict.contains_key(k))
        {
            return Ok(true);
        }
        let subtype = if ["Ref", "OPI", "Movie"].iter().any(|k| dict.contains_key(k)) {
            self.doc.name_entry(dict, "Subtype")?
        } else {
            None
        };
        match subtype.as_deref() {
            Some(b"Form") if dict.contains_key("Ref") => return Ok(true),
            Some(b"Form" | b"Image") if dict.contains_key("OPI") => return Ok(true),
            Some(b"Movie") if self.outward_movie(dict)? => return Ok(true),
            _ => {}
        }
        for (_, v) in dict.iter() {
            if matches!(v, Object::Dict(_) | Object::Array(_)) && self.holds_active(v, depth + 1)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Whether a movie annotation's movie (`/Movie /F`, §13.4) is another file or on the web.
    fn outward_movie(&mut self, annot: &Dict) -> Result<bool> {
        let Some(movie) = annot.get("Movie") else {
            return Ok(false);
        };
        let Some(movie) = self.read(movie)? else {
            return Ok(false);
        };
        let Some(file) = movie.as_dict().and_then(|m| m.get("F")) else {
            return Ok(false);
        };
        self.doc.file_reaches_outside(file, &mut self.targets)
    }
}

/// The namespace URIs `xmlns:prefix="…"` attributes declare in `xml`, once each, in order.
pub(super) fn namespaces(xml: &[u8]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut rest = xml;
    while let Some(at) = find(rest, b"xmlns") {
        rest = rest.get(at + 5..).unwrap_or_default();
        let Some(eq) = rest.iter().position(|&b| b == b'=') else {
            break;
        };
        let value = rest.get(eq + 1..).unwrap_or_default();
        let value = value.trim_ascii_start();
        let Some((&quote, value)) = value.split_first() else {
            break;
        };
        if quote != b'"' && quote != b'\'' {
            continue;
        }
        let Some(end) = value.iter().position(|&b| b == quote) else {
            break;
        };
        let uri = String::from_utf8_lossy(value.get(..end).unwrap_or_default()).into_owned();
        if !uri.is_empty() && !out.contains(&uri) {
            out.push(uri);
        }
        rest = value.get(end..).unwrap_or_default();
    }
    out
}

/// The in-use objects nothing reachable from the trailer's `/Root`, `/Info` and `/Encrypt`
/// references, object and cross-reference streams and `structural` aside.
fn unreferenced(doc: &Document, structural: &BTreeSet<u32>) -> Result<Vec<u32>> {
    let mut reached: BTreeSet<u32> = BTreeSet::new();
    let mut stack: Vec<Object> = ["Root", "Info", "Encrypt"]
        .iter()
        .filter_map(|k| doc.trailer().get(k).cloned())
        .collect();
    while let Some(obj) = stack.pop() {
        match obj {
            Object::Ref(r) => {
                if reached.insert(r.num)
                    && let Some(value) = tolerant(doc.object(r.num))?
                {
                    // A stream's references are in its dictionary; its data isn't copied.
                    match &*value {
                        Object::Stream(s) => stack.extend(s.dict.iter().map(|(_, v)| v.clone())),
                        other => stack.push(other.clone()),
                    }
                }
            }
            Object::Array(items) => stack.extend(items),
            Object::Dict(d) => stack.extend(d.iter().map(|(_, v)| v.clone())),
            Object::Stream(s) => stack.extend(s.dict.iter().map(|(_, v)| v.clone())),
            _ => {}
        }
    }
    let mut out = Vec::new();
    for num in doc.object_numbers() {
        if reached.contains(&num) || structural.contains(&num) {
            continue;
        }
        let structural = tolerant(doc.object(num))?.is_some_and(
            |o| matches!(&*o, Object::Stream(s) if matches!(s.dict.get_name("Type"), Some(b"ObjStm" | b"XRef"))),
        );
        if !structural {
            out.push(num);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::namespaces;

    #[test]
    fn namespaces_are_listed_once_in_order() {
        let xml =
            br#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf='http://www.w3.org/1999/02/22-rdf-syntax-ns#'>
            <rdf:Description xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:x="adobe:ns:meta/"/>"#;
        assert_eq!(
            namespaces(xml),
            [
                "adobe:ns:meta/",
                "http://www.w3.org/1999/02/22-rdf-syntax-ns#",
                "http://purl.org/dc/elements/1.1/"
            ]
        );
    }

    #[test]
    fn a_broken_attribute_ends_the_list_without_failing() {
        assert_eq!(namespaces(b"xmlns:a=\"one\" xmlns:b=unquoted xmlns:c=\"two"), ["one"]);
    }
}
