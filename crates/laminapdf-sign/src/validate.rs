//! Validating every signature of a document ([ADR 0020] §8): structure first, then the CMS, the
//! chain and time, revocation, and coverage. Nothing is fetched and no clock is read: the caller
//! supplies the time, the anchors, the verifier and any revocation data.
//!
//! The document's own pending edits are not part of what a signature covers, so validation reads
//! the file as it was opened or last saved.
//!
//! [ADR 0020]: https://github.com/laudebugs/laminapdf/blob/main/docs/decisions/0020-signatures-and-crypto-backends.md

use std::collections::BTreeMap;

use laminapdf_cos::{Dict, Document as Cos, ObjRef, Object};
use laminapdf_model::{FieldId, PdfDate};
use laminapdf_ops::Document;
use laminapdf_save::{SavePlanner, SignatureInfo};

use crate::chain::{Entry, Fit, Pool, Purpose, document_fit};
use crate::check::{SignerCheck, check_signer, may_stamp, tst_info};
use crate::cms::unix_seconds;
use crate::error::{Result, SignError};
use crate::inspect::describe;
use crate::report::{
    CryptoVerdict, ModificationLevel, RevocationStatus, SignatureClaims, SignatureCoverage, SignatureFormat,
    SignatureIntegrity, SignatureReport, SignatureTrust, SignerInfo as SignerReport, SigningTime, ValidateOptions,
};
use crate::revdiff::RevisionChange;
use crate::revdiff::analyse;
use crate::revocation::{Evidence, Sources, embedded_certificates};
use crate::signed_data::{self, ID_DATA, ID_TST_INFO, SignedData, TIMESTAMP_TOKEN};
use crate::structure::{self, Structure};
use crate::verify::{Checks, RecordingVerifier, SignatureVerifier, VerifyRequest};

/// Why a signature is listed and not read: the document has more than 512.
pub(crate) const TOO_MANY_SIGNATURES: &str = "too-many-signatures";
/// The most signatures validated in one call.
const MAX_SIGNATURES: usize = 512;
/// The most entries and bytes read from the `/DSS`.
const MAX_DSS_ITEMS: usize = 64;
const MAX_DSS_BYTES: usize = 1 << 20;
/// The depth the field tree is walked to when looking for a field's name.
const MAX_FIELD_DEPTH: usize = 32;

