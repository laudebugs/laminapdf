//! Building the chain from the signer's certificate to a trust anchor ([ADR 0020] §9) and
//! judging it at a time (RFC 5280 §6, without name or policy constraints: those are reported as
//! unenforced by the certificates' own critical flags, never silently passed).
//!
//! Every issuer link between two certificates of the pool whose names match is checked up front,
//! whatever the answers, so the checks asked of the verifier do not depend on earlier answers
//! (see [`crate::verify`]). An empty anchor list never yields `Trusted`.
//!
//! [ADR 0020]: https://github.com/laudebugs/laminapdf/blob/main/docs/decisions/0020-signatures-and-crypto-backends.md

use crate::report::SignatureTrust;
use crate::scheme;
use crate::verify::{HashAlgorithm, SignatureVerifier, VerifyOutcome, VerifyRequest};
use crate::x509::{Certificate, KU_DIGITAL_SIGNATURE, KU_NON_REPUDIATION};

/// The most certificates a pool holds: past this, the rest are ignored.
pub(crate) const MAX_POOL: usize = 48;
/// The longest chain built, certificates counted from the signer's to the anchor's.
const MAX_DEPTH: usize = 10;
/// The most candidate chains judged for one signer.
const MAX_PATHS: usize = 64;

/// One certificate of the pool and, when the caller trusts it, whose anchor it is.
#[derive(Debug, Clone)]
pub(crate) struct Entry<'a> {
    pub(crate) cert: Certificate<'a>,
    pub(crate) anchor: Option<&'a str>,
}

/// The certificates chains are built from, and which issuer links verified.
pub(crate) struct Pool<'a> {
    pub(crate) entries: Vec<Entry<'a>>,
    /// `links[c]` holds each `i` whose key signed certificate `c`.
    links: Vec<Vec<usize>>,
    /// A link whose algorithm or key could not be checked touched this certificate.
    unchecked: Vec<bool>,
}

impl<'a> Pool<'a> {
    /// Adds `der` to the pool, as an anchor of `source` when given. A certificate already there
    /// is not added twice; adding it as an anchor makes the one there an anchor. `false` for
    /// something that is not a certificate, or when the pool is full.
    pub(crate) fn add(entries: &mut Vec<Entry<'a>>, der: &'a [u8], anchor: Option<&'a str>) -> bool {
        if let Some(found) = entries.iter_mut().find(|e| e.cert.der == der) {
            if found.anchor.is_none() {
                found.anchor = anchor;
            }
            return true;
        }
        if entries.len() >= MAX_POOL {
            return false;
        }
        match Certificate::parse(der) {
            Some(cert) => {
                entries.push(Entry { cert, anchor });
                true
            }
            None => false,
        }
    }

    /// Checks every issuer link between the entries: a certificate's issuer name equal to
    /// another's subject name.
    pub(crate) fn link(entries: Vec<Entry<'a>>, verifier: &dyn SignatureVerifier) -> Self {
        let mut links = vec![Vec::new(); entries.len()];
        let mut unchecked = vec![false; entries.len()];
        for (child, entry) in entries.iter().enumerate() {
            for (parent, issuer) in entries.iter().enumerate() {
                if entry.cert.issuer != issuer.cert.subject {
                    continue;
                }
                match verify_issued(&entry.cert, &issuer.cert, verifier) {
                    VerifyOutcome::Valid => {
                        if let Some(list) = links.get_mut(child) {
                            list.push(parent);
                        }
                    }
                    VerifyOutcome::Invalid => {}
                    VerifyOutcome::Unsupported => {
                        if let Some(flag) = unchecked.get_mut(child) {
                            *flag = true;
                        }
                    }
                }
            }
        }
        Self {
            entries,
            links,
            unchecked,
        }
    }

    /// Whether `issuer`'s key signed `child`, as the links found.
    pub(crate) fn issued(&self, child: usize, issuer: usize) -> bool {
        self.links.get(child).is_some_and(|l| l.contains(&issuer))
    }

