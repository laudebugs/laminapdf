//! OCSP responses (RFC 6960) and CRLs (RFC 5280 §5) read as evidence about the certificates of a
//! chain. Nothing is fetched: the edge supplies the DER ([`RevocationData`](crate::RevocationData)),
//! or the file's `/DSS` holds it. Evidence counts only when its signature verifies under the
//! issuer's key (or a responder certificate the issuer signed for OCSP), so a forged "good" is
//! worth nothing; and the checks asked of the verifier cover every pair of certificates whose
//! names fit, not just the ones a chain ends up using (see [`crate::verify`]).

use crate::asn1::{Element, bit_string, parts, time, unsigned_integer, whole};
use std::cell::Cell;
use std::collections::BTreeMap;
use std::sync::Arc;

use crate::chain::{Entry, Pool};
use crate::report::RevocationStatus;
use crate::scheme;
use crate::verify::{HashAlgorithm, SignatureVerifier, VerifyOutcome, VerifyRequest};
use crate::x509::{AlgorithmId, Certificate, KU_CRL_SIGN, algorithm_id};

/// The most OCSP responses and CRLs read.
const MAX_ITEMS: usize = 32;
const ID_PKIX_OCSP_BASIC: &[u8] = &[0x2b, 0x06, 0x01, 0x05, 0x05, 0x07, 0x30, 0x01, 0x01];
/// `id-kp-OCSPSigning`.
const KP_OCSP_SIGNING: &[u8] = &[0x2b, 0x06, 0x01, 0x05, 0x05, 0x07, 0x03, 0x09];
const CRL_NUMBER: &[u8] = &[0x55, 0x1d, 0x14];
const AUTHORITY_KEY_ID: &[u8] = &[0x55, 0x1d, 0x23];

/// What names an answer: its certificate's serial number, the hash algorithm, and the hashes of the
/// issuer's name and key.
type AnswerKey<'k> = (&'k [u8], &'static str, &'k [u8], &'k [u8]);

/// One answer about one certificate.
#[derive(Debug, Clone, Copy)]
struct Answer {
    status: RevocationStatus,
    /// The answer holds from this time (`thisUpdate`) ...
    from: i64,
    /// ... to this one (`nextUpdate`), when stated.
    until: Option<i64>,
}

/// An OCSP response whose structure was read.
#[derive(Debug)]
struct Ocsp<'a> {
    tbs: &'a [u8],
    algorithm: AlgorithmId<'a>,
    signature: &'a [u8],
    responder_name: Option<&'a [u8]>,
    responder_key_hash: Option<&'a [u8]>,
    produced_at: i64,
    singles: Vec<Single<'a>>,
    certificates: Vec<&'a [u8]>,
}

#[derive(Debug)]
struct Single<'a> {
    algorithm: HashAlgorithm,
    name_hash: &'a [u8],
    key_hash: &'a [u8],
    serial: &'a [u8],
    answer: Answer,
}

fn read_ocsp(der: &[u8]) -> Option<Ocsp<'_>> {
    let response = whole(der, false)?;
    let mut top = parts(&response, 0x30)?.into_iter();
    let status = top.next().filter(|e| e.tag == 0x0a)?;
    if status.content != [0] {
        return None;
    }
    let bytes = top.next().filter(|e| e.tag == 0xa0)?;
    let bytes = parts(&whole(bytes.content, false)?, 0x30)?;
    let [kind, wrapped] = bytes.as_slice() else {
        return None;
    };
    if kind.content != ID_PKIX_OCSP_BASIC || wrapped.tag != 0x04 {
        return None;
    }
    let basic = whole(wrapped.content, false)?;
    let mut fields = parts(&basic, 0x30)?.into_iter();
    let tbs = fields.next().filter(|e| e.tag == 0x30)?;
    let algorithm = algorithm_id(&fields.next()?)?;
    let (signature, unused) = bit_string(&fields.next()?)?;
    if unused != 0 {
        return None;
    }
    let mut certificates = Vec::new();
    if let Some(certs) = fields.next() {
        if certs.tag != 0xa0 {
            return None;
        }
        for cert in parts(&whole(certs.content, false)?, 0x30)? {
            certificates.push(cert.whole);
        }
    }
    let mut data = parts(&tbs, 0x30)?.into_iter().peekable();
    if data.peek()?.tag == 0xa0 {
        data.next();
    }
    let responder = data.next()?;
    let (responder_name, responder_key_hash) = match responder.tag {
        0xa1 => (Some(whole(responder.content, false)?.whole), None),
        0xa2 => (
            None,
            Some(whole(responder.content, false).filter(|e| e.tag == 0x04)?.content),
        ),
        _ => return None,
    };
    let produced_at = time(&data.next().filter(|e| e.tag == 0x18)?)?;
    let mut singles = Vec::new();
    for single in parts(&data.next()?, 0x30)? {
        singles.push(read_single(&single)?);
    }
    Some(Ocsp {
        tbs: tbs.whole,
        algorithm,
        signature,
        responder_name,
        responder_key_hash,
        produced_at,
        singles,
        certificates,
    })
}

