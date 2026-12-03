//! Checking signatures across the boundary ([E10 plan §2.3], [ADR 0020] §8): `signatureChecks`
//! lists the signature values to verify, the page verifies them (WebCrypto answers
//! asynchronously and a WebAssembly call cannot wait), and `validateSignatures` takes the answers
//! and returns one report per signature. The curves and RSA are not in this module: the page's
//! WebCrypto checks the values. `signatureSigner` gives the certificate viewer the same chain.
//!
//! Extract and text modules only, as the other reading calls are: a reader loads one of them.
//!
//! [E10 plan §2.3]: https://github.com/laudebugs/laminapdf/blob/main/docs/plans/editor/e10-signatures.md#23-reading-and-checking-f04-f07-f10
//! [ADR 0020]: https://github.com/laudebugs/laminapdf/blob/main/docs/decisions/0020-signatures-and-crypto-backends.md

use js_sys::{Array, Object, Reflect, Uint8Array};
use laminapdf::{
    AttackPattern, CertificateInfo, CryptoVerdict, FieldId, ModificationLevel, ReplayVerifier, RevisionChange,
    RevocationData, RevocationStatus, SignatureCoverage, SignatureIntegrity, SignatureReport, SignatureTrust,
    SignerInfo, SigningTime, TrustAnchor, ValidateOptions, VerifyRequest,
};
use serde::Serialize;
use tsify::Tsify;
use wasm_bindgen::prelude::*;

use crate::convert::to_js;
use crate::document::WasmDocument;
use crate::error::{JsResult, invalid_argument, lamina_error};

#[wasm_bindgen(typescript_custom_section)]
const TS_TYPES: &str = r#"
/** What validation takes besides the file: the time, the trust anchors and any extra data. */
export interface ValidateOptions {
  /** Seconds since 1970-01-01T00:00:00Z the certificates are judged at when no trusted timestamp gives another. No clock is read. */
  now: number;
  /** The trust anchors; with none, no signature is trusted. `source` is shown with a trusted result. */
  anchors?: { source: string; certificate: Uint8Array }[];
  /** Further DER certificates to build chains with. */
  certificates?: Uint8Array[];
  /** OCSP responses and CRLs (DER) the edge fetched. */
  revocation?: { ocsp?: Uint8Array[]; crls?: Uint8Array[] };
}
/** One signature value to verify: the key, what was signed and the value. */
export interface SignatureCheck {
  scheme: "rsaPkcs1v15" | "rsaPss" | "ecdsa" | "ed25519";
  /** The salt length of `rsaPss`. */
  saltLength?: number;
  digest: "sha1" | "sha256" | "sha384" | "sha512";
  /** The signer's `SubjectPublicKeyInfo`, DER. */
  spki: Uint8Array<ArrayBuffer>;
  message: Uint8Array<ArrayBuffer>;
  /** DER for `ecdsa`, the bare value otherwise. */
  signature: Uint8Array<ArrayBuffer>;
  /** SHA-256 of the check, hex: the answer must carry it back. */
  fingerprint: string;
}
/** The page's answer to one {@link SignatureCheck}: `verified` is `true`, `false`, or `null` when it could not be checked. */
export interface SignatureAnswer {
  fingerprint: string;
  verified: boolean | null;
}
"#;

fn bad(argument: &'static str, detail: &str) -> JsValue {
    invalid_argument(argument, detail.to_owned(), Vec::new())
}

fn get(object: &JsValue, key: &str) -> JsValue {
    Reflect::get(object, &key.into()).unwrap_or(JsValue::UNDEFINED)
}

fn bytes(value: &JsValue, what: &str) -> JsResult<Vec<u8>> {
    value
        .dyn_ref::<Uint8Array>()
        .map(Uint8Array::to_vec)
        .ok_or_else(|| bad("options", &format!("{what} is not a Uint8Array")))
}

fn list(value: &JsValue, what: &str) -> JsResult<Vec<Vec<u8>>> {
    if value.is_undefined() || value.is_null() {
        return Ok(Vec::new());
    }
    if !Array::is_array(value) {
        return Err(bad("options", &format!("{what} is not an array")));
    }
    Array::from(value).iter().map(|item| bytes(&item, what)).collect()
}

