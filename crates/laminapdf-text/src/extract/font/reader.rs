//! Reading a font's dictionaries tolerantly: every problem becomes an issue flag, never an error.

use std::sync::Arc;

use laminapdf_cos::{Document, Result, absent_if_malformed};
use laminapdf_syntax::{Dict, Object};

use super::Issues;
use super::program::Program;

/// Reads entries, resolving references; a malformed object reads as absent and is noted, and
/// any other error ends the load ([`absent_if_malformed`]).
pub(super) struct Reader<'d> {
    pub(super) doc: &'d Document,
    pub(super) issues: Issues,
}

impl Reader<'_> {
    pub(super) fn get(&mut self, dict: &Dict, key: &str) -> Result<Option<Arc<Object>>> {
        let Some(value) = dict.get(key) else { return Ok(None) };
        Ok(self
            .noted(self.doc.deref(value))?
            .map(laminapdf_cos::Resolved::into_arc))
    }

    /// The name under `key`, empty when there is none. Any value may be written as a reference
    /// (ISO 32000-2 §7.3.10), so a `/BaseFont` or `/Subtype` that points at its name object
    /// reads as that name; read unresolved, it read as no name at all.
    pub(super) fn name(&mut self, dict: &Dict, key: &str) -> Result<Vec<u8>> {
        let object = self.get(dict, key)?;
        Ok(name_of(object.as_deref()).unwrap_or_default().to_vec())
    }

    /// `value` resolved; a malformed object reads as absent and is noted.
    pub(super) fn resolve(&mut self, value: &Object) -> Result<Option<Arc<Object>>> {
        Ok(self
            .noted(self.doc.deref(value))?
            .map(laminapdf_cos::Resolved::into_arc))
    }

    pub(super) fn dict(&mut self, dict: &Dict, key: &str) -> Result<Option<Dict>> {
        Ok(self.get(dict, key)?.and_then(|o| match &*o {
            Object::Dict(d) => Some(d.clone()),
            Object::Stream(s) => Some(s.dict.clone()),
            _ => None,
        }))
    }

    pub(super) fn number(&mut self, dict: &Dict, key: &str) -> Result<Option<f64>> {
        Ok(self.get(dict, key)?.and_then(|o| o.as_f64()))
    }

    /// A stream's decoded bytes; a stream that can't be decoded reads as absent.
    pub(super) fn stream(&mut self, object: &Object) -> Result<Option<Vec<u8>>> {
        let Object::Stream(stream) = object else {
            return Ok(None);
        };
        self.noted(self.doc.decode_stream(stream))
    }

    /// `result` read with [`absent_if_malformed`], a malformed object noted as a font issue.
    pub(super) fn noted<T>(&mut self, result: Result<T>) -> Result<Option<T>> {
        let value = absent_if_malformed(result)?;
        self.issues.font |= value.is_none();
        Ok(value)
    }

    /// The numbers of an array (non-numbers dropped, and noted; an error
    /// [`absent_if_malformed`] returns while resolving an element ends the load).
    pub(super) fn numbers(&mut self, object: &Object) -> Result<Vec<f64>> {
        let Some(items) = object.as_array() else {
            self.issues.font = true;
            return Ok(Vec::new());
        };
        let mut out = Vec::with_capacity(items.len());
        for item in items {
            let value = absent_if_malformed(self.doc.deref(item))?.and_then(|resolved| resolved.as_f64());
            match value {
                Some(n) if n.is_finite() => out.push(n),
                _ => self.issues.font = true,
            }
        }
        Ok(out)
    }

    /// The numbers of an array with every slot kept: an element that isn't a finite number
    /// becomes `fill` (viewers keep the slot, so the values after it stay where they
    /// are), and the second value says whether any did. Not an array is no numbers and a flaw.
    pub(super) fn numbers_kept(&mut self, object: &Object, fill: f64) -> Result<(Vec<f64>, bool)> {
        let Some(items) = object.as_array() else {
            self.issues.font = true;
            return Ok((Vec::new(), true));
        };
        let mut out = Vec::with_capacity(items.len());
        let mut flawed = false;
        for item in items {
            let value = absent_if_malformed(self.doc.deref(item))?.and_then(|resolved| resolved.as_f64());
            match value {
                Some(n) if n.is_finite() => out.push(n),
                _ => {
                    self.issues.font = true;
                    flawed = true;
                    out.push(fill);
                }
            }
        }
        Ok((out, flawed))
    }

    /// The embedded font program of a descriptor: the first of `/FontFile`, `/FontFile2`
    /// and `/FontFile3` that [`Program`] reads. A TrueType or OpenType program also gives
    /// glyphs their text, so one that can't be decoded is a font issue, as before; a Type 1
    /// or bare CFF program gives only ink boxes, which a glyph can go without, so one that
    /// can't be decoded or parsed is passed over quietly.
    pub(super) fn program(&mut self, descriptor: Option<&Dict>) -> Result<Option<Program>> {
        let Some(descriptor) = descriptor else { return Ok(None) };
        for key in ["FontFile", "FontFile2", "FontFile3"] {
            let Some(object) = self.get(descriptor, key)? else {
                continue;
            };
            let Object::Stream(stream) = &*object else { continue };
            let subtype = self.name(&stream.dict, "Subtype")?;
            let bytes = if Program::gives_text(key, &subtype) {
                self.stream(&object)?
            } else {
                match self.doc.decode_stream(stream) {
                    Ok(bytes) => Some(bytes),
                    Err(e) if e.must_propagate() => return Err(e),
                    Err(_) => None,
                }
            };
            if let Some(program) = bytes.and_then(|bytes| Program::new(key, &subtype, bytes)) {
                return Ok(Some(program));
            }
        }
        Ok(None)
    }
}

/// A non-negative whole number that fits a `u32` (CIDs, codes, flags), else `None`.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "checked: finite, whole, within 0..=u32::MAX"
)]
pub(super) fn whole(n: f64) -> Option<u32> {
    (n.is_finite() && n >= 0.0 && n.fract() == 0.0 && n <= f64::from(u32::MAX)).then_some(n as u32)
}

pub(super) fn name_of(object: Option<&Object>) -> Option<&[u8]> {
    match object {
        Some(Object::Name(name)) => Some(&name.0),
        _ => None,
    }
}