    /// Judges the signer `leaf` at time `at`: the chain, in order from the signer, and what to
    /// say of trust.
    pub(crate) fn judge(&self, leaf: usize, at: i64) -> (Vec<usize>, SignatureTrust) {
        let paths = self.paths(leaf);
        let mut expired = false;
        let mut refused: Option<&'static str> = None;
        for path in &paths {
            match self.check(path, at) {
                Ok(()) => {
                    let source = path
                        .last()
                        .and_then(|i| self.entries.get(*i))
                        .and_then(|e| e.anchor)
                        .unwrap_or_default();
                    return (
                        path.clone(),
                        SignatureTrust::Trusted {
                            source: source.to_owned(),
                        },
                    );
                }
                Err(Refusal::Expired) => expired = true,
                Err(Refusal::Rule(reason)) => refused = refused.or(Some(reason)),
            }
        }
        let shown = self.display(leaf);
        if expired {
            return (shown, SignatureTrust::Expired);
        }
        if let Some(reason) = refused {
            return (shown, SignatureTrust::Untrusted(reason));
        }
        let anchors = self.entries.iter().any(|e| e.anchor.is_some());
        let trust = if !anchors {
            SignatureTrust::Untrusted("no trust anchors were given")
        } else if self.unchecked.get(leaf).copied().unwrap_or(false) && shown.len() == 1 {
            SignatureTrust::Unknown("the issuer's signature uses an algorithm that cannot be checked")
        } else if self.entries.get(leaf).is_some_and(|e| e.cert.self_issued()) && shown.len() == 1 {
            SignatureTrust::Untrusted("the certificate is self-signed and is not a trust anchor")
        } else {
            SignatureTrust::Untrusted("no chain leads to a trust anchor")
        };
        (shown, trust)
    }

    /// The certificates to show for an untrusted chain: the signer's, then each issuer whose
    /// signature verified.
    fn display(&self, leaf: usize) -> Vec<usize> {
        let mut out = vec![leaf];
        let mut at = leaf;
        while out.len() < MAX_DEPTH {
            let Some(next) = self
                .links
                .get(at)
                .and_then(|l| l.iter().copied().find(|i| !out.contains(i)))
            else {
                break;
            };
            out.push(next);
            at = next;
        }
        out
    }

    /// Every chain from `leaf` over verified links to an anchor, shortest first, as depth-first
    /// search finds them: bounded in depth and in how many are kept.
    fn paths(&self, leaf: usize) -> Vec<Vec<usize>> {
        let mut found: Vec<Vec<usize>> = Vec::new();
        let mut stack: Vec<Vec<usize>> = vec![vec![leaf]];
        let mut steps = 0usize;
        while let Some(path) = stack.pop() {
            steps += 1;
            if steps > MAX_PATHS * MAX_POOL || found.len() >= MAX_PATHS {
                break;
            }
            let Some(&last) = path.last() else { continue };
            if self.entries.get(last).is_some_and(|e| e.anchor.is_some()) {
                found.push(path);
                continue;
            }
            if path.len() >= MAX_DEPTH {
                continue;
            }
            for next in self.links.get(last).into_iter().flatten().rev() {
                if !path.contains(next) {
                    let mut longer = path.clone();
                    longer.push(*next);
                    stack.push(longer);
                }
            }
        }
        found.sort_by_key(Vec::len);
        found
    }

    /// Whether a chain from the signer to an anchor is acceptable at `at`.
    fn check(&self, path: &[usize], at: i64) -> Result<(), Refusal> {
        let entries: Vec<&Entry<'_>> = path.iter().filter_map(|i| self.entries.get(*i)).collect();
        let (Some(first), Some(last)) = (entries.first(), entries.last()) else {
            return Err(Refusal::Rule("no chain leads to a trust anchor"));
        };
        if let Some(usage) = first.cert.key_usage
            && usage & (KU_DIGITAL_SIGNATURE | KU_NON_REPUDIATION) == 0
        {
            return Err(Refusal::Rule(
                "the signer's certificate may not sign documents (key usage)",
            ));
        }
        for (position, entry) in entries.iter().enumerate() {
            let is_anchor = std::ptr::eq(*entry, *last);
            if entry.cert.unknown_critical && !is_anchor {
                return Err(Refusal::Rule(
                    "a certificate on the chain has a critical extension that is not understood",
                ));
            }
            if position > 0 && !is_anchor {
                if !entry.cert.may_issue() {
                    return Err(Refusal::Rule("a certificate on the chain may not issue certificates"));
                }
                if let Some((_, Some(limit))) = entry.cert.basic_constraints
                    && u64::try_from(position.saturating_sub(1)).unwrap_or(u64::MAX) > limit
                {
                    return Err(Refusal::Rule(
                        "the chain is longer than a certificate's path length allows",
                    ));
                }
            }
        }
        // Anchors are trusted as given (RFC 5280 §6.1.1): their own validity period is not
        // judged, the certificates below them are.
        let below = entries.len().saturating_sub(1);
        if entries.iter().take(below).any(|e| !e.cert.valid_at(at)) || (below == 0 && !first.cert.valid_at(at)) {
            return Err(Refusal::Expired);
        }
        Ok(())
    }
}

