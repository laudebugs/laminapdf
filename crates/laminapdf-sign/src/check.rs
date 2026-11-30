//! Checking one CMS signer: the digest of the data against the signed attributes, the signature
//! over them, and the binding of the signer's certificate (RFC 5652 §5.4, RFC 5035). Used for a
//! signature's `/Contents` and for the timestamp token inside or beside it.

use crate::asn1::{Element, parts, time, whole};
use crate::chain::Pool;
use crate::report::{CryptoVerdict, SignatureIntegrity};
use crate::scheme;
use crate::signed_data::{
    CONTENT_TYPE, CmsSigner, ID_DATA, MESSAGE_DIGEST, SIGNING_CERTIFICATE, SIGNING_CERTIFICATE_V2, SIGNING_TIME,
    SignedData, SignerId,
};
use crate::verify::{HashAlgorithm, SignatureVerifier, VerifyOutcome, VerifyRequest};

/// What checking one signer found.
#[derive(Debug)]
pub(crate) struct SignerCheck {
    pub(crate) integrity: SignatureIntegrity,
    pub(crate) crypto: CryptoVerdict,
    /// The signer's certificate, in the pool.
    pub(crate) leaf: Option<usize>,
    pub(crate) warnings: Vec<&'static str>,
    /// The `signingTime` attribute, when there is one.
    pub(crate) signing_time: Option<i64>,
    /// The `signing-certificate` attribute names the signer's certificate.
    pub(crate) bound: bool,
}

/// `id-kp-timeStamping`.
const KP_TIME_STAMPING: &[u8] = &[0x2b, 0x06, 0x01, 0x05, 0x05, 0x07, 0x03, 0x08];

/// Whether `cert` may sign timestamps: RFC 3161 §2.3 asks for `id-kp-timeStamping`, alone and
/// critical.
pub(crate) fn may_stamp(cert: &crate::x509::Certificate<'_>) -> bool {
    cert.ext_key_usage_critical && cert.ext_key_usage == [KP_TIME_STAMPING]
}

/// The pool entries the signer identifier names, the signature's own certificates first: a
/// certificate planted among the others (a file's `/DSS`, the caller's) comes after.
pub(crate) fn find_signers(info: &CmsSigner<'_>, own: &[&[u8]], pool: &Pool<'_>) -> Vec<usize> {
    let mut found: Vec<usize> = pool
        .entries
        .iter()
        .enumerate()
        .filter(|(_, e)| match info.id {
            SignerId::IssuerSerial { issuer, serial } => e.cert.issuer == issuer && e.cert.serial == serial,
            SignerId::KeyId(id) => e.cert.subject_key_id == Some(id),
        })
        .map(|(at, _)| at)
        .collect();
    found.sort_by_key(|at| !pool.entries.get(*at).is_some_and(|e| own.contains(&e.cert.der)));
    found
}

/// Checks the signer of `data_parts` hashed as the signed attributes say. `content_type` is what
/// the content-type attribute must be (`id-data` for a signature, `id-ct-TSTInfo` for a token);
/// `needs_certificate_binding` asks for a `signing-certificate` attribute (PAdES).
pub(crate) fn check_signer(
    sd: &SignedData<'_>,
    pool: &Pool<'_>,
    data_parts: &[&[u8]],
    content_type: &[u8],
    needs_certificate_binding: bool,
    verifier: &dyn SignatureVerifier,
) -> SignerCheck {
    let info = &sd.signer;
    // A signature is detached, and a token holds its TSTInfo: any other shape is a different
    // document passed off as a signature.
    let shape_ok = sd.content_type == content_type && (sd.content.is_some() == (content_type != ID_DATA));
    let mut out = SignerCheck {
        integrity: SignatureIntegrity::Unchecked("not reached"),
        crypto: CryptoVerdict::NotChecked,
        leaf: None,
        warnings: Vec::new(),
        signing_time: None,
        bound: false,
    };
    if !shape_ok {
        out.integrity = SignatureIntegrity::Malformed("the CMS content is not what this signature type signs");
        return out;
    }
    let Some(digest) = scheme::hash(&info.digest_algorithm) else {
        out.integrity = SignatureIntegrity::Unchecked("the digest algorithm is not SHA-1, SHA-256, SHA-384 or SHA-512");
        out.crypto = CryptoVerdict::Unsupported("the digest algorithm is not accepted");
        return out;
    };
    if digest == HashAlgorithm::Sha1 {
        out.warnings.push("the signature uses SHA-1, which is weak");
    }
    let (signature_scheme, signature_hash) = match scheme::scheme(&info.signature_algorithm, digest) {
        Ok(found) => found,
        Err(reason) => {
            out.integrity = SignatureIntegrity::Unchecked(reason);
            out.crypto = CryptoVerdict::Unsupported(reason);
            return out;
        }
    };
    if signature_hash == HashAlgorithm::Sha1 && digest != HashAlgorithm::Sha1 {
        out.warnings.push("the signature uses SHA-1, which is weak");
    }
    let computed = digest.digest(data_parts);
    let message = if info.signed_attributes.is_some() {
        match attributes(info, content_type, &computed) {
            Ok(ok) => out.integrity = ok,
            Err(bad) => {
                out.integrity = bad;
                out.crypto = CryptoVerdict::NotChecked;
                return out;
            }
        }
        out.signing_time = info
            .signed_attribute(SIGNING_TIME)
            .ok()
            .flatten()
            .and_then(|e| time(&e));
        SignedData::attributes_to_verify(info)
    } else {
        // No signed attributes: the signature is over the data itself.
        Some(data_parts.concat())
    };
    let Some(message) = message else {
        out.integrity = SignatureIntegrity::Malformed("the signed attributes are not readable");
        return out;
    };
    let candidates = find_signers(info, &sd.certificates, pool);
    out.leaf = candidates.first().copied();
    if candidates.is_empty() {
        out.crypto = CryptoVerdict::Invalid("the signer's certificate is not in the signature");
        if info.signed_attributes.is_none() {
            out.integrity = SignatureIntegrity::Malformed("the signer's certificate is not in the signature");
        }
        return out;
    }
    let (chosen, verdict) = verify_candidates(
        &candidates,
        pool,
        (signature_scheme, signature_hash),
        message,
        info.signature,
        verifier,
    );
    out.leaf = Some(chosen);
    if let Some(entry) = pool.entries.get(chosen) {
        conclude(
            &mut out,
            info,
            entry,
            signature_scheme,
            verdict,
            digest,
            needs_certificate_binding,
        );
    }
    out
}