fn read_single<'a>(single: &Element<'a>) -> Option<Single<'a>> {
    let mut fields = parts(single, 0x30)?.into_iter();
    let id = parts(&fields.next()?, 0x30)?;
    let [algorithm, name_hash, key_hash, serial] = id.as_slice() else {
        return None;
    };
    let status = fields.next()?;
    let this_update = time(&fields.next().filter(|e| e.tag == 0x18)?)?;
    let next_update = match fields.next() {
        Some(e) if e.tag == 0xa0 => Some(time(&whole(e.content, false).filter(|t| t.tag == 0x18)?)?),
        _ => None,
    };
    let status = match status.tag {
        0x80 => RevocationStatus::Good,
        0xa1 => RevocationStatus::Revoked {
            at: parts(&status, 0xa1).and_then(|items| time(items.first()?)),
        },
        0x82 => RevocationStatus::Unknown,
        _ => return None,
    };
    Some(Single {
        algorithm: scheme::hash(&algorithm_id(algorithm)?)?,
        name_hash: name_hash.content,
        key_hash: key_hash.content,
        serial: unsigned_integer(serial)?,
        answer: Answer {
            status,
            from: this_update,
            until: next_update,
        },
    })
}

/// A CRL whose structure was read.
#[derive(Debug)]
struct Crl<'a> {
    tbs: &'a [u8],
    algorithm: AlgorithmId<'a>,
    signature: &'a [u8],
    issuer: &'a [u8],
    this_update: i64,
    next_update: Option<i64>,
    /// Serial numbers revoked, with when.
    revoked: Vec<(&'a [u8], Option<i64>)>,
    /// A critical extension this reader does not know: the list is not used.
    unusable: bool,
}

fn read_crl(der: &[u8]) -> Option<Crl<'_>> {
    let list = whole(der, false)?;
    let top = parts(&list, 0x30)?;
    let [tbs, algorithm, value] = top.as_slice() else {
        return None;
    };
    let (signature, unused) = bit_string(value)?;
    if unused != 0 {
        return None;
    }
    let mut fields = parts(tbs, 0x30)?.into_iter().peekable();
    if fields.peek()?.tag == 0x02 {
        fields.next();
    }
    let _inner = fields.next()?;
    let issuer = fields.next().filter(|e| e.tag == 0x30)?;
    let this_update = time(&fields.next()?)?;
    let mut next_update = None;
    if fields.peek().is_some_and(|e| e.tag == 0x17 || e.tag == 0x18) {
        next_update = time(&fields.next()?);
    }
    let mut revoked = Vec::new();
    let mut unusable = false;
    for field in fields {
        match field.tag {
            0x30 => {
                for entry in parts(&field, 0x30)? {
                    let items = parts(&entry, 0x30)?;
                    revoked.push((unsigned_integer(items.first()?)?, items.get(1).and_then(time)));
                }
            }
            0xa0 => {
                for extension in parts(&whole(field.content, false)?, 0x30)? {
                    let items = parts(&extension, 0x30)?;
                    let critical = items.get(1).is_some_and(|e| e.tag == 0x01 && e.content != [0]);
                    let id = items.first()?.content;
                    if critical && id != CRL_NUMBER && id != AUTHORITY_KEY_ID {
                        unusable = true;
                    }
                }
            }
            _ => {}
        }
    }
    Some(Crl {
        tbs: tbs.whole,
        algorithm: algorithm_id(algorithm)?,
        signature,
        issuer: issuer.whole,
        this_update,
        next_update,
        revoked,
        unusable,
    })
}

/// The items once each, in order: the same response given twice (a file's DSS and the caller's)
/// is read once.
fn distinct<'a>(items: &[&'a [u8]]) -> Vec<&'a [u8]> {
    let mut out: Vec<&[u8]> = Vec::new();
    for item in items {
        if !out.contains(item) {
            out.push(item);
        }
    }
    out
}