/// `ValidateOptions` from a JS record.
fn options_from(value: &JsValue) -> JsResult<ValidateOptions> {
    let now = get(value, "now")
        .as_f64()
        .filter(|n| n.is_finite())
        .ok_or_else(|| bad("options", "now is not a number"))?;
    #[expect(clippy::cast_possible_truncation, reason = "whole seconds of a finite number")]
    let mut options = ValidateOptions::new(now.floor() as i64);
    let anchors = get(value, "anchors");
    if !anchors.is_undefined() && !anchors.is_null() {
        if !Array::is_array(&anchors) {
            return Err(bad("options", "anchors is not an array"));
        }
        let mut out = Vec::new();
        for anchor in Array::from(&anchors).iter() {
            let source = get(&anchor, "source")
                .as_string()
                .ok_or_else(|| bad("options", "an anchor has no source"))?;
            out.push(TrustAnchor::new(
                source,
                bytes(&get(&anchor, "certificate"), "an anchor's certificate")?,
            ));
        }
        options = options.with_anchors(out);
    }
    options = options.with_certificates(list(&get(value, "certificates"), "certificates")?);
    let revocation = get(value, "revocation");
    if !revocation.is_undefined() && !revocation.is_null() {
        options = options.with_revocation(RevocationData::new(
            list(&get(&revocation, "ocsp"), "revocation.ocsp")?,
            list(&get(&revocation, "crls"), "revocation.crls")?,
        ));
    }
    Ok(options)
}

fn fingerprint_from(hex: &str) -> Option<[u8; 32]> {
    let digits = hex.as_bytes();
    if digits.len() != 64 {
        return None;
    }
    let mut out = [0u8; 32];
    for (byte, pair) in out.iter_mut().zip(digits.as_chunks::<2>().0) {
        let value = |d: u8| char::from(d).to_digit(16);
        *byte = u8::try_from(value(pair[0])? * 16 + value(pair[1])?).ok()?;
    }
    Some(out)
}

fn fingerprint_hex(fingerprint: &[u8; 32]) -> String {
    use core::fmt::Write as _;
    fingerprint.iter().fold(String::with_capacity(64), |mut out, b| {
        let _ = write!(out, "{b:02x}");
        out
    })
}

/// The page's answers: `{ fingerprint, verified }` each, `verified` `true`, `false` or `null`.
fn answers_from(value: &JsValue) -> JsResult<ReplayVerifier> {
    if !Array::is_array(value) {
        return Err(bad("verified", "is not an array"));
    }
    let answers = Array::from(value)
        .iter()
        .map(|a| {
            let fingerprint = get(&a, "fingerprint")
                .as_string()
                .and_then(|f| fingerprint_from(&f))
                .ok_or_else(|| bad("verified", "an answer has no fingerprint"))?;
            let verified = get(&a, "verified");
            match verified.as_bool() {
                Some(b) => Ok((fingerprint, Some(b))),
                None if verified.is_null() => Ok((fingerprint, None)),
                None => Err(bad("verified", "an answer's `verified` is not true, false or null")),
            }
        })
        .collect::<JsResult<Vec<_>>>()?;
    Ok(ReplayVerifier::new(answers))
}

/// The answers are those of `signatureChecks` for these options, or the reports are refused.
fn settled(replay: &ReplayVerifier) -> JsResult<()> {
    if replay.is_consistent() {
        Ok(())
    } else {
        Err(bad(
            "verified",
            "are not the answers to signatureChecks() for these options and this document: ask again and answer every check it lists",
        ))
    }
}

fn check_to_js(request: &VerifyRequest) -> JsResult<JsValue> {
    use laminapdf::VerifyScheme;
    let out = Object::new();
    let set = |key: &str, value: &JsValue| Reflect::set(&out, &key.into(), value).map(|_| ());
    set("scheme", &request.scheme.name().into())?;
    if let VerifyScheme::RsaPss { salt_len } = request.scheme {
        #[expect(clippy::cast_precision_loss, reason = "a salt length is at most 1024")]
        set("saltLength", &JsValue::from_f64(salt_len as f64))?;
    }
    set("digest", &request.digest.name().into())?;
    set("spki", &Uint8Array::from(&request.spki[..]))?;
    set("message", &Uint8Array::from(&request.message[..]))?;
    set("signature", &Uint8Array::from(&request.signature[..]))?;
    set("fingerprint", &fingerprint_hex(&request.fingerprint()).into())?;
    Ok(out.into())
}