/// What the verdict on the chosen certificate makes of the signer's report.
fn conclude(
    out: &mut SignerCheck,
    info: &CmsSigner<'_>,
    entry: &crate::chain::Entry<'_>,
    signature_scheme: crate::verify::VerifyScheme,
    verdict: VerifyOutcome,
    digest: HashAlgorithm,
    needs_certificate_binding: bool,
) {
    out.crypto = match (verdict, scheme::key_fits(entry.cert.key, signature_scheme)) {
        (_, Err(reason)) => CryptoVerdict::Unsupported(reason),
        (VerifyOutcome::Valid, Ok(())) => CryptoVerdict::Valid { digest },
        (VerifyOutcome::Invalid, Ok(())) => {
            CryptoVerdict::Invalid("the signature does not verify under the signer's key")
        }
        (VerifyOutcome::Unsupported, Ok(())) => CryptoVerdict::Unsupported("the signature could not be checked"),
    };
    if info.signed_attributes.is_none() {
        out.integrity = match (verdict, &out.crypto) {
            (_, CryptoVerdict::Unsupported(reason)) => SignatureIntegrity::Unchecked(reason),
            (VerifyOutcome::Valid, _) => SignatureIntegrity::Intact,
            (VerifyOutcome::Invalid, _) => SignatureIntegrity::Broken("digest mismatch"),
            (VerifyOutcome::Unsupported, _) => SignatureIntegrity::Unchecked("the signature could not be checked"),
        };
    }
    if scheme::weak_key(entry.cert.key) {
        out.warnings
            .push("the signer's key is shorter than 2048 bits, which is weak");
    }
    let binding = certificate_binding(info, entry.cert.der);
    out.bound = matches!(binding, Binding::Matches);
    if matches!(binding, Binding::Differs) {
        out.crypto = CryptoVerdict::Invalid("the signing-certificate attribute names another certificate");
    } else if matches!(binding, Binding::Missing) && needs_certificate_binding {
        out.warnings
            .push("the signature has no signing-certificate attribute, which PAdES requires");
    }
}

/// Verifies the signature under every certificate that fits the signer identifier, whatever the
/// earlier answers (see `crate::verify`); the first that verifies is the signer's, else the first.
fn verify_candidates(
    candidates: &[usize],
    pool: &Pool<'_>,
    (scheme_used, hash): (crate::verify::VerifyScheme, HashAlgorithm),
    message: Vec<u8>,
    signature: &[u8],
    verifier: &dyn SignatureVerifier,
) -> (usize, VerifyOutcome) {
    let message: std::sync::Arc<[u8]> = std::sync::Arc::from(message);
    let signature: std::sync::Arc<[u8]> = std::sync::Arc::from(signature);
    let mut verdicts: Vec<(usize, VerifyOutcome)> = Vec::new();
    for &at in candidates {
        let Some(entry) = pool.entries.get(at) else { continue };
        let outcome = if scheme::key_fits(entry.cert.key, scheme_used).is_ok() {
            verifier.verify(&VerifyRequest {
                scheme: scheme_used,
                digest: hash,
                spki: entry.spki(),
                message: std::sync::Arc::clone(&message),
                signature: std::sync::Arc::clone(&signature),
            })
        } else {
            VerifyOutcome::Unsupported
        };
        verdicts.push((at, outcome));
    }
    verdicts
        .iter()
        .find(|(_, v)| *v == VerifyOutcome::Valid)
        .or_else(|| verdicts.first())
        .copied()
        .unwrap_or((0, VerifyOutcome::Unsupported))
}

