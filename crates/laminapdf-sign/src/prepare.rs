//! Phase one and two of signing ([ADR 0020] §3, [ADR 0007] §4): the signing revision with its
//! placeholders is assembled in memory, the byte ranges are hashed, and the signed attributes
//! come out as the bytes to sign; then the signer's value is built into the CMS and injected.
//!
//! [ADR 0020]: https://github.com/laudebugs/laminapdf/blob/main/docs/decisions/0020-signatures-and-crypto-backends.md
//! [ADR 0007]: https://github.com/laudebugs/laminapdf/blob/main/docs/decisions/0007-save-planner.md

use laminapdf_ops::{BYTE_RANGE_WIDTH, DigestAlgorithm, Document, MAX_RESERVE, Origin, Sign};
use laminapdf_save::{IncrementalWriter, Save, SaveMode, SaveOptions, SavePlanner};

use crate::cert::{self, Leaf, SignatureAlgorithm};
use crate::cms::{self, Attributes};
use crate::error::{Result, SignError};

/// The CMS bytes a placeholder holds beyond the certificates and the signature value: the
/// wrappers, the signed attributes with a SHA-512 digest and signing-certificate-v2, and room
/// for a longer issuer name than the leaf's, as ADR 0020 §4's estimate.
const CMS_OVERHEAD: usize = 1024;
/// Placeholders are rounded up to this, so a retry reserves a round number.
const ROUND: usize = 1024;

/// Where the placeholders sit in the prepared file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Layout {
    /// The offset of the `[` of `/ByteRange`.
    byte_range: usize,
    /// The offset of the `<` that opens `/Contents`.
    contents: usize,
    /// The hex digits between `<` and `>`.
    hex_len: usize,
}

/// A signature in the making: the file with a signature dictionary whose `/ByteRange` is set and
/// whose `/Contents` is still empty, and the bytes the signer signs.
///
/// Hand [`PreparedSignature::to_be_signed`] to the signer (a smart card, WebCrypto, a service),
/// then give its answer to [`finish_signature`] (a file made apart from any document) or
/// [`finish_and_adopt`] (the document it was prepared from). The value holds the whole file, so
/// it can wait for a signer that takes minutes, but the document must not change meanwhile:
/// the signature is of the file as it stood, and [`finish_and_adopt`] refuses a document that
/// has changed since, or another one, with `sign-document-changed`.
///
/// Added in 0.7.0.
pub struct PreparedSignature {
    /// Which document, in which state, the signature was prepared from
    /// ([`Document::state_token`]).
    token: (u64, u64),
    file: Vec<u8>,
    layout: Layout,
    attributes: Attributes,
    leaf: Leaf,
    certificates: Vec<Vec<u8>>,
    digest: DigestAlgorithm,
    message_digest: Vec<u8>,
}

impl core::fmt::Debug for PreparedSignature {
    /// Names the sizes, never the file or the attributes.
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("PreparedSignature")
            .field("file_len", &self.file.len())
            .field("capacity", &self.capacity())
            .finish_non_exhaustive()
    }
}

impl PreparedSignature {
    /// The DER of the signed attributes: what the signer signs (hashing it itself with
    /// [`PreparedSignature::digest_algorithm`], as ECDSA and RSA PKCS#1 v1.5 do).
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub fn to_be_signed(&self) -> &[u8] {
        &self.attributes.to_be_signed
    }

    /// The hash the signer applies to [`PreparedSignature::to_be_signed`].
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub const fn digest_algorithm(&self) -> DigestAlgorithm {
        self.digest
    }

    /// The signature algorithm the signer's certificate calls for.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub const fn algorithm(&self) -> SignatureAlgorithm {
        self.leaf.algorithm
    }

    /// The hash of the file's signed byte ranges, which the signed attributes carry as the
    /// message digest.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub fn message_digest(&self) -> &[u8] {
        &self.message_digest
    }

    /// The bytes `/Contents` holds: the largest CMS that [`finish_signature`] accepts.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub const fn capacity(&self) -> usize {
        self.layout.hex_len / 2
    }

    /// The `/ByteRange` as written: `[0, b, c, d]`.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub fn byte_range(&self) -> [usize; 4] {
        let end = self.layout.contents + self.layout.hex_len + 2;
        [0, self.layout.contents, end, self.file.len().saturating_sub(end)]
    }
}

