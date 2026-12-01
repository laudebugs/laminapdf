//! The fields a document's signatures lock ([E8 plan §5]), for the ops crate's calculations:
//! the same rule the planner applies to a `SetFieldValue`, so a total the planner would refuse
//! is the total a calculation skips.
//!
//! [E8 plan §5]: https://github.com/laudebugs/laminapdf/blob/main/docs/plans/editor/e8-form-filling.md#5-saving-and-the-save-constraint

use std::collections::BTreeSet;

use laminapdf_model::{FieldId, TerminalField};
use laminapdf_ops::{FieldLocks, ModificationClass};

use laminapdf_cos::Document as Cos;

use crate::constraint::{DocMdpPermission, SignatureInfo};
use crate::detect::signatures;
use crate::error::{Result, SaveError};
use crate::lock::Lock;

/// Reads a document's `FieldMDP` locks and signature fields' `/Lock` (§12.8.2.4, §12.7.5.5):
/// a field is locked when a change to its value would break one. Set it with
/// [`laminapdf_ops::Document::with_field_locks`].
///
/// Added in 0.6.0.
#[derive(Debug, Clone, Copy, Default)]
pub struct SignatureLocks;

impl FieldLocks for SignatureLocks {
    fn locked(
        &self,
        doc: &laminapdf_model::Document,
        fields: &[&TerminalField],
    ) -> laminapdf_cos::Result<BTreeSet<FieldId>> {
        let found = match signatures(doc.cos()) {
            Ok(found) => found,
            Err(SaveError::Cos(e)) => return Err(e),
            // Signatures that can't be read lock every field, as ADR 0007 reads lock names it
            // can't read.
            Err(_) => return Ok(fields.iter().map(|f| f.id.clone()).collect()),
        };
        Ok(fields
            .iter()
            .filter(|f| {
                found
                    .field_violations(&f.id, Some(&f.name), ModificationClass::FormFill)
                    .next()
                    .is_some()
            })
            .map(|f| f.id.clone())
            .collect())
    }
}

/// One signature's field lock: a `FieldMDP` transform or the `/Lock` of its field.
///
/// Added in 0.7.0.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct SignatureFieldLock {
    /// The signature that carries the lock.
    pub signature: SignatureInfo,
    /// The fields it locks.
    pub lock: Lock,
}

/// The field locks of every signature of `doc`, as the planner reads them (ADR 0007 §12): the
/// revision classifier asks the same table, so what the editor lets through the validator
/// does not flag.
///
/// # Errors
/// What reading the signatures fails with (unavailable input, hard limits).
///
/// Added in 0.7.0.
pub fn signature_locks(doc: &Cos) -> Result<Vec<SignatureFieldLock>> {
    Ok(signatures(doc)?
        .field_locks()
        .into_iter()
        .map(|(signature, lock)| SignatureFieldLock { signature, lock })
        .collect())
}

/// One signature's own `DocMDP` permission: a certification's, or the `/P` of an approval
/// signature's field `/Lock`.
///
/// Added in 0.7.0.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct SignaturePermission {
    /// The signature that carries it.
    pub signature: SignatureInfo,
    /// What later changes it allows.
    pub permission: DocMdpPermission,
}

/// The `DocMDP` permission each signature of `doc` holds, as the planner enforces it
/// ([`signature_locks`] reads the field locks): the strictest of them and the certification's
/// is what holds a later change.
///
/// # Errors
/// What reading the signatures fails with (unavailable input, hard limits).
///
/// Added in 0.7.0.
pub fn signature_permissions(doc: &Cos) -> Result<Vec<SignaturePermission>> {
    Ok(signatures(doc)?
        .permissions()
        .into_iter()
        .map(|(signature, permission)| SignaturePermission { signature, permission })
        .collect())
}