/// The content-type and message-digest attributes against what the data hashes to.
fn attributes(
    info: &CmsSigner<'_>,
    content_type: &[u8],
    computed: &[u8],
) -> Result<SignatureIntegrity, SignatureIntegrity> {
    const BAD: SignatureIntegrity =
        SignatureIntegrity::Malformed("the signed attributes lack a content type or a message digest");
    let kind = info.signed_attribute(CONTENT_TYPE).map_err(|()| BAD)?.ok_or(BAD)?;
    let digest = info.signed_attribute(MESSAGE_DIGEST).map_err(|()| BAD)?.ok_or(BAD)?;
    if kind.tag != 0x06 || digest.tag != 0x04 {
        return Err(BAD);
    }
    if kind.content != content_type {
        return Err(SignatureIntegrity::Malformed(
            "the content type is not the one this signature signs",
        ));
    }
    if constant_time_eq(digest.content, computed) {
        Ok(SignatureIntegrity::Intact)
    } else {
        Err(SignatureIntegrity::Broken("digest mismatch"))
    }
}

/// Equal, in time that depends on the length only.
fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

enum Binding {
    Matches,
    Missing,
    Differs,
}

/// `signing-certificate` (RFC 2634 §5.4, SHA-1) or `-v2` (RFC 5035: `hashAlgorithm` defaults to
/// SHA-256): the first certificate it names must be the signer's.
fn certificate_binding(info: &CmsSigner<'_>, certificate: &[u8]) -> Binding {
    let (v2, value) = match (
        info.signed_attribute(SIGNING_CERTIFICATE_V2),
        info.signed_attribute(SIGNING_CERTIFICATE),
    ) {
        (Ok(Some(v)), _) => (true, v),
        (Ok(None), Ok(Some(v))) => (false, v),
        (Ok(None), Ok(None)) => return Binding::Missing,
        _ => return Binding::Differs,
    };
    match matches_certificate(&value, v2, certificate) {
        Some(true) => Binding::Matches,
        _ => Binding::Differs,
    }
}

fn matches_certificate(value: &Element<'_>, v2: bool, certificate: &[u8]) -> Option<bool> {
    let signing = parts(value, 0x30)?;
    let list = parts(signing.first()?, 0x30)?;
    let first = list.first()?;
    let id = parts(first, 0x30)?;
    let mut items = id.iter();
    let mut next = items.next()?;
    let mut hash = if v2 { HashAlgorithm::Sha256 } else { HashAlgorithm::Sha1 };
    if v2 && next.tag == 0x30 {
        hash = scheme::hash(&crate::x509::algorithm_id(next)?)?;
        next = items.next()?;
    }
    (next.tag == 0x04).then(|| constant_time_eq(next.content, &hash.digest(&[certificate])))
}

/// The `TSTInfo` of a timestamp token (RFC 3161 §2.4.2): its hash algorithm, imprint and time.
#[derive(Debug)]
pub(crate) struct TstInfo {
    pub(crate) algorithm: HashAlgorithm,
    pub(crate) imprint: Vec<u8>,
    pub(crate) gen_time: i64,
}

/// Reads `TSTInfo` from the token's content.
pub(crate) fn tst_info(content: &[u8]) -> Option<TstInfo> {
    let info = whole(content, false)?;
    let mut fields = parts(&info, 0x30)?.into_iter();
    let version = fields.next()?;
    let _policy = fields.next().filter(|e| e.tag == 0x06)?;
    let imprint = fields.next()?;
    let _serial = fields.next().filter(|e| e.tag == 0x02)?;
    let gen_time = fields.next().filter(|e| e.tag == 0x18)?;
    if crate::asn1::small_integer(&version) != Some(1) {
        return None;
    }
    let mut imprint = parts(&imprint, 0x30)?.into_iter();
    let algorithm = scheme::hash(&crate::x509::algorithm_id(&imprint.next()?)?)?;
    let hashed = imprint.next().filter(|e| e.tag == 0x04)?;
    let gen_time = time(&gen_time)?;
    (hashed.content.len() == algorithm.len()).then(|| TstInfo {
        algorithm,
        imprint: hashed.content.to_vec(),
        gen_time,
    })
}
