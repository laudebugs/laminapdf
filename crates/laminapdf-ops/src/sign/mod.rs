//! `Sign`: a request to sign the document ([E10 plan §2.2]), and the signature dictionary the
//! two-phase API writes for it.
//!
//! The op holds no key, no signature and no timestamp: those come from outside the document
//! when it is saved. Applying it checks the target and the parameters, creates the signature
//! field when the target is a new one, and records the request on the [`Document`]
//! ([`Document::pending_signing`](crate::Document::pending_signing)); `laminapdf-sign`'s
//! `prepare_signature` and `finish_signature` do the rest. Signing is a barrier ([ADR 0006]
//! §5): a save that commits it clears the undo history.
//!
//! [E10 plan §2.2]: https://github.com/laudebugs/laminapdf/blob/main/docs/plans/editor/e10-signatures.md#22-the-signing-op-f03-f05-f06-f08
//! [ADR 0006]: https://github.com/laudebugs/laminapdf/blob/main/docs/decisions/0006-op-log-and-undo.md
//! [`Document`]: crate::Document

use laminapdf_model::{FieldId, PageId, PdfDate, UserSpaceRect};
use serde::{Deserialize, Serialize};

use crate::annot::{Appearances, object_dict};
use crate::blob::BlobStore;
use crate::error::{Error, Result};
use crate::forms::{CreateField, FieldSpec, LockSpec, WidgetSpec};
use crate::op::Effect;
use crate::wire;

mod certify;
mod stage;

/// The most bytes of CMS [`SignParams::reserve`] may ask for: 1 MiB, far above any chain.
///
/// Added in 0.7.0.
pub const MAX_RESERVE: u32 = 1 << 20;

pub use certify::DocMdpLevel;
pub(crate) use stage::stage;
pub use stage::{BYTE_RANGE_WIDTH, StagedSignature};

/// The `PAdES` level to write (ETSI EN 319 142-1).
///
/// Added in 0.7.0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[non_exhaustive]
pub enum PadesLevel {
    /// Baseline B-B: the signature, its certificate reference and the claimed time. Goes with
    /// `ETSI.CAdES.detached`. The output is built to the profile and checked by pyHanko; the EU
    /// DSS validator has not run on it.
    #[default]
    #[serde(rename = "bb")]
    Bb,
    /// Not PAdES: what `adbe.pkcs7.detached` writes, for viewers without PAdES support.
    #[serde(rename = "none")]
    NotPades,
}

/// The signature's `/SubFilter`, which says how the CMS value is built.
///
/// Added in 0.7.0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[non_exhaustive]
pub enum SubFilter {
    /// `ETSI.CAdES.detached`: `PAdES`.
    #[default]
    CadesDetached,
    /// `adbe.pkcs7.detached`: for viewers without `PAdES` support.
    Pkcs7Detached,
}

impl SubFilter {
    /// Every sub-filter.
    ///
    /// Added in 0.7.0.
    pub const ALL: [Self; 2] = [Self::CadesDetached, Self::Pkcs7Detached];

    /// The name the file holds.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub const fn pdf_name(self) -> &'static str {
        match self {
            Self::CadesDetached => "ETSI.CAdES.detached",
            Self::Pkcs7Detached => "adbe.pkcs7.detached",
        }
    }
}

/// The hash the signature covers the file's bytes with.
///
/// Added in 0.7.0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[non_exhaustive]
pub enum DigestAlgorithm {
    /// SHA-256 (the default).
    #[default]
    Sha256,
    /// SHA-384.
    Sha384,
    /// SHA-512.
    Sha512,
}

impl DigestAlgorithm {
    /// Every digest.
    ///
    /// Added in 0.7.0.
    pub const ALL: [Self; 3] = [Self::Sha256, Self::Sha384, Self::Sha512];

    /// The name the wire and the bindings use: `sha256`, `sha384` or `sha512`. The match is
    /// exhaustive, so a new digest can't be left without one.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Sha256 => "sha256",
            Self::Sha384 => "sha384",
            Self::Sha512 => "sha512",
        }
    }

    /// The length of a digest in bytes.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub const fn len(self) -> usize {
        match self {
            Self::Sha256 => 32,
            Self::Sha384 => 48,
            Self::Sha512 => 64,
        }
    }

    /// Always false: a digest is never empty.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub const fn is_empty(self) -> bool {
        false
    }
}

