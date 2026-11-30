//! The signature dictionary with its fixed-size `/Contents` and `/ByteRange` placeholders, as
//! the signing revision holds it before anything is signed ([ADR 0007] §4).
//!
//! [ADR 0007]: https://github.com/laudebugs/laminapdf/blob/main/docs/decisions/0007-save-planner.md

use laminapdf_cos::{Dict, ObjRef, Object, PdfString};

use super::Sign;
use super::certify::{doc_mdp_reference, field_mdp_reference, set_doc_mdp};
use crate::annot::object_dict;
use crate::error::{Error, Result};
use crate::forms::LockSpec;

/// The digits each `/ByteRange` number holds before it is known: ten, so the real numbers fit
/// (a file of up to 9,999,999,999 bytes) and the array keeps its length.
///
/// Added in 0.7.0.
pub const BYTE_RANGE_WIDTH: usize = 10;

/// `/SigFlags` bits: `SignaturesExist` and `AppendOnly` (ISO 32000-2 §12.7.3).
const SIG_FLAGS: i64 = 3;

/// The objects [`Document::stage_signature`](crate::Document::stage_signature) wrote.
///
/// Added in 0.7.0.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct StagedSignature {
    /// The signature dictionary (the field's `/V`).
    pub signature: ObjRef,
    /// The signature field that holds it.
    pub field: ObjRef,
}

fn text(s: &str) -> Object {
    Object::String(PdfString::literal(laminapdf_syntax::text::encode_text_string(s)))
}

/// The lock the signature writes: the one the request gives, or else the `/Lock` the field
/// holds. A request's lock the field lacks is written as the field's `/Lock` too, through the
/// writer that makes signature fields, and put into `holder` to be set.
fn effective_lock(
    doc: &mut laminapdf_model::Document,
    sign: &Sign,
    held: Option<LockSpec>,
    holder: &mut Dict,
) -> Result<Option<LockSpec>> {
    let Some(given) = sign.params.lock.clone() else {
        return Ok(held);
    };
    if held.is_none() {
        // A `/Lock` the model couldn't read is refused when the request is applied; here the
        // field must still have none, or it would be replaced.
        if holder.contains_key("Lock") {
            return Err(Error::InvalidOp(
                "the field holds a /Lock that can't be read, and it is not replaced",
            ));
        }
        holder.insert("Lock", crate::forms::write_new_lock(doc, &given)?);
    }
    Ok(Some(given))
}

/// Writes the signature dictionary with a zeroed `contents_len`-byte `/Contents`, makes it the
/// field's `/V` and sets `/SigFlags`. A certification adds a `DocMDP` reference and the
/// catalog's `/Perms /DocMDP`; a lock adds a `FieldMDP` reference (and the field's `/Lock`).
pub(crate) fn stage(doc: &mut laminapdf_model::Document, sign: &Sign, contents_len: usize) -> Result<StagedSignature> {
    let super::SignTarget::Field { field } = &sign.target else {
        return Err(Error::InvalidOp("the request names no signature field"));
    };
    let field_ref = field
        .as_lamina_id()
        .obj_ref()
        .ok_or_else(|| Error::UnknownField(field.clone()))?;
    let Some(mut holder) = object_dict(doc, field_ref)? else {
        return Err(Error::UnknownField(field.clone()));
    };
    if contents_len > super::MAX_RESERVE as usize {
        return Err(Error::InvalidOp("a signature's reserve is at most 1 MiB"));
    }
    let params = &sign.params;
    let (held, seed_mdp) = {
        let form = doc.form()?;
        let found = form.field(field);
        (
            found.and_then(|f| f.lock.as_ref().map(LockSpec::from)),
            found.and_then(|f| f.seed.as_ref().and_then(|s| s.mdp)),
        )
    };
    let lock = effective_lock(doc, sign, held, &mut holder)?;
    let catalog = doc.cos().trailer().get("Root").and_then(Object::as_ref);
    let mut references = Vec::new();
    let level = params.certification(lock.as_ref().and_then(|l| l.permission), seed_mdp);
    if let Some(level) = level {
        references.push(doc_mdp_reference(level, catalog));
    }
    if let Some(lock) = &lock {
        // Table 256 requires `/Data` of a `FieldMDP` reference, and it names the catalog.
        let Some(catalog) = catalog else {
            return Err(Error::InvalidOp(
                "a lock needs a document catalog that is an indirect object",
            ));
        };
        references.push(field_mdp_reference(lock.transform_params(), Some(catalog)));
    }
    let big = Object::Integer(10_i64.pow(u32::try_from(BYTE_RANGE_WIDTH).unwrap_or(10)) - 1);
    let mut sig = Dict::new();
    sig.insert("Type", Object::name("Sig"));
    sig.insert("Filter", Object::name("Adobe.PPKLite"));
    sig.insert("SubFilter", Object::name(params.subfilter.pdf_name()));
    // Before `/ByteRange`, so that no name or string in a transform can pass for the placeholders
    // the writer looks for after it.
    if !references.is_empty() {
        sig.insert("Reference", Object::Array(references));
    }
    sig.insert(
        "ByteRange",
        Object::Array(vec![Object::Integer(0), big.clone(), big.clone(), big]),
    );
    sig.insert("Contents", Object::String(PdfString::hex(vec![0; contents_len])));
    sig.insert(
        "M",
        Object::String(PdfString::literal(params.claimed_time.to_pdf_string().into_bytes())),
    );
    for (key, value) in [
        ("Reason", &params.reason),
        ("Location", &params.location),
        ("ContactInfo", &params.contact),
    ] {
        if let Some(value) = value {
            sig.insert(key, text(value));
        }
    }
    let signature = doc.cos_mut().edit().create(Object::Dict(sig))?;
    holder.insert("V", Object::Ref(signature));
    doc.cos_mut().edit().set(field_ref, Object::Dict(holder))?;
    if level.is_some() {
        set_doc_mdp(doc, signature)?;
    }
    crate::forms::or_sig_flags(doc, SIG_FLAGS)?;
    Ok(StagedSignature {
        signature,
        field: field_ref,
    })
}