/// The most revocation items of one kind looked at, from the caller and from the file each: junk
/// that fails to parse is skipped without using the budget of usable ones, but the looking is bounded.
const MAX_SCAN: usize = 256;
/// The most work one validation spends on revocation data: each answer looked at counts one, each
/// hash one per 64 bytes. Past it the rest is not read and the reports say so.
const MAX_WORK: usize = 2_000_000;

/// Revocation data from the caller and from the file's `/DSS`, each with a budget of its own, the
/// caller's first.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Sources<'a> {
    pub(crate) caller: &'a [&'a [u8]],
    pub(crate) file: &'a [&'a [u8]],
}

/// The usable items of `sources` in order, at most [`MAX_ITEMS`] from each of the caller and the
/// file; `dropped` is set when usable items were left out or the scan limit was reached.
fn usable<'a, T>(sources: Sources<'a>, parse: fn(&'a [u8]) -> Option<T>, dropped: &mut bool) -> Vec<T> {
    let mut out = Vec::new();
    for list in [sources.caller, sources.file] {
        let mut taken = 0usize;
        let items = distinct(list);
        if items.len() > MAX_SCAN {
            *dropped = true;
        }
        for item in items.into_iter().take(MAX_SCAN) {
            let Some(parsed) = parse(item) else { continue };
            if taken >= MAX_ITEMS {
                *dropped = true;
                break;
            }
            taken += 1;
            out.push(parsed);
        }
    }
    out
}

/// A running count of the work revocation data costs, in the units of [`MAX_WORK`].
#[derive(Debug, Default)]
struct Work(Cell<usize>);

impl Work {
    fn add(&self, units: usize) {
        self.0.set(self.0.get().saturating_add(units));
    }

    fn spent(&self) -> bool {
        self.0.get() > MAX_WORK
    }
}

/// What the revocation data says of each certificate of the pool.
#[derive(Debug, Default)]
pub(crate) struct Evidence {
    /// Per pool entry, the answers whose signatures verified.
    answers: Vec<Vec<Answer>>,
    /// The work spent, a count that does not depend on the clock.
    #[cfg_attr(not(test), expect(dead_code, reason = "read by the test that bounds the work"))]
    pub(crate) work: usize,
    /// Usable items were left out, or the work budget ran out: some data was not read.
    pub(crate) incomplete: bool,
}

impl Evidence {
    /// Checks every OCSP response and CRL against every pool certificate whose issuer name fits.
    pub(crate) fn gather(
        pool: &Pool<'_>,
        ocsp: Sources<'_>,
        crls: Sources<'_>,
        verifier: &dyn SignatureVerifier,
    ) -> Self {
        let mut answers = vec![Vec::new(); pool.entries.len()];
        let work = Work::default();
        let mut incomplete = false;
        for response in usable(ocsp, read_ocsp, &mut incomplete) {
            if work.spent() {
                incomplete = true;
                break;
            }
            check_ocsp(pool, &response, &mut answers, &work, verifier);
        }
        for list in usable(crls, |der| read_crl(der).filter(|l| !l.unusable), &mut incomplete) {
            if work.spent() {
                incomplete = true;
                break;
            }
            work.add(list.revoked.len() + 1);
            check_crl(pool, &list, &mut answers, verifier);
        }
        Self {
            answers,
            incomplete: incomplete || work.spent(),
            work: work.0.get(),
        }
    }

    /// The status of pool entry `entry` at time `at`: the answer in force then, a revocation at or
    /// before `at` winning.
    pub(crate) fn status(&self, entry: usize, at: i64) -> RevocationStatus {
        let mut status = RevocationStatus::NotChecked;
        for answer in self.answers.get(entry).into_iter().flatten() {
            if answer.from > at || answer.until.is_some_and(|u| u < at) {
                continue;
            }
            match answer.status {
                RevocationStatus::Revoked { at: when } if when.is_none_or(|w| w <= at) => return answer.status,
                RevocationStatus::Revoked { .. } | RevocationStatus::Good => status = RevocationStatus::Good,
                RevocationStatus::Unknown if status == RevocationStatus::NotChecked => {
                    status = RevocationStatus::Unknown;
                }
                _ => {}
            }
        }
        status
    }
}