/// What a signature says and how it is made. Everything is an input, never read from a clock
/// ([ADR 0006] §1): the edge fills `claimed_time` when the person clicks Sign.
///
/// On the wire: `{ "claimedTime": "D:20261130120000Z", "reason": "I approve" }`; the level, the
/// sub-filter and the digest default to `PAdES` B-B, `ETSI.CAdES.detached` and SHA-256.
///
/// [ADR 0006]: https://github.com/laudebugs/laminapdf/blob/main/docs/decisions/0006-op-log-and-undo.md
///
/// Added in 0.7.0.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[non_exhaustive]
pub struct SignParams {
    /// The `PAdES` level the signature claims; left out, the one that goes with the `subfilter`
    /// (`bb` for `cadesDetached`, `none` for `pkcs7Detached`). Giving one that doesn't go with
    /// it fails with `invalid-op`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "tsify", tsify(optional))]
    pub level: Option<PadesLevel>,
    /// The sub-filter.
    #[serde(default)]
    #[cfg_attr(feature = "tsify", tsify(optional))]
    pub subfilter: SubFilter,
    /// The digest algorithm.
    #[serde(default)]
    #[cfg_attr(feature = "tsify", tsify(optional))]
    pub digest: DigestAlgorithm,
    /// `/Reason`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "tsify", tsify(optional))]
    pub reason: Option<String>,
    /// `/Location`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "tsify", tsify(optional))]
    pub location: Option<String>,
    /// `/ContactInfo`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "tsify", tsify(optional))]
    pub contact: Option<String>,
    /// `/M`: the time the signer's clock gave.
    #[serde(with = "wire::date")]
    #[cfg_attr(feature = "tsify", tsify(type = "string"))]
    pub claimed_time: PdfDate,
    /// How many bytes of CMS to reserve in `/Contents` (at most [`MAX_RESERVE`]); when absent,
    /// `prepare_signature` sizes it from the certificate chain. Raise it after a
    /// `sign-placeholder-too-small`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "tsify", tsify(optional))]
    pub reserve: Option<u32>,
    /// Certifies the document (ISO 32000-2 §12.8.2.2): this must be the first signature, and
    /// the level says what a later change may be. The signature is written with a `DocMDP`
    /// transform and the catalog's `/Perms /DocMDP` names it. On a file that holds a signature
    /// already, applying the op fails with `sign-certify-not-first`. A lock's `permission`
    /// can ask for a stricter level, which wins; the field's seed values (`/SV /MDP`), when they
    /// ask for a certification, must ask for this level, or the op fails with `invalid-op`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "tsify", tsify(optional))]
    pub certify: Option<DocMdpLevel>,
    /// Locks fields once signed (§12.8.2.4): the signature is written with a `FieldMDP`
    /// transform, and the field gets the `/Lock` when it has none. Left out, a `/Lock` the
    /// field already holds binds all the same. The lock's `permission` (`/P`, PDF 2.0) stays in
    /// the field's `/Lock`, where it limits later changes even when the signature doesn't
    /// certify.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "tsify", tsify(optional))]
    pub lock: Option<LockSpec>,
}

impl SignParams {
    /// Refuses a reserve above [`MAX_RESERVE`], a lock the standard doesn't describe and a level
    /// that doesn't go with the sub-filter.
    fn check(&self) -> Result<()> {
        if self.reserve.is_some_and(|n| n > MAX_RESERVE) {
            return Err(Error::InvalidOp("a signature's reserve is at most 1 MiB"));
        }
        if let Some(lock) = &self.lock {
            lock.check()?;
        }
        match self.level {
            Some(level) if level != self.level() => Err(Error::InvalidOp(
                "PAdES B-B goes with ETSI.CAdES.detached, and adbe.pkcs7.detached is not PAdES",
            )),
            _ => Ok(()),
        }
    }

    /// Refuses a request that disagrees with the signature field it signs: a different lock
    /// than the one the field holds, a `/Lock` that can't be read (it is never overwritten), or
    /// seed values (`/SV /MDP`) that ask for a certification, or an approval, the request
    /// doesn't make.
    fn check_field(&self, field: &laminapdf_model::TerminalField, unreadable_lock: bool) -> Result<()> {
        if let Some(held) = &field.lock {
            if self.lock.as_ref().is_some_and(|given| *given != LockSpec::from(held)) {
                return Err(Error::InvalidOp("the field already holds a different lock"));
            }
        } else if unreadable_lock {
            return Err(Error::InvalidOp(
                "the field holds a /Lock that can't be read, and it is not replaced",
            ));
        }
        match field.seed.as_ref().and_then(|seed| seed.mdp) {
            Some(1..=3) if self.certify.is_none() => Err(Error::InvalidOp(
                "the field's seed values ask for a certification: give certify",
            )),
            // As pyHanko does: a certification at another level than the field asks for is refused.
            Some(asked @ 1..=3) if self.certify.is_some_and(|level| level.p() != asked) => Err(Error::InvalidOp(
                "the field's seed values (/SV /MDP) ask for another certification level than certify",
            )),
            Some(0) if self.certify.is_some() => Err(Error::InvalidOp(
                "the field's seed values ask for an approval signature, not a certification",
            )),
            _ => Ok(()),
        }
    }

