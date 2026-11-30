//! [`SignError`]: what refuses a signature, one code per variant ([ADR 0026]).
//!
//! [ADR 0026]: https://github.com/laudebugs/laminapdf/blob/main/docs/decisions/0026-error-and-diagnostic-contract.md

use laminapdf_syntax::ErrorKind;

/// Why a signature could not be made.
///
/// Added in 0.7.0.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
#[non_exhaustive]
pub enum SignError {
    /// The CMS doesn't fit the `/Contents` placeholder: prepare again with `reserve` at least
    /// `needed` bytes.
    #[error("the signature needs {needed} bytes and the placeholder holds {held}")]
    PlaceholderTooSmall {
        /// What the CMS takes, in bytes.
        needed: usize,
        /// What the placeholder holds, in bytes.
        held: usize,
    },
    /// The signer's key isn't one lamina signs with: the algorithm, the curve or the
    /// certificate's shape.
    #[error("the signing key isn't supported: {0}")]
    KeyUnsupported(&'static str),
    /// The signer's answer is not what its key's algorithm produces.
    #[error("the signature value is malformed: {0}")]
    BadSignature(&'static str),
    /// The document changed after the signature was prepared, or isn't the document it was
    /// prepared for: nothing was written.
    #[error("the document changed since the signature was prepared")]
    DocumentChanged,
    /// A signature the document holds breaks a structural rule: its dictionary, `/ByteRange`
    /// or `/Contents` is not what a signature is, so nothing about it can be trusted.
    #[error("the signature is malformed: {0}")]
    SignatureMalformed(&'static str),
    /// A signature uses an algorithm, curve, key or sub-filter this validator doesn't accept.
    #[error("the signature's algorithm isn't supported: {0}")]
    SignatureAlgorithmUnsupported(&'static str),
    /// The document's own errors (staging, planning, rebasing).
    #[error(transparent)]
    Ops(#[from] laminapdf_ops::Error),
    /// The save planner's or a writer's refusal.
    #[error(transparent)]
    Save(#[from] laminapdf_save::SaveError),
    /// The signer could not sign: its key could not be read or used, a card refused, a PIN
    /// was cancelled.
    #[error("the signer failed: {0}")]
    Signer(&'static str),
}

impl SignError {
    /// Every code, in the order the variants are declared.
    ///
    /// Added in 0.7.0.
    pub const CODES: [&'static str; 6] = [
        "sign-placeholder-too-small",
        "sign-key-unsupported",
        "sign-signer-failed",
        "sign-document-changed",
        "signature-malformed",
        "signature-algorithm-unsupported",
    ];

    /// A stable kebab-case code; the errors of the layers below report their own.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub const fn code(&self) -> &'static str {
        match self {
            Self::PlaceholderTooSmall { .. } => "sign-placeholder-too-small",
            Self::KeyUnsupported(_) => "sign-key-unsupported",
            Self::BadSignature(_) | Self::Signer(_) => "sign-signer-failed",
            Self::DocumentChanged => "sign-document-changed",
            Self::SignatureMalformed(_) => "signature-malformed",
            Self::SignatureAlgorithmUnsupported(_) => "signature-algorithm-unsupported",
            Self::Ops(e) => e.code(),
            Self::Save(e) => e.code(),
        }
    }

    /// Whose fault it is ([ADR 0026]).
    ///
    /// [ADR 0026]: https://github.com/laudebugs/laminapdf/blob/main/docs/decisions/0026-error-and-diagnostic-contract.md
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub const fn kind(&self) -> ErrorKind {
        match self {
            Self::PlaceholderTooSmall { .. } => ErrorKind::Limit,
            Self::KeyUnsupported(_) => ErrorKind::Unsupported,
            Self::BadSignature(_) | Self::Signer(_) => ErrorKind::Io,
            Self::DocumentChanged => ErrorKind::State,
            Self::SignatureMalformed(_) => ErrorKind::Security,
            Self::SignatureAlgorithmUnsupported(_) => ErrorKind::Unsupported,
            Self::Ops(e) => e.kind(),
            Self::Save(e) => e.kind(),
        }
    }
}

impl SignError {
    /// The signature the caller asked to prepare isn't pending on the document.
    pub(crate) const fn nothing_pending() -> Self {
        Self::Ops(laminapdf_ops::Error::InvalidOp(
            "no signature is pending on the document",
        ))
    }

    /// The prepared file doesn't hold the placeholders where they were written.
    pub(crate) const fn placeholder_lost() -> Self {
        Self::Ops(laminapdf_ops::Error::InvalidOp(
            "the signing revision lost its signature placeholders",
        ))
    }
}

/// `Result` with [`SignError`].
///
/// Added in 0.7.0.
pub type Result<T> = core::result::Result<T, SignError>;

#[cfg(test)]
mod tests {
    use laminapdf_test_fixtures::codes;

    use super::SignError;

    /// One of each variant the crate owns.
    fn samples() -> Vec<SignError> {
        vec![
            SignError::PlaceholderTooSmall {
                needed: 2048,
                held: 1024,
            },
            SignError::KeyUnsupported("a key"),
            SignError::BadSignature("a value"),
            SignError::Signer("a signer"),
            SignError::DocumentChanged,
            SignError::SignatureMalformed("a rule"),
            SignError::SignatureAlgorithmUnsupported("an algorithm"),
        ]
    }

    #[test]
    fn codes_lists_the_code_of_every_variant_in_order() {
        assert_eq!(codes::distinct(samples().iter().map(SignError::code)), SignError::CODES);
    }

    #[test]
    fn every_variant_has_the_kind_codes_json_lists() {
        codes::assert_kinds_match(samples().iter().map(|e| (e.code(), e.kind().as_str())));
    }

    #[test]
    fn an_error_of_a_layer_below_keeps_its_code() {
        assert_eq!(SignError::nothing_pending().code(), "invalid-op");
        assert_eq!(SignError::placeholder_lost().kind().as_str(), "usage");
    }
}