fn verify_with(
    issuer: &Entry<'_>,
    algorithm: &AlgorithmId<'_>,
    message: &Arc<[u8]>,
    signature: &Arc<[u8]>,
    verifier: &dyn SignatureVerifier,
) -> bool {
    let Ok((scheme, digest)) = scheme::scheme(algorithm, HashAlgorithm::Sha256) else {
        return false;
    };
    scheme::key_fits(issuer.cert.key, scheme).is_ok()
        && verifier.verify(&VerifyRequest {
            scheme,
            digest,
            spki: issuer.spki(),
            message: Arc::clone(message),
            signature: Arc::clone(signature),
        }) == VerifyOutcome::Valid
}

/// The content of a certificate's public key BIT STRING, which `issuerKeyHash` hashes.
fn key_bytes<'a>(cert: &Certificate<'a>) -> Option<&'a [u8]> {
    let spki = whole(cert.spki, false)?;
    let items = parts(&spki, 0x30)?;
    bit_string(items.get(1)?).map(|(bytes, _)| bytes)
}

fn check_ocsp(
    pool: &Pool<'_>,
    response: &Ocsp<'_>,
    answers: &mut [Vec<Answer>],
    work: &Work,
    verifier: &dyn SignatureVerifier,
) {
    let (tbs, signature): (Arc<[u8]>, Arc<[u8]>) = (Arc::from(response.tbs), Arc::from(response.signature));
    // The answers by what names them, so a certificate finds its answer by lookup: no scan of the
    // answers per certificate and issuer, and each hash computed once.
    let mut index: BTreeMap<AnswerKey<'_>, &Single<'_>> = BTreeMap::new();
    let mut algorithms: Vec<HashAlgorithm> = Vec::new();
    for single in &response.singles {
        work.add(1);
        index
            .entry((
                single.serial,
                single.algorithm.name(),
                single.name_hash,
                single.key_hash,
            ))
            .or_insert(single);
        if !algorithms.contains(&single.algorithm) {
            algorithms.push(single.algorithm);
        }
    }
    let serials: Vec<&[u8]> = response.singles.iter().map(|s| s.serial).collect();
    let mut name_hashes: BTreeMap<(&'static str, &[u8]), Vec<u8>> = BTreeMap::new();
    let mut key_hashes: BTreeMap<(&'static str, usize), Vec<u8>> = BTreeMap::new();
    // Whether the issuer vouches for this response is asked once per issuer, and each responder
    // candidate once, however many certificates and answers the response covers: pool
    // certificates need no valid signature, so the work must not grow with their product.
    let mut vouched: BTreeMap<usize, bool> = BTreeMap::new();
    let mut checked: BTreeMap<usize, bool> = BTreeMap::new();
    for (subject, entry) in pool.entries.iter().enumerate() {
        // An anchor is trusted as given: what revocation says of it is not asked.
        if entry.anchor.is_some() || !serials.contains(&entry.cert.serial) {
            continue;
        }
        for &issuer in pool.with_subject(entry.cert.issuer) {
            if work.spent() {
                return;
            }
            let Some(issuer_entry) = pool.entries.get(issuer) else {
                continue;
            };
            let Some(key) = key_bytes(&issuer_entry.cert) else {
                continue;
            };
            let mut found: Option<&Single<'_>> = None;
            for &algorithm in &algorithms {
                work.add(1);
                let name_hash = name_hashes
                    .entry((algorithm.name(), entry.cert.issuer))
                    .or_insert_with(|| {
                        work.add(1 + entry.cert.issuer.len() / 64);
                        algorithm.digest(&[entry.cert.issuer])
                    })
                    .clone();
                let key_hash = key_hashes
                    .entry((algorithm.name(), issuer))
                    .or_insert_with(|| {
                        work.add(1 + key.len() / 64);
                        algorithm.digest(&[key])
                    })
                    .clone();
                if let Some(single) = index.get(&(entry.cert.serial, algorithm.name(), &name_hash[..], &key_hash[..])) {
                    found = Some(single);
                    break;
                }
            }
            let Some(single) = found else { continue };
            let signed = *vouched.entry(issuer).or_insert_with(|| {
                // Every candidate responder is checked whatever the earlier answers, so the
                // checks asked depend on the data only (see `crate::verify`).
                let candidates = responders(pool, response, issuer);
                let verdicts: Vec<bool> = candidates
                    .iter()
                    .map(|&r| {
                        *checked.entry(r).or_insert_with(|| {
                            pool.entries
                                .get(r)
                                .is_some_and(|e| verify_with(e, &response.algorithm, &tbs, &signature, verifier))
                        })
                    })
                    .collect();
                candidates
                    .iter()
                    .zip(&verdicts)
                    .any(|(&r, &ok)| ok && (r == issuer || authorised_responder(pool, r, issuer, response.produced_at)))
            });
            if signed && let Some(list) = answers.get_mut(subject) {
                list.push(single.answer);
            }
        }
    }
}

/// The pool entries that may have signed `response` for `issuer`: the issuer, and each
/// certificate by the responder's name or key hash that the issuer's name issued.
fn responders(pool: &Pool<'_>, response: &Ocsp<'_>, issuer: usize) -> Vec<usize> {
    let Some(issuer_name) = pool.entries.get(issuer).map(|e| e.cert.subject) else {
        return Vec::new();
    };
    let mut out = vec![issuer];
    for (at, entry) in pool.entries.iter().enumerate() {
        if at == issuer || entry.cert.issuer != issuer_name {
            continue;
        }
        let by_name = response.responder_name == Some(entry.cert.subject);
        let by_key = response
            .responder_key_hash
            .is_some_and(|hash| key_bytes(&entry.cert).is_some_and(|k| HashAlgorithm::Sha1.digest(&[k]) == hash));
        if by_name || by_key {
            out.push(at);
        }
    }
    out
}

/// A delegated responder: signed by the issuer, with the OCSP-signing extended key usage, and
/// valid when it answered.
fn authorised_responder(pool: &Pool<'_>, responder: usize, issuer: usize, at: i64) -> bool {
    pool.issued(responder, issuer)
        && pool
            .entries
            .get(responder)
            .is_some_and(|e| e.cert.ext_key_usage.contains(&KP_OCSP_SIGNING) && e.cert.valid_at(at))
}

fn check_crl(pool: &Pool<'_>, list: &Crl<'_>, answers: &mut [Vec<Answer>], verifier: &dyn SignatureVerifier) {
    let (tbs, signature): (Arc<[u8]>, Arc<[u8]>) = (Arc::from(list.tbs), Arc::from(list.signature));
    for &issuer in pool.with_subject(list.issuer) {
        let Some(issuer_entry) = pool.entries.get(issuer) else {
            continue;
        };
        if issuer_entry.cert.key_usage.is_some_and(|u| u & KU_CRL_SIGN == 0) {
            continue;
        }
        if !verify_with(issuer_entry, &list.algorithm, &tbs, &signature, verifier) {
            continue;
        }
        for (subject, entry) in pool.entries.iter().enumerate() {
            if entry.anchor.is_some() || entry.cert.issuer != list.issuer || !pool.issued(subject, issuer) {
                continue;
            }
            let revoked = list.revoked.iter().find(|(serial, _)| *serial == entry.cert.serial);
            let status = revoked.map_or(RevocationStatus::Good, |(_, when)| RevocationStatus::Revoked {
                at: *when,
            });
            if let Some(slot) = answers.get_mut(subject) {
                slot.push(Answer {
                    status,
                    from: list.this_update,
                    until: list.next_update,
                });
            }
        }
    }
}

/// The certificates an OCSP response carries (delegated responders), to build chains with.
pub(crate) fn embedded_certificates(der: &[u8]) -> Vec<&[u8]> {
    read_ocsp(der).map(|r| r.certificates).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::{Evidence, MAX_WORK, Sources};
    use crate::chain::Pool;
    use crate::test_support::hash_flood;
    use crate::verify::SoftwareVerifier;

    /// 64 certificates under one name and 32 responses of 1,024 answers each, none naming the
    /// issuer's key: looked at per certificate, issuer and answer this was 33 million comparisons
    /// and hashes (9 s natively, minutes in WebAssembly, no check ever made). Answers are indexed
    /// and each hash made once, so the work is the answers read plus a few hashes.
    #[test]
    fn the_work_a_flood_of_answers_costs_does_not_grow_with_certificates_times_answers() {
        let (certificates, responses) = hash_flood(32);
        let mut entries = Vec::new();
        for der in &certificates {
            Pool::add(&mut entries, der, None);
        }
        let pool = Pool::link(entries, &SoftwareVerifier);
        let items: Vec<&[u8]> = responses.iter().map(Vec::as_slice).collect();
        let evidence = Evidence::gather(
            &pool,
            Sources {
                caller: &items,
                file: &[],
            },
            Sources { caller: &[], file: &[] },
            &SoftwareVerifier,
        );
        assert!(evidence.work < 100_000, "{} units of work", evidence.work);
        assert!(evidence.work < MAX_WORK && !evidence.incomplete);
    }
}