/// How many bytes to reserve for a signature by `leaf` with `certificates`: the estimate of
/// ADR 0020 §4, rounded up to 1 KiB.
fn estimate(certificates: &[Vec<u8>], algorithm: SignatureAlgorithm) -> usize {
    let total = CMS_OVERHEAD + certificates.iter().map(Vec::len).sum::<usize>() + algorithm.max_signature_len();
    total.div_ceil(ROUND) * ROUND
}

/// Makes the signing revision for the [`Sign`] pending on `doc`, hashes it and returns what the
/// signer must sign ([ADR 0007] §4's two-phase flow).
///
/// `certificates` are the signer's, DER, the signer's own first and then the chain it holds;
/// the key algorithm is read from the first. The document is checked the way a save is: a
/// pending rewrite (a repaired base) is written first and the signature goes on top as an
/// incremental revision; a signature the document's certification or locks forbid is refused
/// before anything is written. Nothing is written to `doc`, which keeps its pending request
/// until [`finish_and_adopt`] settles it.
///
/// # Errors
/// `invalid-op` when no signature is pending, [`SignError::KeyUnsupported`], and the planner's
/// and the writer's refusals ([`SignError::Save`]).
///
/// [ADR 0007]: https://github.com/laudebugs/laminapdf/blob/main/docs/decisions/0007-save-planner.md
///
/// Added in 0.7.0.
pub fn prepare_signature(doc: &mut Document, certificates: &[Vec<u8>]) -> Result<PreparedSignature> {
    let sign: Sign = doc.pending_signing().cloned().ok_or_else(SignError::nothing_pending)?;
    let first = certificates
        .first()
        .ok_or(SignError::KeyUnsupported("the signer holds no certificate"))?;
    let leaf = cert::read_leaf(first)?;
    // Everything that can refuse comes before the rewrite a repaired base needs.
    let contents_len = match sign.params.reserve {
        Some(n) => usize::try_from(n).unwrap_or(usize::MAX),
        None => estimate(certificates, leaf.algorithm),
    };
    if contents_len > MAX_RESERVE as usize {
        return Err(SignError::Ops(laminapdf_ops::Error::InvalidOp(
            "a signature's reserve is at most 1 MiB",
        )));
    }
    cms::hash(sign.params.digest, &[])?;
    check_and_rewrite(doc)?;
    let token = doc.state_token();
    let (mut file, appended_at) = write_revision(doc, contents_len)?;
    let layout = locate(&file, appended_at, contents_len)?;
    fix_byte_range(&mut file, &layout)?;
    let message_digest = digest_ranges(&file, &layout, sign.params.digest)?;
    let attributes = cms::signed_attributes(
        &message_digest,
        first,
        &leaf,
        sign.params.digest,
        sign.params.subfilter,
        &sign.params.claimed_time,
    )?;
    Ok(PreparedSignature {
        token,
        file,
        layout,
        attributes,
        leaf,
        certificates: certificates.to_vec(),
        digest: sign.params.digest,
        message_digest,
    })
}

/// Refuses a signature the document's constraint forbids, and writes a rewrite the document needs
/// before it can be appended to ([ADR 0007] §4: redact, rewrite, sign).
///
/// [ADR 0007]: https://github.com/laudebugs/laminapdf/blob/main/docs/decisions/0007-save-planner.md
fn check_and_rewrite(doc: &mut Document) -> Result<()> {
    // The pending `Sign` is among the document's pending changes, so the plan refuses it
    // where a certification or a lock forbids it.
    let planner = SavePlanner::new(doc)?;
    // A certification is the first signature: the request was checked when it was applied, and
    // a base that gained a signature since (a repaired file's scan finds one) refuses it here.
    let certifies = doc.pending_signing().is_some_and(|s| s.params.certify.is_some());
    if certifies && !planner.constraint().signatures.is_empty() {
        return Err(SignError::Ops(laminapdf_ops::Error::SignCertifyNotFirst));
    }
    let plan = planner.plan(&SaveOptions::new())?;
    if plan.mode() == SaveMode::FullRewrite {
        doc.save_and_rebase(Vec::new(), &SaveOptions::new().with_mode(SaveMode::FullRewrite))?;
    }
    Ok(())
}