/// Validates each signature of `doc`: one report per signature, oldest first by where each
/// signature's bytes end (the order of the revisions, not of the form's field tree). A signature that is malformed, tampered with or uses an algorithm that cannot be
/// checked is reported as that and never as valid; an error is returned only when the document
/// itself cannot be read.
///
/// `verifier` checks signature values (`SoftwareVerifier` natively;
/// in the browser, [`collect_checks`], WebCrypto and [`ReplayVerifier`](crate::ReplayVerifier)).
///
/// At most 512 signatures are read, the oldest 511 and the newest by revision; the ones between are listed with a
/// [`NotChecked`](crate::SignatureIntegrity::NotChecked) integrity.
///
/// # Errors
/// The document's own errors when the signatures cannot be listed or the file read.
///
/// Added in 0.7.0.
pub fn validate_signatures(
    doc: &Document,
    options: &ValidateOptions,
    verifier: &dyn SignatureVerifier,
) -> Result<Vec<SignatureReport>> {
    // Each distinct check reaches the caller's verifier once, within a bound on how many.
    let checks = Checks::new(verifier);
    let verifier: &dyn SignatureVerifier = &checks;
    let cos = doc.cos();
    let file = cos.whole_input().map_err(laminapdf_ops::Error::from)?;
    let repaired = cos.was_repaired();
    let ends = revision_ends(cos, &file, repaired)?;
    let planner = SavePlanner::new(doc)?;
    // The reports come oldest first, by where each signature's bytes end: the order the revisions
    // were made in, not the order of the form's field tree, which a file may keep as it likes.
    let mut all: Vec<&SignatureInfo> = planner.constraint().signatures.iter().collect();
    all.sort_by_key(|info| info.covers);
    // Past the limit the signatures in the middle are listed as not checked, rather than failing
    // the whole call: the first ones and the newest are read, since the newest is the one that
    // covers the whole file.
    let covers: Vec<Option<u64>> = all.iter().map(|info| info.covers).collect();
    let chosen = selected(&covers, MAX_SIGNATURES);
    let infos: Vec<&SignatureInfo> = chosen.iter().filter_map(|at| all.get(*at).copied()).collect();
    let names = field_names(cos);
    let dss = read_dss(cos);
    let reads: Vec<Read> = infos
        .iter()
        .map(|info| Read::new(cos, info, &file, &ends, &names))
        .collect();
    let parsed: Vec<Option<SignedData<'_>>> = reads
        .iter()
        .map(|r| r.structure.as_ref().ok().and_then(|s| signed_data::parse(&s.contents)))
        .collect();

    // Every certificate there is, once: the signatures', their timestamps', the OCSP responders',
    // the file's DSS, the caller's, and the anchors.
    let mut entries: Vec<Entry<'_>> = Vec::new();
    // The anchors go in first, with room of their own, so a file full of certificates cannot
    // push them out of the pool.
    for anchor in &options.anchors {
        Pool::add(&mut entries, &anchor.certificate, Some(&anchor.source));
    }
    let tokens: Vec<Option<Vec<u8>>> = parsed.iter().map(|sd| sd.as_ref().and_then(token_of)).collect();
    let token_data: Vec<Option<SignedData<'_>>> = tokens
        .iter()
        .map(|t| t.as_deref().and_then(signed_data::parse))
        .collect();
    for sd in parsed.iter().chain(&token_data).flatten() {
        for cert in &sd.certificates {
            Pool::add(&mut entries, cert, None);
        }
    }
    // The caller's data comes first and has a budget of its own: the file's cannot crowd it out.
    let caller_ocsp: Vec<&[u8]> = options.revocation.ocsp.iter().map(Vec::as_slice).collect();
    let file_ocsp: Vec<&[u8]> = dss.ocsp.iter().map(Vec::as_slice).collect();
    let caller_crls: Vec<&[u8]> = options.revocation.crls.iter().map(Vec::as_slice).collect();
    let file_crls: Vec<&[u8]> = dss.crls.iter().map(Vec::as_slice).collect();
    for cert in options
        .certificates
        .iter()
        .chain(&dss.certificates)
        .map(Vec::as_slice)
        .chain(
            caller_ocsp
                .iter()
                .chain(&file_ocsp)
                .flat_map(|der| embedded_certificates(der)),
        )
    {
        Pool::add(&mut entries, cert, None);
    }
    let pool = Pool::link(entries, verifier);
    let evidence = Evidence::gather(
        &pool,
        Sources {
            caller: &caller_ocsp,
            file: &file_ocsp,
        },
        Sources {
            caller: &caller_crls,
            file: &file_crls,
        },
        verifier,
    );

    let mut reports = Vec::with_capacity(reads.len());
    for ((read, sd), token) in reads.iter().zip(&parsed).zip(&token_data) {
        reports.push(report(
            read,
            sd.as_ref(),
            token.as_ref(),
            &Context {
                file: &file,
                pool: &pool,
                evidence: &evidence,
                options,
                verifier,
            },
        ));
    }
    classify_modifications(&mut reports, cos, &file, &infos, planner.constraint().doc_mdp.as_ref());
    let mut by_position: BTreeMap<usize, SignatureReport> = chosen.into_iter().zip(reports).collect();
    let mut reports: Vec<SignatureReport> = all
        .iter()
        .enumerate()
        .map(|(at, info)| by_position.remove(&at).unwrap_or_else(|| not_checked(info)))
        .collect();
    annotate(&mut reports, &checks, &evidence, repaired);
    Ok(reports)
}

/// Sets what changed after each signature (`infos`, oldest first, one report each). It is read
/// from the file alone, never from an answer: the list of checks asked of the verifier does not
/// depend on it.
fn classify_modifications(
    reports: &mut [SignatureReport],
    cos: &Cos,
    file: &[u8],
    infos: &[&SignatureInfo],
    doc_mdp: Option<&laminapdf_save::DocMdp>,
) {
    let analyses = analyse(file, &|| cos.reopen_options(), infos, doc_mdp);
    for (report, analysis) in reports.iter_mut().zip(analyses) {
        if report.coverage != SignatureCoverage::NotChecked {
            report.modifications = analysis.level;
        }
    }
}

