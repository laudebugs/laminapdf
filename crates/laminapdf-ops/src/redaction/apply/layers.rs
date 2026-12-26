//! What removing glyphs from the page content would leave elsewhere on the page, so applying
//! refuses it until the todos that scrub those places land (E12 plan §3.3, §3.6): replacement
//! text in a named property list of the page's resources, and a Type 3 glyph procedure that
//! shows text or draws a form, which stays in the font when the glyph leaves the page.

use std::collections::BTreeSet;

use laminapdf_content::{ContentIter, ContentOps, Lexed};
use laminapdf_cos::{Dict, ObjRef, Object, tolerant};

use crate::error::Result;

/// What the checks read: the document and the page's resources.
pub(super) struct Page<'a> {
    pub(super) doc: &'a laminapdf_model::Document,
    pub(super) resources: Option<&'a Dict>,
}

impl Page<'_> {
    /// The dictionary `value` names, resolved.
    fn dict(&self, value: &Object) -> Result<Option<Dict>> {
        Ok(tolerant(self.doc.cos().deref(value))?
            .as_deref()
            .and_then(Object::as_dict)
            .cloned())
    }

    /// The entries of the resource category `category`.
    fn category(&self, category: &str) -> Result<Option<Dict>> {
        match self.resources.and_then(|r| r.get(category)) {
            Some(value) => self.dict(value),
            None => Ok(None),
        }
    }

    /// Whether a marked-content sequence holding one of `operators` (the shows of removed
    /// glyphs) names a property list in the resources with replacement text (`/ActualText`,
    /// `/Alt`, `/E`). An inline list is cleared where it stands; a named one is shared by the
    /// resources, which the structure-tree todo scrubs.
    pub(super) fn named_text_around(&self, ir: &ContentOps, operators: &BTreeSet<usize>) -> Result<bool> {
        let Some(lists) = self.category("Properties")? else {
            return Ok(false);
        };
        for seq in ir.marked() {
            let end = seq.end.unwrap_or(usize::MAX);
            if operators.range(seq.begin..=end).next().is_none() {
                continue;
            }
            let Some([Object::Name(tag), Object::Name(name), ..]) = ir
                .operators()
                .get(seq.begin)
                .map(laminapdf_content::ContentOp::operands)
            else {
                continue;
            };
            if tag.as_bytes() == b"OC" {
                continue;
            }
            let Some((_, value)) = lists.iter().find(|(key, _)| key.as_bytes() == name.as_bytes()) else {
                continue;
            };
            if let Some(list) = self.dict(value)?
                && ["ActualText", "Alt", "E"].iter().any(|k| list.get(k).is_some())
            {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Whether a Type 3 font of the page that `takes` picks has a glyph procedure that shows
    /// text or draws an `XObject`: removing a glyph from the page leaves its procedure in the
    /// font, so what that draws stays in the file until fonts are cut. `takes` is asked with
    /// each font's object (`None` for a direct dictionary): whether a removed glyph is in it.
    /// `step` is charged per operator read.
    pub(super) fn type3_procedures_show_text(
        &self,
        takes: &dyn Fn(Option<ObjRef>) -> bool,
        step: &mut dyn FnMut(usize) -> Result<()>,
    ) -> Result<bool> {
        let Some(fonts) = self.category("Font")? else {
            return Ok(false);
        };
        for (_, value) in fonts.iter() {
            if !takes(value.as_ref()) {
                continue;
            }
            let Some(font) = self.dict(value)? else { continue };
            if font.get_name("Subtype") != Some(b"Type3".as_slice()) {
                continue;
            }
            let Some(procedures) = font.get("CharProcs").map(|p| self.dict(p)).transpose()?.flatten() else {
                continue;
            };
            for (_, procedure) in procedures.iter() {
                let Some(object) = tolerant(self.doc.cos().deref(procedure))? else {
                    continue;
                };
                let Object::Stream(stream) = &*object else {
                    continue;
                };
                // A procedure that can't be decoded can't be judged: it counts as one that shows.
                let Some(bytes) = tolerant(self.doc.cos().decode_stream(stream))? else {
                    return Ok(true);
                };
                step(bytes.len())?;
                let shows = ContentIter::new(&bytes).any(|item| {
                    matches!(item, Ok(Lexed::Op(op)) if matches!(op.operator.keyword(), b"Tj" | b"TJ" | b"'" | b"\"" | b"Do"))
                });
                if shows {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }
}