/// The file as it would be saved with the signature dictionary staged: the base, then the
/// overlay and the signature as one incremental revision. The staging is rolled back.
fn write_revision(doc: &mut Document, contents_len: usize) -> Result<(Vec<u8>, usize)> {
    doc.begin(Origin::System)?;
    let written = doc
        .stage_signature(contents_len)
        .map_err(SignError::from)
        .and_then(|_| {
            let mut file = Vec::new();
            let saved = IncrementalWriter::new(doc.cos(), SaveOptions::new()).write(&mut file)?;
            let at = saved.report().append_offset().and_then(|at| usize::try_from(at).ok());
            Ok((file, at.ok_or_else(SignError::placeholder_lost)?))
        });
    doc.rollback()?;
    written
}

/// What `/ByteRange` holds before it is known.
fn placeholder_range() -> String {
    let nines = "9".repeat(BYTE_RANGE_WIDTH);
    format!("[0 {nines} {nines} {nines}]")
}

fn rfind(haystack: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    let tail = haystack.get(from..)?;
    tail.windows(needle.len())
        .rposition(|w| w == needle)
        .map(|at| at + from)
}

fn find(haystack: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    let tail = haystack.get(from..)?;
    tail.windows(needle.len()).position(|w| w == needle).map(|at| at + from)
}

/// Finds the placeholders of the signature dictionary in the revision `file` ends with, which
/// starts at `appended_at`: the last `/ByteRange` there and the first `/Contents` after it. The
/// writer emits objects in number order and the signature is the newest, so it is the last
/// object before the cross-reference section, whose trailer holds no text from the document:
/// nothing earlier in the revision (a string, a stream, an attached file) can pass for it. Its
/// own entries `/Type`, `/Filter`, `/SubFilter`, `/ByteRange` and `/Contents` come first.
fn locate(file: &[u8], appended_at: usize, contents_len: usize) -> Result<Layout> {
    let range = placeholder_range();
    let key = rfind(file, b"/ByteRange ", appended_at).ok_or_else(SignError::placeholder_lost)?;
    let byte_range = key + b"/ByteRange ".len();
    if file.get(byte_range..byte_range + range.len()) != Some(range.as_bytes()) {
        return Err(SignError::placeholder_lost());
    }
    let contents_key = find(file, b"/Contents <", byte_range).ok_or_else(SignError::placeholder_lost)?;
    let contents = contents_key + b"/Contents ".len();
    let hex_len = contents_len.checked_mul(2).ok_or_else(SignError::placeholder_lost)?;
    let zeros = file
        .get(contents + 1..contents + 1 + hex_len)
        .ok_or_else(SignError::placeholder_lost)?;
    if !zeros.iter().all(|b| *b == b'0') || file.get(contents + 1 + hex_len) != Some(&b'>') {
        return Err(SignError::placeholder_lost());
    }
    Ok(Layout {
        byte_range,
        contents,
        hex_len,
    })
}

/// Writes `/ByteRange [0 b c d]` over its placeholder: each number padded with spaces to the
/// width of the placeholder, so nothing moves.
fn fix_byte_range(file: &mut [u8], layout: &Layout) -> Result<()> {
    let end = layout.contents + layout.hex_len + 2;
    let numbers = [0, layout.contents, end, file.len().saturating_sub(end)];
    let width = BYTE_RANGE_WIDTH;
    if numbers.iter().any(|n| n.to_string().len() > width) {
        return Err(SignError::placeholder_lost());
    }
    let text = format!(
        "[{} {:<width$} {:<width$} {:<width$}]",
        numbers[0], numbers[1], numbers[2], numbers[3]
    );
    let slot = file
        .get_mut(layout.byte_range..layout.byte_range + text.len())
        .ok_or_else(SignError::placeholder_lost)?;
    if slot.len() != placeholder_range().len() {
        return Err(SignError::placeholder_lost());
    }
    slot.copy_from_slice(text.as_bytes());
    Ok(())
}