/// Says on every report what was left out or doubtful for all of them.
fn annotate(reports: &mut [SignatureReport], checks: &Checks<'_>, evidence: &Evidence, repaired: bool) {
    let notes = [
        (
            checks.exceeded(),
            "the file asks for more signature checks than one validation makes; some were not made",
        ),
        (
            evidence.limited,
            "more revocation data was given than one validation reads, or it took too much work: some was not read",
        ),
        (
            evidence.unreadable,
            "some revocation data could not be read: it is no OCSP response or CRL this validator accepts",
        ),
        (
            repaired,
            "the file was damaged and repaired before it was read, so where a revision ends may be misjudged",
        ),
    ];
    for report in reports {
        report
            .warnings
            .extend(notes.iter().filter(|(on, _)| *on).map(|(_, text)| *text));
    }
}

/// Lists every check [`validate_signatures`] would ask of a verifier, in order, so a page can run
/// them (WebCrypto is asynchronous, a WebAssembly call cannot wait) and hand the answers to a
/// [`ReplayVerifier`](crate::ReplayVerifier). The list depends on the document and the options,
/// never on an answer.
///
/// # Errors
/// As [`validate_signatures`].
///
/// Added in 0.7.0.
pub fn collect_checks(doc: &Document, options: &ValidateOptions) -> Result<Vec<VerifyRequest>> {
    let recorder = RecordingVerifier::new();
    validate_signatures(doc, options, &recorder)?;
    Ok(recorder.into_requests())
}

/// Who signed the signature in field `field`: the certificate and the chain behind it, for the
/// certificate viewer. Runs the validation of that signature, so the chain is the one validation
/// built.
///
/// # Errors
/// `invalid-op` when the document has no such signature; `signature-malformed` when it has one
/// whose certificate cannot be read; the errors of [`validate_signatures`].
///
/// Added in 0.7.0.
pub fn signature_signer(
    doc: &Document,
    field: &FieldId,
    options: &ValidateOptions,
    verifier: &dyn SignatureVerifier,
) -> Result<SignerReport> {
    let reports = validate_signatures(doc, options, verifier)?;
    let report = reports
        .into_iter()
        .find(|r| r.field.as_ref() == Some(field))
        .ok_or(SignError::Ops(laminapdf_ops::Error::InvalidOp(
            "the document has no signature in that field",
        )))?;
    report.signer.ok_or(match report.integrity {
        SignatureIntegrity::Malformed(reason) => SignError::SignatureMalformed(reason),
        _ => SignError::SignatureMalformed("the signature has no readable signer certificate"),
    })
}

/// What changed after the signature in field `field`, each change classified ([`ChangeClass`](crate::ChangeClass)),
/// with its reason and, for a known attack, its family: the list [`ModificationLevel`] sums up.
/// Empty when nothing follows the signed bytes. The analysis is the one [`validate_signatures`]
/// runs, and reads the file alone: no verifier, no clock.
///
/// # Errors
/// `invalid-op` when the document has no signature in that field; the document's own errors
/// when the file cannot be read.
///
/// Added in 0.7.0.
pub fn diff_revisions(doc: &Document, field: &FieldId) -> Result<Vec<RevisionChange>> {
    let cos = doc.cos();
    let file = cos.whole_input().map_err(laminapdf_ops::Error::from)?;
    let planner = SavePlanner::new(doc)?;
    let info = planner
        .constraint()
        .signatures
        .iter()
        .find(|s| s.field.as_ref() == Some(field))
        .ok_or(SignError::Ops(laminapdf_ops::Error::InvalidOp(
            "the document has no signature in that field",
        )))?;
    let mut analyses = analyse(
        &file,
        &|| cos.reopen_options(),
        &[info],
        planner.constraint().doc_mdp.as_ref(),
    );
    Ok(analyses.pop().map(|a| a.changes).unwrap_or_default())
}

/// The bytes of the file as it stood when the signature in field `field` was made: the prefix
/// its `/ByteRange` ends at, which is a file of its own.
///
/// # Errors
/// `invalid-op` when the document has no signature in that field, or the signature has no byte
/// range to cut the file at.
///
/// Added in 0.7.0.
pub fn signature_revision_bytes(doc: &Document, field: &FieldId) -> Result<Vec<u8>> {
    let file = doc.cos().whole_input().map_err(laminapdf_ops::Error::from)?;
    let planner = SavePlanner::new(doc)?;
    let end = planner
        .constraint()
        .signatures
        .iter()
        .find(|s| s.field.as_ref() == Some(field))
        .ok_or(SignError::Ops(laminapdf_ops::Error::InvalidOp(
            "the document has no signature in that field",
        )))?
        .covers
        .and_then(|c| usize::try_from(c).ok())
        .filter(|end| *end > 0 && *end <= file.len())
        .ok_or(SignError::Ops(laminapdf_ops::Error::InvalidOp(
            "the signature has no byte range to cut the file at",
        )))?;
    Ok(file.get(..end).unwrap_or_default().to_vec())
}