/// A certificate for the viewer.
#[derive(Debug, Serialize, Tsify)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CertificateJs {
    /// The subject name, `CN=…, O=…`.
    pub subject: String,
    /// The issuer name.
    pub issuer: String,
    /// The serial number, hex.
    pub serial: String,
    /// Start of validity, seconds since the epoch.
    pub not_before: f64,
    /// End of validity, seconds since the epoch.
    pub not_after: f64,
    /// `RSA 2048`, `ECDSA P-256`, `ECDSA P-384`, `Ed25519` or `other`.
    pub key: String,
    /// The key usages the certificate states.
    pub key_usage: Vec<&'static str>,
    /// The extended key usages, dotted OIDs.
    pub extended_key_usage: Vec<String>,
    /// SHA-256 of the certificate, hex.
    pub fingerprint: String,
    /// The certificate, DER, as byte values.
    pub der: Vec<u8>,
    /// Whether it says it is a CA.
    pub ca: bool,
    /// Where its issuer answers OCSP queries.
    pub ocsp_urls: Vec<String>,
    /// Where its issuer publishes its revocation list.
    pub crl_urls: Vec<String>,
    /// What revocation data says of it.
    pub revocation: StatusJs,
}

/// A status with a reason or a time.
#[derive(Debug, Serialize, Tsify)]
#[serde(rename_all = "camelCase")]
pub(crate) struct StatusJs {
    /// The verdict, as a short name.
    pub status: &'static str,
    /// Why, for the verdicts that give a reason.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[tsify(optional)]
    pub reason: Option<&'static str>,
    /// For `trusted`, where the anchor comes from.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[tsify(optional)]
    pub source: Option<String>,
    /// For `revoked`, when (seconds since the epoch), and for `timestamp` and `claimed`, the time.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[tsify(optional)]
    pub at: Option<f64>,
    /// For `valid`, the digest; for `earlierRevision`, nothing (see `uncoveredBytes`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[tsify(optional)]
    pub digest: Option<&'static str>,
    /// For `earlierRevision`, the bytes after the signed revision.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[tsify(optional)]
    pub uncovered_bytes: Option<f64>,
    /// For a timestamp, the authority's name.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[tsify(optional)]
    pub authority: Option<String>,
}

impl StatusJs {
    const fn of(status: &'static str) -> Self {
        Self {
            status,
            reason: None,
            source: None,
            at: None,
            digest: None,
            uncovered_bytes: None,
            authority: None,
        }
    }

    const fn reason(status: &'static str, reason: &'static str) -> Self {
        let mut out = Self::of(status);
        out.reason = Some(reason);
        out
    }
}

#[expect(clippy::cast_precision_loss, reason = "seconds and byte counts are well inside 2^53")]
const fn number(n: i64) -> f64 {
    n as f64
}

fn revocation(status: RevocationStatus) -> StatusJs {
    match status {
        RevocationStatus::Good => StatusJs::of("good"),
        RevocationStatus::Revoked { at } => StatusJs {
            at: at.map(number),
            ..StatusJs::of("revoked")
        },
        RevocationStatus::Unknown => StatusJs::of("unknown"),
        _ => StatusJs::of("notChecked"),
    }
}

impl From<&CertificateInfo> for CertificateJs {
    fn from(c: &CertificateInfo) -> Self {
        Self {
            subject: c.subject.clone(),
            issuer: c.issuer.clone(),
            serial: c.serial.clone(),
            not_before: number(c.not_before),
            not_after: number(c.not_after),
            key: c.key.clone(),
            key_usage: c.key_usage.clone(),
            extended_key_usage: c.extended_key_usage.clone(),
            fingerprint: c.fingerprint.clone(),
            der: c.der.clone(),
            ca: c.ca,
            ocsp_urls: c.ocsp_urls.clone(),
            crl_urls: c.crl_urls.clone(),
            revocation: revocation(c.revocation),
        }
    }
}

/// Who signed.
#[derive(Debug, Serialize, Tsify)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SignerJs {
    /// The signer's certificate.
    pub certificate: CertificateJs,
    /// From the signer's certificate up to the anchor reached (included), or the ones the file carries.
    pub chain: Vec<CertificateJs>,
}

impl From<&SignerInfo> for SignerJs {
    fn from(s: &SignerInfo) -> Self {
        Self {
            certificate: (&s.certificate).into(),
            chain: s.chain.iter().map(Into::into).collect(),
        }
    }
}

