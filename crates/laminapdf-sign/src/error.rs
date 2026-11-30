//! [`SignError`]: what refuses a signature, one code per variant ([ADR 0026]).
//!
//! [ADR 0026]: https://github.com/laudebugs/laminapdf/blob/main/docs/decisions/0026-error-and-diagnostic-contract.md

use laminapdf_syntax::ErrorKind;

/// Why a signature could not be made.
///
/// Added in 0.7.0.
#[derive(Debug, thiserror::Error)]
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
    /// No [`Sign`](laminapdf_ops::Sign) is pending on the document.
    #[error("no signature is pending on the document")]
    NothingPending,
    /// The signature value is not what the key's algorithm produces.
    #[error("the signature value is malformed: {0}")]
    BadSignature(&'static str),
    /// The prepared file does not have the placeholders where they were written: it was changed.
    #[error("the prepared file lost its signature placeholders")]
    Placeholder,
    /// The document's own errors (staging, planning, rebasing).
    #[error(transparent)]
    Ops(#[from] laminapdf_ops::Error),
    /// The save planner's or a writer's refusal.
    #[error(transparent)]
    Save(#[from] laminapdf_save::SaveError),
    /// The software signer's key could not be read or used.
    #[error("the software signer failed: {0}")]
    Signer(&'static str),
}

impl SignError {
    /// Every code, in the order the variants are declared.
    ///
    /// Added in 0.7.0.
    pub const CODES: [&'static str; 2] = ["sign-placeholder-too-small", "sign-key-unsupported"];

    /// A stable kebab-case code; the errors of the layers below report their own.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            Self::PlaceholderTooSmall { .. } => "sign-placeholder-too-small",
            Self::KeyUnsupported(_) | Self::BadSignature(_) | Self::Signer(_) => "sign-key-unsupported",
            Self::NothingPending | Self::Placeholder => "invalid-op",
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
    pub fn kind(&self) -> ErrorKind {
        match self {
            Self::PlaceholderTooSmall { .. } => ErrorKind::Limit,
            Self::KeyUnsupported(_) | Self::BadSignature(_) | Self::Signer(_) => ErrorKind::Unsupported,
            Self::NothingPending | Self::Placeholder => ErrorKind::Usage,
            Self::Ops(e) => e.kind(),
            Self::Save(e) => e.kind(),
        }
    }
}

/// `Result` with [`SignError`].
pub type Result<T> = core::result::Result<T, SignError>;