/// The file as it stood when the signature in field `field` was made, opened as a document of its
/// own, for "Open signed version" and the compare view. Nothing about it is checked.
///
/// # Errors
/// As [`signature_revision_bytes`]; what opening the bytes returns.
///
/// Added in 0.7.0.
pub fn signature_revision(doc: &Document, field: &FieldId, options: laminapdf_cos::OpenOptions) -> Result<Document> {
    Ok(Document::open(signature_revision_bytes(doc, field)?, options)?)
}

/// Where a signature's bytes may end: the ends of the file's revisions, and each
/// `startxref N %%EOF` trailer whose `N` is the offset of a section of the file's own
/// cross-reference chain (a file with bytes after the last revision, which are then reported as
/// uncovered). A `%%EOF` that follows no such `startxref` is no end.
///
/// What this does not stop: bytes inside a stream that quote a real section's offset and a
/// `%%EOF` look like a trailer. The signer chose where `c + d` falls and the digest covers the
/// bytes before it, so moving it to such a place changes the digest; the rule keeps a stray
/// `%%EOF` from being taken for a revision's end, nothing more.
fn revision_ends(cos: &Cos, file: &[u8], repaired: bool) -> Result<Vec<u64>> {
    let mut ends = cos.revision_ends().map_err(laminapdf_ops::Error::from)?;
    // A file that had to be repaired has no chain to compare with: its trailers must point at a
    // cross-reference section or an object, as the rule was before the chain was read.
    let sections = (!repaired).then(|| cos.xref_section_offsets());
    let mut from = 0usize;
    while let Some(found) = file
        .get(from..)
        .and_then(|rest| rest.windows(9).position(|w| w == b"startxref"))
    {
        let after = from + found + 9;
        from = after;
        if let Some(marker) = trailer_end(file, after, sections) {
            // The marker itself, or with the end-of-line that follows it.
            for extra in 0..=2usize {
                if extra > 0 && !file.get(marker + extra - 1).is_some_and(|b| matches!(b, b'\r' | b'\n')) {
                    break;
                }
                ends.push(u64::try_from(marker + extra).unwrap_or(u64::MAX));
            }
        }
        if ends.len() > 4096 {
            break;
        }
    }
    Ok(ends)
}

/// The end of `%%EOF` when the bytes from `at` are white space, the offset of one of `sections`,
/// white space and `%%EOF`.
fn trailer_end(file: &[u8], at: usize, sections: Option<&[usize]>) -> Option<usize> {
    let rest = file.get(at..)?;
    let skip = |bytes: &[u8]| bytes.iter().take_while(|b| b.is_ascii_whitespace()).count();
    let lead = skip(rest);
    let digits = rest.get(lead..)?.iter().take_while(|b| b.is_ascii_digit()).count();
    if lead == 0 || digits == 0 || digits > 12 {
        return None;
    }
    let offset: usize = core::str::from_utf8(rest.get(lead..lead + digits)?)
        .ok()?
        .parse()
        .ok()?;
    let gap = skip(rest.get(lead + digits..)?);
    let marker = lead + digits + gap;
    if gap == 0 || rest.get(marker..marker + 5)? != b"%%EOF" {
        return None;
    }
    let genuine = sections.map_or_else(
        || {
            // No chain to compare with: the offset must point at a section or an object.
            let target = file.get(offset..).unwrap_or_default();
            let digits = target.iter().take_while(|b| b.is_ascii_digit()).count();
            target.starts_with(b"xref")
                || (digits > 0
                    && target
                        .get(digits..)
                        .is_some_and(|t| t.starts_with(b" ") && t.windows(3).take(24).any(|w| w == b"obj")))
        },
        |chain| chain.contains(&offset),
    );
    genuine.then_some(at + marker + 5)
}

/// One signature as read from the document, before any cryptography.
struct Read {
    info: SignatureInfo,
    name: Option<String>,
    format: SignatureFormat,
    structure: core::result::Result<Structure, &'static str>,
}