/// What the signer wrote about themselves in the signature dictionary.
#[derive(Debug, Serialize, Tsify)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ClaimsJs {
    /// `/Name`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[tsify(optional)]
    pub name: Option<String>,
    /// `/Reason`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[tsify(optional)]
    pub reason: Option<String>,
    /// `/Location`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[tsify(optional)]
    pub location: Option<String>,
    /// `/ContactInfo`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[tsify(optional)]
    pub contact_info: Option<String>,
}

/// What validation found for one signature.
#[derive(Debug, Serialize, Tsify)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SignatureReportJs {
    /// The signature field's ID (`f12.0`), when it has one.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[tsify(optional)]
    pub field: Option<String>,
    /// The field's name.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[tsify(optional)]
    pub field_name: Option<String>,
    /// `approval`, `certification`, `docTimestamp` or `usageRights`.
    #[tsify(type = "\"approval\" | \"certification\" | \"docTimestamp\" | \"usageRights\" | \"other\"")]
    pub kind: &'static str,
    /// The format the `/SubFilter` declares.
    #[tsify(type = "\"pades\" | \"pkcs7Detached\" | \"documentTimestamp\" | \"deprecated\" | \"unknown\"")]
    pub format: &'static str,
    /// Whether the signed bytes are the file's: `intact`, `broken` (`digest mismatch`), `malformed` or `unchecked`.
    pub integrity: StatusJs,
    /// Whether the signature verifies: `valid` (with its `digest`), `invalid`, `unsupported` or `notChecked`.
    pub cryptography: StatusJs,
    /// `trusted` (with its `source`), `untrusted`, `expired`, `revoked`, `unknown` or `notChecked`.
    pub trust: StatusJs,
    /// What revocation data says of the signer's certificate.
    pub revocation: StatusJs,
    /// `wholeFile`, `earlierRevision` (with `uncoveredBytes`) or `notChecked`.
    pub coverage: StatusJs,
    /// What changed after the signature: `notChecked`, `none`, `permittedLtv`, `formFill`, `annotations`
    /// or `other` (with its `findings`).
    pub modifications: ModificationsJs,
    /// `unknown`, `claimed` (the signer's clock) or `timestamp` (an authority's), with `at`.
    pub time: StatusJs,
    /// Who signed.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[tsify(optional)]
    pub signer: Option<SignerJs>,
    /// What the signer wrote about themselves.
    pub claims: ClaimsJs,
    /// Things worth attention that do not fail the signature.
    pub warnings: Vec<&'static str>,
    /// Intact and cryptographically valid: says nothing of trust or of what changed after.
    pub valid: bool,
    /// `signature-malformed` or `signature-algorithm-unsupported` when validation could not read or accept the signature.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[tsify(optional)]
    pub code: Option<&'static str>,
}

/// What changed after a signature: the verdict, and for `other` each change that fails it.
#[derive(Debug, Serialize, Tsify)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ModificationsJs {
    /// `notChecked`, `none`, `permittedLtv`, `formFill`, `annotations` or `other`.
    #[tsify(type = "\"notChecked\" | \"none\" | \"permittedLtv\" | \"formFill\" | \"annotations\" | \"other\"")]
    pub status: &'static str,
    /// For `other`, what fails it, by object (at most 64, then `limitReached`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[tsify(optional)]
    pub findings: Option<Vec<RevisionChangeJs>>,
}