    /// The level a certifying signature writes: `certify`, or the stricter of it and the
    /// permission the lock asks for (`/P` 1 is the strictest); none without `certify`. The seed
    /// values' level is checked to be `certify` when the request is applied.
    pub(super) fn certification(&self, lock_permission: Option<u8>) -> Option<DocMdpLevel> {
        let asked = lock_permission.and_then(DocMdpLevel::from_p);
        self.certify.map(|level| asked.map_or(level, |asked| level.min(asked)))
    }

    /// The level the signature has: the one given, which [`Sign`] checks goes with the
    /// sub-filter, or the one the sub-filter makes.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub const fn level(&self) -> PadesLevel {
        match self.subfilter {
            SubFilter::Pkcs7Detached => PadesLevel::NotPades,
            _ => PadesLevel::Bb,
        }
    }

    /// Parameters for a `PAdES` B-B signature made at `claimed_time`, SHA-256, no text.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub const fn new(claimed_time: PdfDate) -> Self {
        Self {
            level: None,
            subfilter: SubFilter::CadesDetached,
            digest: DigestAlgorithm::Sha256,
            reason: None,
            location: None,
            contact: None,
            claimed_time,
            reserve: None,
            certify: None,
            lock: None,
        }
    }

    /// The same parameters with a reason.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub fn with_reason(mut self, reason: impl Into<String>) -> Self {
        self.reason = Some(reason.into());
        self
    }

    /// The same parameters with a location.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub fn with_location(mut self, location: impl Into<String>) -> Self {
        self.location = Some(location.into());
        self
    }

    /// The same parameters with contact information.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub fn with_contact(mut self, contact: impl Into<String>) -> Self {
        self.contact = Some(contact.into());
        self
    }

    /// The same parameters with `subfilter`; the level follows it (`adbe.pkcs7.detached` is not
    /// PAdES), whichever order the two are set in.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub const fn with_subfilter(mut self, subfilter: SubFilter) -> Self {
        self.subfilter = subfilter;
        self
    }

    /// The same parameters with `digest`.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub const fn with_digest(mut self, digest: DigestAlgorithm) -> Self {
        self.digest = digest;
        self
    }

    /// The same parameters certifying the document at `level`: this must be the first
    /// signature.
    ///
    /// ```
    /// use laminapdf_model::PdfDate;
    /// use laminapdf_ops::{DocMdpLevel, LockSpec, SignParams};
    ///
    /// let when: PdfDate = "D:20261130120000Z".parse()?;
    /// let params = SignParams::new(when)
    ///     .with_certify(DocMdpLevel::FormFill)
    ///     .with_lock(LockSpec::include(["total"]).certifying(2));
    /// let json = serde_json::to_string(&params)?;
    /// assert!(json.contains(r#""certify":"formFill""#) && json.contains(r#""action":"include""#));
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub const fn with_certify(mut self, level: DocMdpLevel) -> Self {
        self.certify = Some(level);
        self
    }

    /// The same parameters locking the fields `lock` describes once the signature is made.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub fn with_lock(mut self, lock: LockSpec) -> Self {
        self.lock = Some(lock);
        self
    }

    /// The same parameters reserving `bytes` of CMS in `/Contents`.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub const fn with_reserve(mut self, bytes: u32) -> Self {
        self.reserve = Some(bytes);
        self
    }
}

/// Which signature field to sign into.
///
/// Added in 0.7.0.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[non_exhaustive]
pub enum SignTarget {
    /// A signature field the form already has.
    Field {
        /// The field.
        #[serde(with = "wire::field_id")]
        #[cfg_attr(feature = "tsify", tsify(type = "string"))]
        field: FieldId,
    },
    /// A new signature field, made in the same step: an invisible one when `rect` has no area.
    NewField {
        /// The page its widget is on.
        #[serde(with = "wire::page_id")]
        #[cfg_attr(feature = "tsify", tsify(type = "string"))]
        page: PageId,
        /// The widget's `/Rect` in the page's default user space.
        #[serde(with = "wire::user_space_rect")]
        #[cfg_attr(
            feature = "tsify",
            tsify(type = "{ x0: number; y0: number; x1: number; y1: number }")
        )]
        rect: UserSpaceRect,
        /// The field's fully qualified name.
        name: String,
    },
}

impl Eq for SignTarget {}