impl Read {
    fn new(cos: &Cos, info: &SignatureInfo, file: &[u8], ends: &[u64], names: &[(ObjRef, String)]) -> Self {
        let dict = info
            .value
            .and_then(|r| cos.object(r.num).ok())
            .and_then(|o| o.as_dict().cloned());
        let (format, structure) = match &dict {
            Some(d) => {
                let structure = structure::read(d, file, ends);
                let format = structure
                    .as_ref()
                    .map_or_else(|_| structure::format_of(d), |s| s.format);
                (format, structure)
            }
            None => (
                SignatureFormat::Unknown,
                Err("the signature dictionary is not an indirect object"),
            ),
        };
        let name = info
            .value
            .and_then(|v| names.iter().find(|(r, _)| *r == v))
            .map(|(_, n)| n.clone());
        Self {
            info: info.clone(),
            name,
            format,
            structure,
        }
    }
}

/// What every report is built from.
struct Context<'a, 'p> {
    file: &'a [u8],
    pool: &'a Pool<'p>,
    evidence: &'a Evidence,
    options: &'a ValidateOptions,
    verifier: &'a dyn SignatureVerifier,
}

/// Which signatures are read when at most `limit` can be, given where each one's bytes end (the
/// document lists them in field order, which is not revision order): all of them, or the oldest
/// `limit - 1` and the newest by revision, which covers the most of the file. Ascending positions.
fn selected(covers: &[Option<u64>], limit: usize) -> Vec<usize> {
    if covers.len() <= limit {
        return (0..covers.len()).collect();
    }
    let mut order: Vec<usize> = (0..covers.len()).collect();
    order.sort_by_key(|at| (covers.get(*at).copied().flatten(), *at));
    let mut keep: Vec<usize> = order
        .iter()
        .copied()
        .take(limit.saturating_sub(1))
        .chain(order.last().copied())
        .collect();
    keep.sort_unstable();
    keep.dedup();
    keep
}

/// The report of a signature past the limit of one validation: listed, not looked at.
fn not_checked(info: &SignatureInfo) -> SignatureReport {
    let mut out = base(&Read {
        info: info.clone(),
        name: None,
        format: SignatureFormat::Unknown,
        structure: Err("not read"),
    });
    out.integrity = SignatureIntegrity::NotChecked(TOO_MANY_SIGNATURES);
    out
}

fn base(read: &Read) -> SignatureReport {
    SignatureReport {
        field: read.info.field.clone(),
        field_name: read.name.clone(),
        kind: read.info.kind,
        format: read.format,
        integrity: SignatureIntegrity::Unchecked("not reached"),
        cryptography: CryptoVerdict::NotChecked,
        trust: SignatureTrust::NotChecked,
        revocation: RevocationStatus::NotChecked,
        coverage: SignatureCoverage::NotChecked,
        modifications: ModificationLevel::NotChecked,
        time: SigningTime::Unknown,
        signer: None,
        claims: SignatureClaims::default(),
        warnings: Vec::new(),
    }
}

/// The report of one signature.
fn report(
    read: &Read,
    sd: Option<&SignedData<'_>>,
    token: Option<&SignedData<'_>>,
    cx: &Context<'_, '_>,
) -> SignatureReport {
    let mut out = base(read);
    let structure = match &read.structure {
        Ok(structure) => structure,
        Err(reason) => {
            out.integrity = SignatureIntegrity::Malformed(reason);
            return out;
        }
    };
    out.claims = structure.claims.clone();
    out.coverage = match structure.uncovered(cx.file.len()) {
        0 => SignatureCoverage::WholeFile,
        uncovered_bytes => SignatureCoverage::EarlierRevision { uncovered_bytes },
    };
    if matches!(read.format, SignatureFormat::Deprecated | SignatureFormat::Unknown) {
        out.integrity = SignatureIntegrity::Unchecked("the signature's sub-filter is not one this validator checks");
        out.cryptography = CryptoVerdict::Unsupported("the signature's sub-filter is not one this validator checks");
        return out;
    }
    let Some(sd) = sd else {
        out.integrity = SignatureIntegrity::Malformed("/Contents is not a CMS SignedData with one signer");
        return out;
    };
    let (head, tail) = structure.ranges(cx.file);
    if read.format == SignatureFormat::DocumentTimestamp {
        return timestamp_report(out, sd, &[head, tail], cx);
    }
    let checked = check_signer(
        sd,
        cx.pool,
        &[head, tail],
        ID_DATA,
        read.format == SignatureFormat::Pades,
        cx.verifier,
    );
    let SignerCheck {
        integrity,
        crypto,
        leaf,
        warnings,
        signing_time,
        bound: _,
    } = checked;
    out.integrity = integrity;
    out.cryptography = crypto;
    out.warnings = warnings;
    out.time = structure
        .modified
        .as_deref()
        .and_then(|m| m.parse::<PdfDate>().ok())
        .map(|d| unix_seconds(&d))
        .or(signing_time)
        .map_or(SigningTime::Unknown, |unix| SigningTime::Claimed { unix });
    // A timestamp on the signature gives a time the signer cannot choose.
    let mut at = cx.options.now;
    if let Some(token) = token {
        match timestamp(token, sd.signer.signature, cx) {
            Ok((unix, authority)) => {
                at = unix;
                out.time = SigningTime::Timestamp { unix, authority };
            }
            Err(reason) => out.warnings.push(reason),
        }
    }
    let Some(leaf) = leaf else {
        return out;
    };
    finish(&mut out, leaf, at, Purpose::Document, cx);
    out
}