/// One change after a signature, classified.
#[derive(Debug, Serialize, Tsify)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RevisionChangeJs {
    /// The object number that changed, when one object's change.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[tsify(optional)]
    pub object: Option<u32>,
    /// Why it is classified as it is: `dssData`, `documentTimestamp`, `extensions`, `fieldValue`,
    /// `fieldAppearance`, `formSettings`, `signatureFlags`, `signatureAdded`, `signatureFieldAdded`, `annotationAdded`,
    /// `annotationChanged`, `annotationRemoved`, `metadataChanged` (allowed), or `contentChanged`, `objectFreed`,
    /// `objectRevived`, `catalogChanged`, `pageTreeChanged`, `formFieldChanged`, `fieldCreated`,
    /// `fieldLocked`, `signatureChanged`, `signatureNotBound`, `visibleSignature`, `coveringAnnotation`, `unsignedFieldAppearance`, `dssOverwritten`,
    /// `formFillNotPermitted`, `signatureNotPermitted`, `annotationNotPermitted`,
    /// `repaired`, `prevSkipsSignedRevision`, `unlistedObject`, `unreadable` or `limitReached`.
    #[tsify(
        type = "\"dssData\" | \"documentTimestamp\" | \"extensions\" | \"fieldValue\" | \"fieldAppearance\" | \"formSettings\" | \"signatureFlags\" | \"signatureAdded\" | \"signatureFieldAdded\" | \"annotationAdded\" | \"annotationChanged\" | \"annotationRemoved\" | \"contentChanged\" | \"objectFreed\" | \"objectRevived\" | \"catalogChanged\" | \"pageTreeChanged\" | \"formFieldChanged\" | \"fieldCreated\" | \"fieldLocked\" | \"signatureChanged\" | \"signatureNotBound\" | \"visibleSignature\" | \"coveringAnnotation\" | \"unsignedFieldAppearance\" | \"dssOverwritten\" | \"metadataChanged\" | \"formFillNotPermitted\" | \"signatureNotPermitted\" | \"annotationNotPermitted\" | \"repaired\" | \"prevSkipsSignedRevision\" | \"unlistedObject\" | \"unreadable\" | \"limitReached\""
    )]
    pub reason: &'static str,
    /// `permittedLtv`, `formFill`, `signature`, `annotation` or `other`.
    #[tsify(type = "\"permittedLtv\" | \"formFill\" | \"signature\" | \"annotation\" | \"other\"")]
    pub class: &'static str,
    /// The published attack family it belongs to, when it is one. On a change of an allowed class it
    /// is a hint (a legitimate visible signature names `sneakySignature`), not a verdict: warn when
    /// the report's `modifications` is `other`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[tsify(optional)]
    #[tsify(type = "\"incrementalSaving\" | \"shadow\" | \"evilAnnotation\" | \"sneakySignature\" | \"xrefTrick\"")]
    pub pattern: Option<&'static str>,
    /// The change in plain words.
    pub description: &'static str,
}

impl From<&RevisionChange> for RevisionChangeJs {
    fn from(change: &RevisionChange) -> Self {
        Self {
            object: change.object,
            reason: change.reason.name(),
            class: change.class().name(),
            pattern: change.pattern().map(AttackPattern::name),
            description: change.reason.describe(),
        }
    }
}

fn modifications(value: &ModificationLevel) -> ModificationsJs {
    let (status, findings) = match value {
        ModificationLevel::None => ("none", None),
        ModificationLevel::PermittedLtv => ("permittedLtv", None),
        ModificationLevel::FormFill => ("formFill", None),
        ModificationLevel::Annotations => ("annotations", None),
        ModificationLevel::Other(found) => ("other", Some(found.iter().map(RevisionChangeJs::from).collect())),
        _ => ("notChecked", None),
    };
    ModificationsJs { status, findings }
}

fn kind_name(report: &SignatureReport) -> &'static str {
    use laminapdf::SignatureKind;
    match report.kind {
        SignatureKind::Approval => "approval",
        SignatureKind::Certification => "certification",
        SignatureKind::DocTimeStamp => "docTimestamp",
        SignatureKind::UsageRights => "usageRights",
        _ => "other",
    }
}

fn integrity(value: SignatureIntegrity) -> StatusJs {
    match value {
        SignatureIntegrity::Intact => StatusJs::of("intact"),
        SignatureIntegrity::Broken(reason) => StatusJs::reason("broken", reason),
        SignatureIntegrity::Malformed(reason) => StatusJs::reason("malformed", reason),
        SignatureIntegrity::NotChecked(reason) => StatusJs::reason("notChecked", reason),
        _ => StatusJs::reason("unchecked", "not decided"),
    }
}

fn cryptography(value: CryptoVerdict) -> StatusJs {
    match value {
        CryptoVerdict::Valid { digest } => StatusJs {
            digest: Some(digest.name()),
            ..StatusJs::of("valid")
        },
        CryptoVerdict::Invalid(reason) => StatusJs::reason("invalid", reason),
        CryptoVerdict::Unsupported(reason) => StatusJs::reason("unsupported", reason),
        _ => StatusJs::of("notChecked"),
    }
}

fn trust(value: &SignatureTrust) -> StatusJs {
    match value {
        SignatureTrust::Trusted { source } => StatusJs {
            source: Some(source.clone()),
            ..StatusJs::of("trusted")
        },
        SignatureTrust::Untrusted(reason) => StatusJs::reason("untrusted", reason),
        SignatureTrust::Expired => StatusJs::of("expired"),
        SignatureTrust::Revoked => StatusJs::of("revoked"),
        SignatureTrust::Unknown(reason) => StatusJs::reason("unknown", reason),
        _ => StatusJs::of("notChecked"),
    }
}