/// The hash of `file` outside the `/Contents` string: `[0, b)` and `[c, end)`.
fn digest_ranges(file: &[u8], layout: &Layout, digest: DigestAlgorithm) -> Result<Vec<u8>> {
    let end = layout.contents + layout.hex_len + 2;
    let (head, tail) = (file.get(..layout.contents), file.get(end..));
    cms::hash_parts(digest, &[head.unwrap_or_default(), tail.unwrap_or_default()])
}

/// Builds the CMS around the signer's `signature` value and injects it into `/Contents`; returns
/// the whole signed file.
///
/// `signature` is what the signer made of [`PreparedSignature::to_be_signed`]: for ECDSA either
/// DER or the raw `r ‖ s` that WebCrypto returns, for RSA the signature as is.
///
/// # Errors
/// [`SignError::BadSignature`] for a value of the wrong shape; [`SignError::PlaceholderTooSmall`]
/// when the CMS doesn't fit (prepare again with a larger `reserve`).
///
/// Added in 0.7.0.
pub fn finish_signature(prepared: PreparedSignature, signature: &[u8]) -> Result<Vec<u8>> {
    let PreparedSignature {
        mut file,
        layout,
        attributes,
        leaf,
        certificates,
        digest,
        ..
    } = prepared;
    let cms = cms::signed_data(&attributes, &leaf, &certificates, digest, signature)?;
    let held = layout.hex_len / 2;
    if cms.len() > held {
        return Err(SignError::PlaceholderTooSmall {
            needed: cms.len().div_ceil(ROUND) * ROUND,
            held,
        });
    }
    let slot = file
        .get_mut(layout.contents + 1..layout.contents + 1 + layout.hex_len)
        .ok_or_else(SignError::placeholder_lost)?;
    for (pair, byte) in slot.as_chunks_mut::<2>().0.iter_mut().zip(cms.iter()) {
        *pair = [hex_digit(byte >> 4), hex_digit(byte & 0x0f)];
    }
    Ok(file)
}

const fn hex_digit(nibble: u8) -> u8 {
    match nibble & 0x0f {
        n @ 0..=9 => b'0' + n,
        n => b'a' + (n - 10),
    }
}

/// Whether `doc` is the document `prepared` was made from, in the state it was made in, with the
/// request still pending.
///
/// # Errors
/// [`SignError::DocumentChanged`] when it differs (an edit, a save, an undo or another
/// document), and `invalid-op` when no signature is pending.
fn check_unchanged(doc: &Document, prepared: &PreparedSignature) -> Result<()> {
    doc.pending_signing().ok_or_else(SignError::nothing_pending)?;
    if doc.state_token() == prepared.token {
        Ok(())
    } else {
        Err(SignError::DocumentChanged)
    }
}

/// [`finish_signature`] for the document `prepared` was made from: refuses a document that has
/// changed since (`sign-document-changed`, nothing written), builds the signature, makes the
/// signed file the document's new base and drops the pending request. Signing is a barrier
/// ([ADR 0006] §5): the undo history is cleared. Returns the signed file.
///
/// # Errors
/// As [`finish_signature`], and [`SignError::DocumentChanged`]; the rebase's errors.
///
/// [ADR 0006]: https://github.com/laudebugs/laminapdf/blob/main/docs/decisions/0006-op-log-and-undo.md
///
/// Added in 0.7.0.
pub fn finish_and_adopt(doc: &mut Document, prepared: PreparedSignature, signature: &[u8]) -> Result<Vec<u8>> {
    check_unchanged(doc, &prepared)?;
    let signed = finish_signature(prepared, signature)?;
    adopt_signature(doc, signed.clone())?;
    Ok(signed)
}

fn adopt_signature(doc: &mut Document, signed: Vec<u8>) -> Result<()> {
    doc.adopt_copy(signed.into(), true)?;
    doc.cancel_signing()?;
    Ok(())
}