/// A document timestamp (`ETSI.RFC3161`): the token is `/Contents`, over the signed ranges.
fn timestamp_report(
    mut out: SignatureReport,
    sd: &SignedData<'_>,
    ranges: &[&[u8]],
    cx: &Context<'_, '_>,
) -> SignatureReport {
    let checked = check_signer(
        sd,
        cx.pool,
        &[sd.content.unwrap_or_default()],
        ID_TST_INFO,
        false,
        cx.verifier,
    );
    // An algorithm the validator does not accept is not a malformed token.
    if matches!(checked.integrity, SignatureIntegrity::Unchecked(_)) {
        out.integrity = checked.integrity;
        out.cryptography = checked.crypto;
        return out;
    }
    let Some(info) = sd.content.and_then(tst_info) else {
        out.integrity = SignatureIntegrity::Malformed("/Contents is not a timestamp token");
        return out;
    };
    let SignerCheck {
        integrity,
        crypto,
        leaf,
        warnings,
        bound,
        ..
    } = checked;
    out.warnings = warnings;
    out.cryptography = crypto;
    // A timestamp authority's certificate says so (RFC 3161 §2.3) and is the one the token names.
    let stamps = leaf
        .and_then(|l| cx.pool.entries.get(l))
        .is_some_and(|e| may_stamp(&e.cert));
    if matches!(out.cryptography, CryptoVerdict::Valid { .. }) && !(stamps && bound) {
        out.cryptography = CryptoVerdict::Invalid(
            "the token's certificate is not a timestamp authority's: it lacks the critical time-stamping key usage, or the token does not name it",
        );
    }
    // The token must be over the file's ranges, as well as being itself intact.
    out.integrity = match integrity {
        SignatureIntegrity::Intact if info.imprint == info.algorithm.digest(ranges) => SignatureIntegrity::Intact,
        SignatureIntegrity::Intact => SignatureIntegrity::Broken("digest mismatch"),
        other => other,
    };
    let Some(leaf) = leaf else {
        return out;
    };
    finish(&mut out, leaf, info.gen_time, Purpose::TimeStamp, cx);
    if out.revocation == RevocationStatus::NotChecked {
        out.warnings
            .push("no revocation data covers the timestamp authority's certificate");
    }
    out.time = match out.trust {
        SignatureTrust::Trusted { .. } => SigningTime::Timestamp {
            unix: info.gen_time,
            authority: out
                .signer
                .as_ref()
                .map(|s| s.certificate.subject.clone())
                .unwrap_or_default(),
        },
        _ => SigningTime::Claimed { unix: info.gen_time },
    };
    out
}

/// A timestamp token over `signature`: its time and authority when the token is intact, its
/// signature verifies and a trust anchor vouches for the authority; otherwise why not.
fn timestamp(
    token: &SignedData<'_>,
    signature: &[u8],
    cx: &Context<'_, '_>,
) -> core::result::Result<(i64, String), &'static str> {
    let content = token.content.ok_or("the timestamp token holds no TSTInfo")?;
    let info = tst_info(content).ok_or("the timestamp token holds no readable TSTInfo")?;
    if info.imprint != info.algorithm.digest(&[signature]) {
        return Err("the timestamp is not over this signature");
    }
    let checked = check_signer(token, cx.pool, &[content], ID_TST_INFO, false, cx.verifier);
    if !matches!(
        (checked.integrity, checked.crypto),
        (SignatureIntegrity::Intact, CryptoVerdict::Valid { .. })
    ) {
        return Err("the timestamp token does not verify");
    }
    let leaf = checked.leaf.ok_or("the timestamp's certificate is missing")?;
    let entry = cx
        .pool
        .entries
        .get(leaf)
        .ok_or("the timestamp's certificate is missing")?;
    // The authority's certificate must say it stamps time, and the token must name it: a token
    // signed by the signer's own certificate proves nothing about when.
    if !may_stamp(&entry.cert) || !checked.bound {
        return Err(
            "the timestamp's certificate is not a timestamp authority's (critical time-stamping key usage, named by the token), so its time is not used",
        );
    }
    let (_, trust) = cx.pool.judge(leaf, info.gen_time, Purpose::TimeStamp);
    match trust {
        SignatureTrust::Trusted { .. } => Ok((info.gen_time, crate::x509::name_to_string(entry.cert.subject))),
        _ => Err("no trust anchor vouches for the timestamp's authority, so its time is not used"),
    }
}