fn coverage(value: SignatureCoverage) -> StatusJs {
    match value {
        SignatureCoverage::WholeFile => StatusJs::of("wholeFile"),
        SignatureCoverage::EarlierRevision { uncovered_bytes } => StatusJs {
            #[expect(clippy::cast_precision_loss, reason = "a byte count is well inside 2^53")]
            uncovered_bytes: Some(uncovered_bytes as f64),
            ..StatusJs::of("earlierRevision")
        },
        _ => StatusJs::of("notChecked"),
    }
}

fn time(value: &SigningTime) -> StatusJs {
    match value {
        SigningTime::Claimed { unix } => StatusJs {
            at: Some(number(*unix)),
            ..StatusJs::of("claimed")
        },
        SigningTime::Timestamp { unix, authority } => StatusJs {
            at: Some(number(*unix)),
            authority: Some(authority.clone()),
            ..StatusJs::of("timestamp")
        },
        _ => StatusJs::of("unknown"),
    }
}

impl From<&SignatureReport> for SignatureReportJs {
    fn from(r: &SignatureReport) -> Self {
        Self {
            field: r.field.as_ref().map(ToString::to_string),
            field_name: r.field_name.clone(),
            kind: kind_name(r),
            format: r.format.name(),
            integrity: integrity(r.integrity),
            cryptography: cryptography(r.cryptography),
            trust: trust(&r.trust),
            revocation: revocation(r.revocation),
            coverage: coverage(r.coverage),
            modifications: modifications(&r.modifications),
            time: time(&r.time),
            signer: r.signer.as_ref().map(Into::into),
            claims: ClaimsJs {
                name: r.claims.name.clone(),
                reason: r.claims.reason.clone(),
                location: r.claims.location.clone(),
                contact_info: r.claims.contact_info.clone(),
            },
            warnings: r.warnings.clone(),
            valid: r.is_valid(),
            code: r.code(),
        }
    }
}

#[wasm_bindgen]
impl WasmDocument {
    /// The signature values `validateSignatures` will want checked, in order: the signatures'
    /// own, and each link of each certificate chain. Verify each (WebCrypto) and pass the answers
    /// to `validateSignatures`. The list depends on the document and `options`, not on any answer.
    ///
    /// # Errors
    /// `invalid-argument` for malformed options; the file's own errors.
    #[wasm_bindgen(js_name = signatureChecks, unchecked_return_type = "SignatureCheck[]")]
    pub fn signature_checks(
        &self,
        #[wasm_bindgen(unchecked_param_type = "ValidateOptions")] options: &JsValue,
    ) -> JsResult<JsValue> {
        let options = options_from(options)?;
        let checks = self
            .shared()
            .borrow()
            .signature_checks(&options)
            .map_err(|e| lamina_error(&e))?;
        let out = Array::new();
        for check in &checks {
            out.push(&check_to_js(check)?);
        }
        Ok(out.into())
    }

    /// Validates every signature, given the answers to `signatureChecks(options)` for the same
    /// `options`, each with the fingerprint of its check: `true` for a value that verified, `false`
    /// for one that did not, `null` for one the page could not check (that signature is then
    /// reported as unsupported, never valid). Answers that are not exactly those of the checks
    /// listed are refused with `invalid-argument`, never matched by position. The answers are the
    /// caller's own word: a page that lies about them can make any signature valid.
    ///
    /// # Errors
    /// `invalid-argument` for malformed options or answers; the file's own errors.
    #[wasm_bindgen(js_name = validateSignatures, unchecked_return_type = "SignatureReportJs[]")]
    pub fn validate_signatures(
        &self,
        #[wasm_bindgen(unchecked_param_type = "ValidateOptions")] options: &JsValue,
        #[wasm_bindgen(unchecked_param_type = "SignatureAnswer[]")] verified: &JsValue,
    ) -> JsResult<JsValue> {
        let options = options_from(options)?;
        let answers = answers_from(verified)?;
        let reports = self
            .shared()
            .borrow()
            .validate_signatures(&options, &answers)
            .map_err(|e| lamina_error(&e))?;
        settled(&answers)?;
        Ok(to_js(&reports.iter().map(SignatureReportJs::from).collect::<Vec<_>>()))
    }

