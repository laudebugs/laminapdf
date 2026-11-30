//! OCSP responses (RFC 6960) and CRLs (RFC 5280 §5) read as evidence about the certificates of a
//! chain. Nothing is fetched: the edge supplies the DER ([`RevocationData`](crate::RevocationData)),
//! or the file's `/DSS` holds it. Evidence counts only when its signature verifies under the
//! issuer's key (or a responder certificate the issuer signed for OCSP), so a forged "good" is
//! worth nothing; and the checks asked of the verifier cover every pair of certificates whose
//! names fit, not just the ones a chain ends up using (see [`crate::verify`]).

use crate::asn1::{Element, bit_string, children, parts, read, time, unsigned_integer, whole};
use std::cell::{Cell, RefCell};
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
/// `issuingDistributionPoint`: what a CRL covers (RFC 5280 §5.2.5), critical by rule.
const ISSUING_DISTRIBUTION_POINT: &[u8] = &[0x55, 0x1d, 0x1c];
/// `deltaCRLIndicator`: a delta lists changes only, and is not complete evidence.
const DELTA_CRL_INDICATOR: &[u8] = &[0x55, 0x1d, 0x1b];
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

/// What a CRL covers, from its `issuingDistributionPoint`.
#[derive(Debug, Default)]
struct Scope {
    only_user_certificates: bool,
    only_ca_certificates: bool,
    /// The distribution point's URLs, when it names some: the CRL covers the certificates that
    /// list one of them.
    names: Option<Vec<String>>,
}

impl Scope {
    /// Whether the list's silence about `cert` means it is not revoked.
    fn covers(&self, cert: &Certificate<'_>) -> bool {
        let ca = matches!(cert.basic_constraints, Some((true, _)));
        let kind_covered = if ca {
            !self.only_user_certificates
        } else {
            !self.only_ca_certificates
        };
        kind_covered
            && self
                .names
                .as_ref()
                .is_none_or(|names| cert.crl_urls.iter().any(|u| names.contains(u)))
    }
}

/// A CRL whose structure was read, but not its list of revoked certificates: that is walked once,
/// entry by entry, and only for the serial numbers wanted.
#[derive(Debug)]
struct Crl<'a> {
    tbs: &'a [u8],
    algorithm: AlgorithmId<'a>,
    signature: &'a [u8],
    issuer: &'a [u8],
    this_update: i64,
    next_update: Option<i64>,
    /// The content of `revokedCertificates`: the entries, undecoded.
    revoked: &'a [u8],
    /// An extension this reader cannot honour (a critical one it does not know, a delta, a scope
    /// it does not process): the list is not used.
    unusable: bool,
    scope: Scope,
}