/// Trust, revocation and the signer's data, once the signer's certificate and the time are known.
fn finish(out: &mut SignatureReport, leaf: usize, at: i64, purpose: Purpose, cx: &Context<'_, '_>) {
    let (path, mut trust) = cx.pool.judge(leaf, at, purpose);
    if purpose == Purpose::Document
        && cx
            .pool
            .entries
            .get(leaf)
            .is_some_and(|e| document_fit(&e.cert) == Fit::Advisory)
    {
        out.warnings
            .push("the signer's certificate is not intended for document signing (extended key usage)");
    }
    let mut chain = Vec::new();
    let mut worst = RevocationStatus::NotChecked;
    for (position, index) in path.iter().enumerate() {
        let Some(entry) = cx.pool.entries.get(*index) else {
            continue;
        };
        // An anchor is trusted without asking whether it was revoked.
        let status = if entry.anchor.is_some() {
            RevocationStatus::NotChecked
        } else {
            cx.evidence.status(*index, at)
        };
        if position == 0 {
            out.revocation = status;
        }
        if matches!(status, RevocationStatus::Revoked { .. }) {
            worst = status;
        }
        chain.push(describe(&entry.cert, status));
    }
    if matches!(worst, RevocationStatus::Revoked { .. }) {
        trust = SignatureTrust::Revoked;
        out.revocation = worst;
    }
    // Who vouches for the signer says nothing of a signature that is not intact and valid; the
    // chain is still shown for the viewer.
    out.trust = if out.is_valid() {
        trust
    } else {
        SignatureTrust::NotChecked
    };
    let certificate = chain.first().cloned();
    out.signer = certificate.map(|certificate| SignerReport { certificate, chain });
}

/// The timestamp token the signature carries as an unsigned attribute, DER.
fn token_of(sd: &SignedData<'_>) -> Option<Vec<u8>> {
    let value = sd.signer.unsigned_attribute(TIMESTAMP_TOKEN).ok().flatten()?;
    Some(value.whole.to_vec())
}

/// The names of the signature fields: the partial names joined by dots, keyed by the object
/// their `/V` refers to.
fn field_names(cos: &Cos) -> Vec<(ObjRef, String)> {
    let mut out = Vec::new();
    let Ok(catalog) = cos.catalog() else { return out };
    let Some(form) = catalog.get("AcroForm").and_then(|f| cos.deref(f).ok()) else {
        return out;
    };
    let Some(roots) = form
        .as_dict()
        .and_then(|d| d.get("Fields"))
        .and_then(|f| cos.deref(f).ok())
        .and_then(|f| f.as_array().map(<[Object]>::to_vec))
    else {
        return out;
    };
    let mut stack: Vec<(Object, String, usize)> = roots.into_iter().rev().map(|o| (o, String::new(), 0)).collect();
    let mut seen = 0usize;
    while let Some((object, prefix, depth)) = stack.pop() {
        seen += 1;
        if seen > 20_000 || depth > MAX_FIELD_DEPTH {
            break;
        }
        let Ok(resolved) = cos.deref(&object) else { continue };
        let Some(dict) = resolved.as_dict() else { continue };
        let name = match dict.get("T") {
            Some(Object::String(s)) => {
                let partial: String = s.bytes.iter().map(|b| char::from(*b)).collect();
                if prefix.is_empty() {
                    partial
                } else {
                    format!("{prefix}.{partial}")
                }
            }
            _ => prefix.clone(),
        };
        if let Some(value) = dict.get("V").and_then(Object::as_ref) {
            out.push((value, name.clone()));
        }
        if let Some(kids) = dict
            .get("Kids")
            .and_then(|k| cos.deref(k).ok())
            .and_then(|k| k.as_array().map(<[Object]>::to_vec))
        {
            stack.extend(kids.into_iter().rev().map(|k| (k, name.clone(), depth + 1)));
        }
    }
    out
}