    /// What changed after the signature in field `field` (`f12.0`), each change classified, with
    /// its reason, the attack family it belongs to and a description. Reads the file alone: no
    /// verifier answers are needed.
    ///
    /// # Errors
    /// `invalid-argument` for a field that is not an ID; `invalid-op` when the document has no
    /// signature in that field.
    #[wasm_bindgen(js_name = diffRevisions, unchecked_return_type = "RevisionChangeJs[]")]
    pub fn diff_revisions(&self, field: &str) -> JsResult<JsValue> {
        let field: FieldId = field
            .parse()
            .map_err(|_| bad("field", "is not a field ID such as f12.0"))?;
        let changes = self
            .shared()
            .borrow()
            .diff_revisions(&field)
            .map_err(|e| lamina_error(&e))?;
        Ok(to_js(&changes.iter().map(RevisionChangeJs::from).collect::<Vec<_>>()))
    }

    /// The bytes of the file as it stood when the signature in field `field` was made: a file of
    /// its own to open for "Open signed version" and the compare view.
    ///
    /// # Errors
    /// `invalid-argument` for a field that is not an ID; `invalid-op` when the document has no
    /// signature in that field or it has no byte range.
    #[wasm_bindgen(js_name = signatureRevision)]
    pub fn signature_revision(&self, field: &str) -> JsResult<Uint8Array> {
        let field: FieldId = field
            .parse()
            .map_err(|_| bad("field", "is not a field ID such as f12.0"))?;
        let bytes = self
            .shared()
            .borrow()
            .signature_revision_bytes(&field)
            .map_err(|e| lamina_error(&e))?;
        Ok(Uint8Array::from(bytes.as_slice()))
    }

    /// Who signed the signature in field `field` (`f12.0`), for a certificate viewer; the answers
    /// are those of `signatureChecks(options)`.
    ///
    /// # Errors
    /// `invalid-argument`; `invalid-op` when the document has no such signature;
    /// `signature-malformed` when its certificate cannot be read.
    #[wasm_bindgen(js_name = signatureSigner, unchecked_return_type = "SignerJs")]
    pub fn signature_signer(
        &self,
        field: &str,
        #[wasm_bindgen(unchecked_param_type = "ValidateOptions")] options: &JsValue,
        #[wasm_bindgen(unchecked_param_type = "SignatureAnswer[]")] verified: &JsValue,
    ) -> JsResult<JsValue> {
        let field: FieldId = field
            .parse()
            .map_err(|_| bad("field", "is not a field ID such as f12.0"))?;
        let options = options_from(options)?;
        let answers = answers_from(verified)?;
        let signer = self
            .shared()
            .borrow()
            .signature_signer(&field, &options, &answers)
            .map_err(|e| lamina_error(&e));
        settled(&answers)?;
        let signer = signer?;
        Ok(to_js(&SignerJs::from(&signer)))
    }
}

#[cfg(test)]
mod tests {
    use laminapdf::{HashAlgorithm, SignatureFormat, VerifyScheme};

    /// The unions the custom TypeScript above declares name every digest and scheme the library has.
    #[test]
    fn the_declared_unions_name_every_digest_and_scheme() {
        let source = include_str!("validation.rs");
        for digest in HashAlgorithm::ALL {
            assert!(
                source.contains(&format!("\\\"{}\\\"", digest.name()))
                    || source.contains(&format!("\"{}\"", digest.name())),
                "{}",
                digest.name()
            );
        }
        for scheme in VerifyScheme::NAMES {
            assert!(source.contains(&format!("\"{scheme}\"")), "{scheme}");
        }
        for reason in laminapdf::ChangeReason::ALL {
            assert!(
                source.contains(&format!("\\\"{}\\\"", reason.name())),
                "{}",
                reason.name()
            );
        }
        for class in laminapdf::ChangeClass::ALL {
            assert!(
                source.contains(&format!("\\\"{}\\\"", class.name())),
                "{}",
                class.name()
            );
        }
        for pattern in laminapdf::AttackPattern::ALL {
            assert!(
                source.contains(&format!("\\\"{}\\\"", pattern.name())),
                "{}",
                pattern.name()
            );
        }
        for format in SignatureFormat::ALL {
            assert!(
                source.contains(&format!("\\\"{}\\\"", format.name())),
                "{}",
                format.name()
            );
        }
    }
}