/// Signs the document: a request that holds no key and no signature value.
///
/// Applying it checks that the target is an unsigned signature field (a new one is created),
/// and records the request. Saving through `laminapdf-sign` then builds the signature
/// dictionary with a fixed-size `/Contents` and `/ByteRange`, takes the signature value from
/// the signer, and appends the signed revision last, after any rewrite ([ADR 0007] §4). The
/// op is class `Signature` and a barrier. A target that is already signed fails with
/// `sign-field-signed`. With [`SignParams::certify`] the signature certifies the document
/// (it must be the first one, or the op fails with `sign-certify-not-first`), and with
/// [`SignParams::lock`], or a `/Lock` the field already holds, it locks fields: both are
/// written into the signature dictionary and the planner holds every later change to them.
/// Undoing a `Sign` that made its field takes the request with it, and redoing brings the field back but not the request: apply the op again, since signing fails
/// loudly (`invalid-op`) with nothing pending.
///
/// ```
/// use laminapdf_model::PdfDate;
/// use laminapdf_ops::{Op, Sign, SignParams};
///
/// let when: PdfDate = "D:20261130120000Z".parse()?;
/// let op = Op::from(Sign::field("f5.0".parse()?, SignParams::new(when).with_reason("I approve")));
/// let json = serde_json::to_string(&op)?;
/// assert!(json.contains(r#""kind":"field""#) && !json.contains("Contents"));
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
///
/// [ADR 0007]: https://github.com/laudebugs/laminapdf/blob/main/docs/decisions/0007-save-planner.md
///
/// Added in 0.7.0.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[non_exhaustive]
pub struct Sign {
    /// The signature field.
    pub target: SignTarget,
    /// What the signature says.
    pub params: SignParams,
}

impl Sign {
    /// Signs into `field`.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub const fn field(field: FieldId, params: SignParams) -> Self {
        Self {
            target: SignTarget::Field { field },
            params,
        }
    }

    /// Signs into a new signature field `name` with its widget at `rect` on `page`.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub fn new_field(page: PageId, rect: UserSpaceRect, name: impl Into<String>, params: SignParams) -> Self {
        Self {
            target: SignTarget::NewField {
                page,
                rect,
                name: name.into(),
            },
            params,
        }
    }

    /// The field a new target creates, as the op that would make it on its own.
    fn creation(&self) -> Option<CreateField> {
        match &self.target {
            SignTarget::NewField { page, rect, name } => Some(CreateField::new(
                name.clone(),
                FieldSpec::signature(),
                vec![WidgetSpec::new(page.clone(), *rect)],
            )),
            SignTarget::Field { .. } => None,
        }
    }

    /// Whether the signature goes into a visible new field, or one under another field: a change
    /// beyond signing, which a certification that allows signing doesn't (a new invisible
    /// signature field at the root of the form is what ISO 32000-2 Table 257 lets through).
    pub(crate) fn makes_visible_field(&self) -> bool {
        self.creation().is_some_and(|c| !c.is_invisible_signature())
    }

    pub(crate) fn apply_to(
        &self,
        doc: &mut laminapdf_model::Document,
        appearances: Option<&dyn Appearances>,
        blobs: &BlobStore,
    ) -> Result<Effect> {
        self.params.check()?;
        if self.params.certify.is_some() && crate::forms::has_signature(doc, &doc.form()?)? {
            return Err(Error::SignCertifyNotFirst);
        }
        let mut effect = match &self.target {
            SignTarget::Field { field } => {
                let form = doc.form()?;
                let found = form.field(field).ok_or_else(|| Error::UnknownField(field.clone()))?;
                if found.kind != laminapdf_model::FieldKind::Signature {
                    return Err(Error::InvalidOp("a signature goes into a signature field"));
                }
                if found.signed {
                    return Err(Error::SignFieldSigned(field.clone()));
                }
                let unreadable = match field.as_lamina_id().obj_ref() {
                    Some(at) => found.lock.is_none() && object_dict(doc, at)?.is_some_and(|d| d.contains_key("Lock")),
                    None => false,
                };
                self.params.check_field(found, unreadable)?;
                Effect::default()
            }
            SignTarget::NewField { .. } => self
                .creation()
                .ok_or(Error::InvalidOp("the new signature field was not described"))?
                .apply_to(doc, appearances, blobs)?,
        };
        let field = match (&self.target, effect.created_fields.first()) {
            (SignTarget::Field { field }, _) => field.clone(),
            (SignTarget::NewField { .. }, Some(made)) => made.clone(),
            (SignTarget::NewField { .. }, None) => {
                return Err(Error::InvalidOp("the new signature field was not made"));
            }
        };
        let resolved = Self {
            target: SignTarget::Field { field },
            params: self.params.clone(),
        };
        effect.signing = Some(Box::new(resolved));
        Ok(effect)
    }
}