/// Why a chain is not accepted.
enum Refusal {
    /// A certificate on it was not valid at the time.
    Expired,
    Rule(&'static str),
}

/// Whether `issuer`'s key signed `child`'s `TBSCertificate`.
fn verify_issued(child: &Certificate<'_>, issuer: &Certificate<'_>, verifier: &dyn SignatureVerifier) -> VerifyOutcome {
    let Ok((scheme, digest)) = scheme::scheme(&child.signature_algorithm, HashAlgorithm::Sha256) else {
        return VerifyOutcome::Unsupported;
    };
    if scheme::key_fits(issuer.key, scheme).is_err() {
        return VerifyOutcome::Unsupported;
    }
    verifier.verify(&VerifyRequest {
        scheme,
        digest,
        spki: issuer.spki.to_vec(),
        message: child.tbs.to_vec(),
        signature: child.signature.to_vec(),
    })
}

#[cfg(test)]
mod tests {
    #![expect(clippy::unwrap_used, reason = "tests: a panic is a test failure")]
    use super::*;
    use crate::report::SignatureTrust;
    use crate::test_support::p256_identity;
    use crate::verify::SoftwareVerifier;

    fn pool<'a>(certs: &'a [Vec<u8>], anchor: Option<&'a str>) -> Pool<'a> {
        let mut entries = Vec::new();
        Pool::add(&mut entries, &certs[0], None);
        Pool::add(&mut entries, &certs[1], anchor);
        Pool::link(entries, &SoftwareVerifier)
    }

    #[test]
    fn a_chain_to_an_anchor_is_trusted_with_its_source() {
        let id = p256_identity();
        let pool = pool(&id.certificates, Some("the test"));
        let (path, trust) = pool.judge(0, 1_800_000_000);
        assert_eq!(path, [0, 1]);
        assert_eq!(
            trust,
            SignatureTrust::Trusted {
                source: "the test".into()
            }
        );
    }

    #[test]
    fn no_anchor_is_never_trusted() {
        let id = p256_identity();
        let pool = pool(&id.certificates, None);
        let (path, trust) = pool.judge(0, 1_800_000_000);
        assert_eq!(path, [0, 1], "the chain is still shown");
        assert_eq!(trust, SignatureTrust::Untrusted("no trust anchors were given"));
    }

    #[test]
    fn a_certificate_not_yet_valid_or_past_its_end_is_expired() {
        let id = p256_identity();
        let pool = pool(&id.certificates, Some("the test"));
        assert_eq!(pool.judge(0, 1_500_000_000).1, SignatureTrust::Expired);
        assert_eq!(pool.judge(0, 4_000_000_000).1, SignatureTrust::Expired);
    }

    #[test]
    fn an_anchor_that_is_another_ca_does_not_vouch() {
        let (a, b) = (p256_identity(), p256_identity());
        let mut entries = Vec::new();
        Pool::add(&mut entries, &a.certificates[0], None);
        Pool::add(&mut entries, &b.certificates[1], Some("other"));
        let pool = Pool::link(entries, &SoftwareVerifier);
        // Same names, other keys: the issuer link fails its signature.
        let (_, trust) = pool.judge(0, 1_800_000_000);
        assert!(matches!(trust, SignatureTrust::Untrusted(_)));
    }

    #[test]
    fn the_signer_as_its_own_anchor_is_trusted() {
        let id = p256_identity();
        let mut entries = Vec::new();
        Pool::add(&mut entries, &id.certificates[0], Some("pinned"));
        let pool = Pool::link(entries, &SoftwareVerifier);
        assert_eq!(
            pool.judge(0, 1_800_000_000).1,
            SignatureTrust::Trusted {
                source: "pinned".into()
            }
        );
    }
}