/// What the file's `/DSS` holds ([ETSI EN 319 142-1] §5.4.2): certificates, OCSP responses and
/// CRLs, as DER.
#[derive(Debug, Default)]
struct Dss {
    certificates: Vec<Vec<u8>>,
    ocsp: Vec<Vec<u8>>,
    crls: Vec<Vec<u8>>,
}

fn read_dss(cos: &Cos) -> Dss {
    let mut dss = Dss::default();
    let Some(catalog) = cos.catalog().ok() else {
        return dss;
    };
    let Some(dict) = catalog
        .get("DSS")
        .and_then(|d| cos.deref(d).ok())
        .and_then(|d| d.as_dict().cloned())
    else {
        return dss;
    };
    for (key, into) in [
        ("Certs", &mut dss.certificates),
        ("OCSPs", &mut dss.ocsp),
        ("CRLs", &mut dss.crls),
    ] {
        let items = array(cos, &dict, key);
        for item in items.into_iter().take(MAX_DSS_ITEMS) {
            let Ok(resolved) = cos.deref(&item) else { continue };
            if let Object::Stream(stream) = &*resolved
                && let Ok(bytes) = cos.decode_stream_prefix(stream, MAX_DSS_BYTES)
                && bytes.1
            {
                into.push(bytes.0);
            }
        }
    }
    dss
}

fn array(cos: &Cos, dict: &Dict, key: &str) -> Vec<Object> {
    dict.get(key)
        .and_then(|v| cos.deref(v).ok())
        .and_then(|v| v.as_array().map(<[Object]>::to_vec))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use laminapdf_save::{SignatureInfo, SignatureKind};

    use super::{not_checked, selected, trailer_end};

    #[test]
    fn past_the_limit_the_oldest_and_the_newest_by_revision_are_read_whatever_the_field_order() {
        assert_eq!(selected(&[Some(1), Some(2), Some(3)], 512), [0, 1, 2]);
        // 600 signatures in field order, ends rising, but the field tree lists the newest (the one
        // that covers the whole file) late in the list, at position 550.
        let mut covers: Vec<Option<u64>> = (0..600u64).map(|n| Some(1_000 + n * 10)).collect();
        covers[550] = Some(1_000_000);
        let chosen = selected(&covers, 512);
        assert_eq!(chosen.len(), 512);
        assert!(chosen.contains(&550), "the newest by revision is read");
        assert!(!chosen.contains(&599), "the second newest is the one left out");
        assert!(chosen.contains(&0) && chosen.contains(&510));
    }

    #[test]
    fn a_signature_past_the_limit_is_listed_as_not_checked_never_as_valid_or_as_an_error() {
        let report = not_checked(&SignatureInfo::new(SignatureKind::Approval));
        assert!(!report.is_valid());
        assert!(report.code().is_none());
        assert!(matches!(report.integrity, crate::SignatureIntegrity::NotChecked(_)));
    }

    #[test]
    fn a_trailer_is_a_revision_end_only_when_its_offset_is_a_section_of_the_chain() {
        let file = b"%PDF-1.7\nxref\n0 1\ntrailer\nstartxref\n9\n%%EOF\n";
        let at = file.windows(9).position(|w| w == b"startxref").unwrap() + 9;
        assert_eq!(trailer_end(file, at, Some(&[9])), Some(file.len() - 1));
        // The same words inside a stream, naming an offset that is no section of the chain.
        let decoy = b"%PDF-1.7\n1 0 obj\nstream\nstartxref\n3\n%%EOF\nendstream\nendobj\n";
        let at = decoy.windows(9).position(|w| w == b"startxref").unwrap() + 9;
        assert_eq!(trailer_end(decoy, at, Some(&[9])), None);
        // An offset that points at an object, which a stream can easily quote, is no section.
        assert_eq!(trailer_end(decoy, at, Some(&[])), None);
        // A bare %%EOF, and a number that points past the file.
        assert_eq!(trailer_end(b"startxref\n99999\n%%EOF", 9, Some(&[9])), None);
        assert_eq!(trailer_end(b"startxref %%EOF", 9, Some(&[9])), None);
    }
}