/// Reads a CRL's header and extensions, skipping the revoked list by its length, so no work
/// grows with the list's size: an item with an extension it cannot honour is found before any entry
/// is looked at.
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
    let mut revoked: &[u8] = &[];
    let mut unusable = false;
    let mut scope = Scope::default();
    for field in fields {
        match field.tag {
            0x30 => revoked = field.content,
            0xa0 => {
                for extension in parts(&whole(field.content, false)?, 0x30)? {
                    let items = parts(&extension, 0x30)?;
                    let critical = items.get(1).is_some_and(|e| e.tag == 0x01 && e.content != [0]);
                    let id = items.first()?.content;
                    if id == ISSUING_DISTRIBUTION_POINT {
                        let body = whole(items.last()?.content, false)?;
                        match read_scope(&body) {
                            Some(read) => scope = read,
                            None => unusable = true,
                        }
                    } else if id == DELTA_CRL_INDICATOR || (critical && id != CRL_NUMBER && id != AUTHORITY_KEY_ID) {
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
        scope,
    })
}

/// `IssuingDistributionPoint` (RFC 5280 §5.2.5). `None` for one that limits the list to reasons, to
/// attribute certificates or to an indirect issuer: those lists are not used.
fn read_scope(body: &Element<'_>) -> Option<Scope> {
    let mut scope = Scope::default();
    for field in parts(body, 0x30)? {
        let flag = field.content != [0];
        match field.tag {
            0xa0 => {
                // distributionPoint: fullName [0] GeneralNames; a relative name is not understood.
                let names = whole(field.content, false).filter(|n| n.tag == 0xa0)?;
                scope.names = Some(
                    children(names.content)?
                        .iter()
                        .filter(|g| g.tag == 0x86)
                        .map(|g| String::from_utf8_lossy(g.content).into_owned())
                        .collect(),
                );
            }
            0x81 => scope.only_user_certificates = flag,
            0x82 => scope.only_ca_certificates = flag,
            0x83 | 0x85 => return None,
            0x84 if flag => return None,
            _ => {}
        }
    }
    Some(scope)
}

/// A CRL this reader may use: readable, and with no critical extension it does not know.
fn read_usable_crl(der: &[u8]) -> Option<Crl<'_>> {
    read_crl(der).filter(|list| !list.unusable)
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
/// The most bytes of revocation items read from the caller, and from the file, each: an item that
/// would pass it is left out and the reports say so.
const MAX_SOURCE_BYTES: usize = 16 << 20;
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

/// What looking at a list of items found wrong with it.
#[derive(Debug, Default)]
struct Flags {
    /// Usable items were left out, or the scan limit was reached.
    dropped: bool,
    /// Items that are no OCSP response or CRL this reader accepts.
    unreadable: bool,
}

/// The usable items of `list` in order, at most [`MAX_ITEMS`] of them and within `bytes` in all
/// (an item past it is left out); items that fail to parse take no room but are counted in
/// `flags`. Only the headers of CRLs are read here, so the cost is the bytes looked at.
fn usable<'a, T>(list: &[&'a [u8]], parse: fn(&'a [u8]) -> Option<T>, flags: &mut Flags, bytes: &mut usize) -> Vec<T> {
    let mut out = Vec::new();
    let items = distinct(list);
    if items.len() > MAX_SCAN {
        flags.dropped = true;
    }
    for item in items.into_iter().take(MAX_SCAN) {
        if item.len() > *bytes {
            flags.dropped = true;
            continue;
        }
        *bytes -= item.len();
        let Some(parsed) = parse(item) else {
            flags.unreadable = true;
            continue;
        };
        if out.len() >= MAX_ITEMS {
            flags.dropped = true;
            break;
        }
        out.push(parsed);
    }
    out
}

/// A running count of the work revocation data costs, in the units of [`MAX_WORK`].
#[derive(Debug)]
struct Work {
    spent: Cell<usize>,
    limit: usize,
    /// Something in the data could not be walked: what was read is not all there is.
    broken: Cell<bool>,
    /// Entries of revoked lists walked: a count for tests, which no decision reads.
    scanned: Cell<usize>,
}

impl Work {
    const fn new(limit: usize) -> Self {
        Self {
            spent: Cell::new(0),
            limit,
            broken: Cell::new(false),
            scanned: Cell::new(0),
        }
    }

    fn add(&self, units: usize) {
        self.spent.set(self.spent.get().saturating_add(units));
    }

    fn spent(&self) -> bool {
        self.spent.get() > self.limit
    }
}

/// A hash algorithm's name with what was hashed.
type NameKey = (&'static str, Vec<u8>);

/// Hashes of what the pool's certificates hold, made once per validation and charged to the work
/// of whoever asks first: an issuer's name and key under each algorithm.
#[derive(Debug, Default)]
struct Hashes {
    names: RefCell<BTreeMap<NameKey, Vec<u8>>>,
    keys: RefCell<BTreeMap<(&'static str, usize), Vec<u8>>>,
}

impl Hashes {
    fn name(&self, algorithm: HashAlgorithm, name: &[u8], work: &Work) -> Vec<u8> {
        let mut names = self.names.borrow_mut();
        names
            .entry((algorithm.name(), name.to_vec()))
            .or_insert_with(|| {
                work.add(1 + name.len() / 64);
                algorithm.digest(&[name])
            })
            .clone()
    }

    fn key(&self, algorithm: HashAlgorithm, entry: usize, key: &[u8], work: &Work) -> Vec<u8> {
        let mut keys = self.keys.borrow_mut();
        keys.entry((algorithm.name(), entry))
            .or_insert_with(|| {
                work.add(1 + key.len() / 64);
                algorithm.digest(&[key])
            })
            .clone()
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
    /// Entries of CRLs walked.
    #[cfg_attr(not(test), expect(dead_code, reason = "read by the tests that bound the walking"))]
    pub(crate) scanned: usize,
    /// Usable items were left out, or a work budget ran out: some data was not read. Partial
    /// evidence never clears a certificate: only a revocation counts then.
    pub(crate) incomplete: bool,
    /// Data was left out, or a limit or a malformed list stopped the reading (not merely items that
    /// are no revocation data).
    pub(crate) limited: bool,
    /// Some item is not an OCSP response or CRL this reader accepts.
    pub(crate) unreadable: bool,
}

impl Evidence {
    /// Checks every OCSP response and CRL against every pool certificate whose issuer name fits.
    /// The caller's data is read first, all of it, with a work budget of its own: a file's cannot
    /// use up what the caller's needs.
    pub(crate) fn gather(
        pool: &Pool<'_>,
        ocsp: Sources<'_>,
        crls: Sources<'_>,
        verifier: &dyn SignatureVerifier,
    ) -> Self {
        Self::gather_within(pool, ocsp, crls, verifier, MAX_WORK)
    }

    /// [`Evidence::gather`] with `budget` units of work for the caller's data and as many for the file's.
    fn gather_within(
        pool: &Pool<'_>,
        ocsp: Sources<'_>,
        crls: Sources<'_>,
        verifier: &dyn SignatureVerifier,
        budget: usize,
    ) -> Self {
        let mut answers = vec![Vec::new(); pool.entries.len()];
        let mut flags = Flags::default();
        let hashes = Hashes::default();
        let (caller, file) = (Work::new(budget), Work::new(budget));
        for (ocsp_items, crl_items, work) in [(ocsp.caller, crls.caller, &caller), (ocsp.file, crls.file, &file)] {
            let mut bytes = MAX_SOURCE_BYTES;
            let responses = usable(ocsp_items, read_ocsp, &mut flags, &mut bytes);
            let lists = usable(crl_items, read_usable_crl, &mut flags, &mut bytes);
            for response in &responses {
                if work.spent() {
                    break;
                }
                check_ocsp(pool, response, &mut answers, (work, &hashes), verifier);
            }
            for list in &lists {
                if work.spent() {
                    break;
                }
                check_crl(pool, list, &mut answers, work, verifier);
            }
        }
        Self {
            answers,
            // Anything left out, unread or unusable means the data is not all there is.
            limited: flags.dropped || caller.spent() || file.spent() || caller.broken.get() || file.broken.get(),
            incomplete: flags.dropped
                || flags.unreadable
                || caller.spent()
                || file.spent()
                || caller.broken.get()
                || file.broken.get(),
            unreadable: flags.unreadable,
            work: caller.spent.get() + file.spent.get(),
            scanned: caller.scanned.get() + file.scanned.get(),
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
                RevocationStatus::Revoked { .. } | RevocationStatus::Good if !self.incomplete => {
                    status = RevocationStatus::Good;
                }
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
    (work, hashes): (&Work, &Hashes),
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
                let name_hash = hashes.name(algorithm, entry.cert.issuer, work);
                let key_hash = hashes.key(algorithm, issuer, key, work);
                if let Some(single) = index.get(&(entry.cert.serial, algorithm.name(), &name_hash[..], &key_hash[..])) {
                    found = Some(single);
                    break;
                }
            }
            let Some(single) = found else { continue };
            let signed = *vouched.entry(issuer).or_insert_with(|| {
                // Every candidate responder is checked whatever the earlier answers, so the
                // checks asked depend on the data only (see `crate::verify`).
                let candidates = responders(pool, response, issuer, (work, hashes));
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
fn responders(pool: &Pool<'_>, response: &Ocsp<'_>, issuer: usize, (work, hashes): (&Work, &Hashes)) -> Vec<usize> {
    let Some(issuer_name) = pool.entries.get(issuer).map(|e| e.cert.subject) else {
        return Vec::new();
    };
    let mut out = vec![issuer];
    for (at, entry) in pool.entries.iter().enumerate() {
        if at == issuer || entry.cert.issuer != issuer_name {
            continue;
        }
        let by_name = response.responder_name == Some(entry.cert.subject);
        // Each key is hashed once per validation and the hashing is charged to the work.
        let by_key = response.responder_key_hash.is_some_and(|hash| {
            key_bytes(&entry.cert).is_some_and(|k| hashes.key(HashAlgorithm::Sha1, at, k, work) == hash)
        });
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

fn check_crl(
    pool: &Pool<'_>,
    list: &Crl<'_>,
    answers: &mut [Vec<Answer>],
    work: &Work,
    verifier: &dyn SignatureVerifier,
) {
    let (tbs, signature): (Arc<[u8]>, Arc<[u8]>) = (Arc::from(list.tbs), Arc::from(list.signature));
    // What reading the list costs is charged before any signature is checked, from its size alone
    // (an entry takes at least 20 bytes): the answers must not decide how much work is left, or
    // the checks asked would depend on them (see `crate::verify`). A list the budget cannot cover
    // is not walked, and clears nothing.
    work.add(1 + list.tbs.len() / 64 + list.revoked.len() / 16);
    let walkable = !work.spent();
    for &issuer in pool.with_subject(list.issuer) {
        let Some(issuer_entry) = pool.entries.get(issuer) else {
            continue;
        };
        if issuer_entry.cert.key_usage.is_some_and(|u| u & KU_CRL_SIGN == 0) {
            continue;
        }
        // The signature is checked before a single entry is looked at: a list nobody signed costs
        // nothing more.
        if !verify_with(issuer_entry, &list.algorithm, &tbs, &signature, verifier) {
            continue;
        }
        let subjects: Vec<usize> = pool
            .entries
            .iter()
            .enumerate()
            .filter(|(at, e)| e.anchor.is_none() && e.cert.issuer == list.issuer && pool.issued(*at, issuer))
            .map(|(at, _)| at)
            .collect();
        if subjects.is_empty() {
            continue;
        }
        let wanted: Vec<&[u8]> = subjects
            .iter()
            .filter_map(|at| pool.entries.get(*at).map(|e| e.cert.serial))
            .collect();
        let (found, complete) = if walkable {
            scan_revoked(list.revoked, &wanted, work)
        } else {
            (BTreeMap::new(), false)
        };
        for subject in subjects {
            let Some(entry) = pool.entries.get(subject) else {
                continue;
            };
            // A listed serial counts whatever the list's scope; silence counts as "not revoked"
            // only when the whole list was read and its scope covers the certificate.
            let status = match found.get(entry.cert.serial) {
                Some(when) => RevocationStatus::Revoked { at: *when },
                None if complete && list.scope.covers(&entry.cert) => RevocationStatus::Good,
                None => continue,
            };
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

/// Walks the entries of a revoked list once (its cost was charged beforehand) and returns when each of the
/// `wanted` serial numbers was revoked (the first entry of a serial wins), and whether the whole
/// list was read: not when an entry is malformed. Nothing is kept of the
/// entries that are not wanted.
fn scan_revoked<'a>(entries: &[u8], wanted: &[&'a [u8]], work: &Work) -> (BTreeMap<&'a [u8], Option<i64>>, bool) {
    let mut found: BTreeMap<&[u8], Option<i64>> = BTreeMap::new();
    let mut rest = entries;
    while !rest.is_empty() {
        work.scanned.set(work.scanned.get() + 1);
        let Some((entry, tail)) = read(rest) else {
            work.broken.set(true);
            return (found, false);
        };
        let Some((serial, after)) = read(entry.content).filter(|(e, _)| entry.tag == 0x30 && e.tag == 0x02) else {
            work.broken.set(true);
            return (found, false);
        };
        if let Some(wanted) = unsigned_integer(&serial).and_then(|n| wanted.iter().find(|w| **w == n)) {
            found
                .entry(wanted)
                .or_insert_with(|| read(after).and_then(|(when, _)| time(&when)));
        }
        rest = tail;
    }
    (found, true)
}

/// The certificates an OCSP response carries (delegated responders), to build chains with.
pub(crate) fn embedded_certificates(der: &[u8]) -> Vec<&[u8]> {
    read_ocsp(der).map(|r| r.certificates).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::{Evidence, MAX_WORK, Sources};
    use crate::chain::Pool;
    use crate::test_support::{hash_flood, responder_flood};
    use crate::verify::SoftwareVerifier;

    /// 62 certificates with 64 KB keys under one name, and 32 responses that name their responder by
    /// key hash and answer for 16 of the keys: each key used to be hashed again for every issuer of
    /// every response, a gigabyte of SHA-1 the budget never saw. Each is hashed once and charged.
    #[test]
    fn hashing_the_pools_keys_is_charged_and_done_once() {
        let (certificates, responses) = responder_flood(32, 62, 60_000);
        let mut entries = Vec::new();
        for der in &certificates {
            Pool::add(&mut entries, der, None);
        }
        assert_eq!(entries.len(), 62);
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
        assert!(evidence.work > 30_000, "charged: {} units", evidence.work);
        assert!(evidence.work < 250_000, "once: {} units", evidence.work);
    }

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

#[cfg(test)]
mod budget_tests {
    use super::{Evidence, Sources};
    use crate::chain::Pool;
    use crate::report::RevocationStatus;
    use crate::test_support::{LEAF_SERIAL, OcspAnswer, crl, ocsp_response, p256_identity, work_flood};
    use crate::verify::SoftwareVerifier;

    const AT: i64 = 1_796_083_200;

    /// The caller's CRL revokes the signer; the file holds a flood that spends a small budget at
    /// once, and a "good" for the signer beside it. The file's data cannot use up the caller's
    /// budget, and once any data was left unread nothing is cleared: only the revocation counts.
    #[test]
    fn a_files_flood_neither_starves_the_callers_data_nor_lets_partial_evidence_clear_a_certificate() {
        let id = p256_identity();
        let (flood_certificates, mut responses) = work_flood(32, 8, 2_000);
        responses.insert(
            0,
            ocsp_response(&id, OcspAnswer::Good, "261120000000Z", "270101000000Z"),
        );
        let revoking = crl(&id, &[LEAF_SERIAL], "261125000000Z", "261120000000Z", "270101000000Z");
        let mut entries = Vec::new();
        for der in id.certificates.iter().chain(&flood_certificates) {
            Pool::add(&mut entries, der, None);
        }
        let pool = Pool::link(entries, &SoftwareVerifier);
        let leaf = 0;
        let file: Vec<&[u8]> = responses.iter().map(Vec::as_slice).collect();
        let caller_crls = [revoking.as_slice()];
        let run = |caller: &[&[u8]], budget: usize| {
            Evidence::gather_within(
                &pool,
                Sources {
                    caller: &[],
                    file: &file,
                },
                Sources { caller, file: &[] },
                &SoftwareVerifier,
                budget,
            )
        };
        // A budget the file's flood spends at once: the caller's CRL is still read, and revokes.
        let starved = run(&caller_crls, 5_000);
        assert!(starved.incomplete);
        assert!(matches!(starved.status(leaf, AT), RevocationStatus::Revoked { .. }));
        // Without the caller's CRL the flood's budget is spent before the planted "good" is read,
        // and a good read after data was left out would not count.
        let partial = run(&[], 5_000);
        assert!(partial.incomplete);
        assert_eq!(partial.status(leaf, AT), RevocationStatus::NotChecked);
        // Nothing left out, the "good" alone: believed.
        let planted = [responses.first().map_or(&[][..], Vec::as_slice)];
        let alone = Evidence::gather_within(
            &pool,
            Sources {
                caller: &[],
                file: &planted,
            },
            Sources { caller: &[], file: &[] },
            &SoftwareVerifier,
            super::MAX_WORK,
        );
        assert!(!alone.incomplete);
        assert_eq!(alone.status(leaf, AT), RevocationStatus::Good);
    }
}

#[cfg(test)]
mod crl_tests {
    use super::{Evidence, Sources};
    use crate::chain::Pool;
    use crate::report::RevocationStatus;
    use crate::test_support::{DistributionPoint, LeafAt, big_crl, p256_identity};
    use crate::verify::SoftwareVerifier;

    const AT: i64 = 1_796_083_200;

    fn run(crls: &[Vec<u8>], file: &[Vec<u8>], budget: usize) -> (Evidence, crate::test_support::TestIdentity) {
        let id = p256_identity();
        let mut entries = Vec::new();
        for der in &id.certificates {
            Pool::add(&mut entries, der, None);
        }
        let pool = Pool::link(entries, &SoftwareVerifier);
        let caller: Vec<&[u8]> = crls.iter().map(Vec::as_slice).collect();
        let file: Vec<&[u8]> = file.iter().map(Vec::as_slice).collect();
        let none = Sources { caller: &[], file: &[] };
        let evidence = Evidence::gather_within(
            &pool,
            none,
            Sources {
                caller: &caller,
                file: &file,
            },
            &SoftwareVerifier,
            budget,
        );
        (evidence, id)
    }

    /// The crate's identity is made in `run`; its CRLs must be the same CA's, so these build them
    /// from the identity `run` returns and give them back to a second run.
    fn with_identity(make: impl Fn(&crate::test_support::TestIdentity) -> Vec<Vec<u8>>, budget: usize) -> Evidence {
        let id = p256_identity();
        let mut entries = Vec::new();
        for der in &id.certificates {
            Pool::add(&mut entries, der, None);
        }
        let pool = Pool::link(entries, &SoftwareVerifier);
        let crls = make(&id);
        let caller: Vec<&[u8]> = crls.iter().map(Vec::as_slice).collect();
        Evidence::gather_within(
            &pool,
            Sources { caller: &[], file: &[] },
            Sources {
                caller: &caller,
                file: &[],
            },
            &SoftwareVerifier,
            budget,
        )
    }

    #[test]
    fn a_critical_distribution_point_is_honoured_and_only_a_list_that_covers_a_certificate_clears_it() {
        let scope = |only_user, only_ca| {
            Some(DistributionPoint {
                only_user,
                only_ca,
                ber_true: false,
            })
        };
        // Revoked is revoked, whatever the list's scope.
        let revoked = with_identity(
            |id| vec![big_crl(id, 10, LeafAt::Last, true, scope(true, false))],
            super::MAX_WORK,
        );
        assert!(matches!(revoked.status(0, AT), RevocationStatus::Revoked { .. }));
        let revoked = with_identity(
            |id| vec![big_crl(id, 10, LeafAt::Last, true, scope(false, true))],
            super::MAX_WORK,
        );
        assert!(matches!(revoked.status(0, AT), RevocationStatus::Revoked { .. }));
        // Silence clears the end entity only when the list covers end entities.
        let covers = with_identity(
            |id| vec![big_crl(id, 10, LeafAt::Nowhere, true, scope(true, false))],
            super::MAX_WORK,
        );
        assert_eq!(covers.status(0, AT), RevocationStatus::Good);
        let other = with_identity(
            |id| vec![big_crl(id, 10, LeafAt::Nowhere, true, scope(false, true))],
            super::MAX_WORK,
        );
        assert_eq!(other.status(0, AT), RevocationStatus::NotChecked);
        let whole = with_identity(|id| vec![big_crl(id, 10, LeafAt::Nowhere, true, None)], super::MAX_WORK);
        assert_eq!(whole.status(0, AT), RevocationStatus::Good);
        // TRUE written the BER way, `01`, is still true: a list for CAs does not clear an end entity.
        let ber = Some(DistributionPoint {
            only_user: false,
            only_ca: true,
            ber_true: true,
        });
        let ber_list = with_identity(|id| vec![big_crl(id, 10, LeafAt::Nowhere, true, ber)], super::MAX_WORK);
        assert_eq!(ber_list.status(0, AT), RevocationStatus::NotChecked);
    }

    /// A CA's list the budget cannot cover is not walked, wherever it lists the signer: its cost
    /// is charged before any signature is checked, so what the answers are cannot decide it. It
    /// clears nothing. Within the budget the whole list is read and its silence counts.
    #[test]
    fn a_list_longer_than_the_budget_is_not_walked_and_clears_nothing() {
        for leaf in [LeafAt::Last, LeafAt::First] {
            let long = with_identity(|id| vec![big_crl(id, 40_000, leaf, true, None)], 15_000);
            assert!(long.incomplete);
            assert_eq!(long.status(0, AT), RevocationStatus::NotChecked);
            assert_eq!(long.scanned, 0);
        }
        let first = with_identity(
            |id| vec![big_crl(id, 2_000, LeafAt::First, true, None)],
            super::MAX_WORK,
        );
        assert!(matches!(first.status(0, AT), RevocationStatus::Revoked { .. }));
        let none = with_identity(
            |id| vec![big_crl(id, 2_000, LeafAt::Nowhere, true, None)],
            super::MAX_WORK,
        );
        assert!(!none.incomplete);
        assert_eq!(none.status(0, AT), RevocationStatus::Good);
    }

    /// Lists nobody signed, millions of entries in all: the signature fails before an entry is
    /// looked at, so they cost the digest of their header (1 unit per 64 bytes), and what does not fit the byte limit is
    /// left out unread.
    #[test]
    fn lists_nobody_signed_are_not_walked_and_what_passes_the_byte_limit_is_left_out() {
        let eight = with_identity(
            |id| {
                (0..8)
                    .map(|_| big_crl(id, 200_000, LeafAt::Last, false, None))
                    .collect()
            },
            super::MAX_WORK,
        );
        assert_eq!(eight.scanned, 0, "nobody signed them, so no entry was looked at");
        assert_eq!(eight.status(0, AT), RevocationStatus::NotChecked);
        // Each is 1.6 MB: eleven fit in 16 MiB, the rest are left out.
        let many = with_identity(
            |id| {
                let mut one = big_crl(id, 200_000, LeafAt::Last, false, None);
                (0..16)
                    .map(|n: u8| {
                        // Distinct items: a different update time changes a byte of each.
                        let at = one.windows(13).position(|w| w == b"261120000000Z").unwrap_or(0);
                        one[at + 5] = b'0' + n % 10;
                        one[at + 4] = b'0' + n / 10;
                        one.clone()
                    })
                    .collect()
            },
            super::MAX_WORK,
        );
        assert!(many.incomplete, "items past the byte limit are said to be left out");
        assert_eq!(many.scanned, 0);
        let _ = run;
    }
}

#[cfg(test)]
mod request_tests {
    use std::cell::RefCell;

    use super::{Evidence, Sources};
    use crate::chain::Pool;
    use crate::test_support::{
        DistributionPoint, LeafAt, OcspAnswer, TestIdentity, big_crl, crl, delegated_ocsp_response, ocsp_response,
        p256_identity, work_flood,
    };
    use crate::verify::{SignatureVerifier, SoftwareVerifier, VerifyOutcome, VerifyRequest};

    /// How a test verifier answers, given the check's position and the check.
    type Policy<'a> = &'a dyn Fn(usize, &VerifyRequest) -> VerifyOutcome;

    /// Answers by `policy` on the call's position and keeps what was asked.
    struct Asked<'a>(
        RefCell<Vec<[u8; 32]>>,
        &'a dyn Fn(usize, &VerifyRequest) -> VerifyOutcome,
    );

    impl SignatureVerifier for Asked<'_> {
        fn verify(&self, request: &VerifyRequest) -> VerifyOutcome {
            let at = self.0.borrow().len();
            self.0.borrow_mut().push(request.fingerprint());
            (self.1)(at, request)
        }
    }

    /// The checks asked, in order, under each way a verifier can answer: all valid (the browser's
    /// first run), the truth, all invalid, and valid and invalid by turns.
    fn asked(pool: &Pool<'_>, ocsp: &[&[u8]], crls: &[&[u8]], budget: usize) -> Vec<Vec<[u8; 32]>> {
        let policies: [Policy<'_>; 4] = [
            &|_, _| VerifyOutcome::Valid,
            &|_, r| SoftwareVerifier.verify(r),
            &|_, _| VerifyOutcome::Invalid,
            &|at, _| {
                if at % 2 == 0 {
                    VerifyOutcome::Valid
                } else {
                    VerifyOutcome::Invalid
                }
            },
        ];
        policies
            .iter()
            .map(|policy| {
                let verifier = Asked(RefCell::default(), *policy);
                let _ = Evidence::gather_within(
                    pool,
                    Sources {
                        caller: ocsp,
                        file: &[],
                    },
                    Sources {
                        caller: crls,
                        file: &[],
                    },
                    &verifier,
                    budget,
                );
                verifier.0.into_inner()
            })
            .collect()
    }

    fn pool_of(id: &TestIdentity, more: &[Vec<u8>]) -> Pool<'static> {
        // The certificates outlive the pool by being leaked: this is a test.
        let all: &'static [Vec<u8>] = Box::leak([id.certificates.clone(), more.to_vec()].concat().into_boxed_slice());
        let mut entries = Vec::new();
        for der in all {
            Pool::add(&mut entries, der, None);
        }
        Pool::link(entries, &SoftwareVerifier)
    }

    fn same_everywhere(lists: &[Vec<[u8; 32]>]) {
        assert!(!lists[0].is_empty(), "the case asks for no checks at all");
        for other in &lists[1..] {
            assert_eq!(&lists[0], other);
        }
    }

    /// A forged list (the right issuer, nobody's signature) used to be walked by the recording run,
    /// which believes every signature, and not by the replay, which does not: the first run spent the
    /// budget and never asked for the checks of what came after, the second asked for them, and the
    /// browser refused the reports. What decides the checks asked is the data and the budget, charged
    /// before any signature is looked at.
    #[test]
    fn the_checks_asked_do_not_depend_on_how_they_are_answered() {
        let id = p256_identity();
        let other = p256_identity();
        let genuine = crl(&id, &[2], "261125000000Z", "261120000000Z", "270101000000Z");
        let forged = big_crl(&id, 40_000, LeafAt::Last, false, None);
        let forged_ocsp = ocsp_response(&other, OcspAnswer::Good, "261120000000Z", "270101000000Z");
        let delegated = delegated_ocsp_response(&id, OcspAnswer::Good, "261120000000Z", "270101000000Z");
        let partial = big_crl(
            &id,
            10,
            LeafAt::Nowhere,
            true,
            Some(DistributionPoint {
                only_user: false,
                only_ca: true,
                ber_true: true,
            }),
        );
        let (flood_certs, flood) = work_flood(8, 8, 2_000);
        let pool = pool_of(&id, &flood_certs);
        let flood: Vec<&[u8]> = flood.iter().map(Vec::as_slice).collect();

        // A forged long list, then a genuine one, under the budget that the forged one spends.
        let crls = [forged.as_slice(), genuine.as_slice()];
        for budget in [15_000, 150_000, super::MAX_WORK] {
            same_everywhere(&asked(&pool, &[], &crls, budget));
        }
        // Forged and delegated responses, a flood, and a list of partial scope, with each budget.
        let ocsp = [forged_ocsp.as_slice(), delegated.as_slice()];
        let mixed: Vec<&[u8]> = ocsp.iter().copied().chain(flood.iter().copied()).collect();
        for budget in [3_000, 30_000, super::MAX_WORK] {
            same_everywhere(&asked(&pool, &mixed, &[partial.as_slice(), genuine.as_slice()], budget));
        }
    }
}
