//! An X.509 certificate read for validation (RFC 5280): the fields chain building and the
//! certificate viewer need, from a bounded DER reader. Nothing here panics or recurses: each
//! function descends a fixed number of levels, and a certificate that doesn't parse is `None`.

use crate::asn1::{self, Element, bit_string, children, parts, read, small_integer, time, unsigned_integer};

const BASIC_CONSTRAINTS: &[u8] = &[0x55, 0x1d, 0x13];
const KEY_USAGE: &[u8] = &[0x55, 0x1d, 0x0f];
const EXT_KEY_USAGE: &[u8] = &[0x55, 0x1d, 0x25];
const SUBJECT_KEY_ID: &[u8] = &[0x55, 0x1d, 0x0e];
const AUTHORITY_KEY_ID: &[u8] = &[0x55, 0x1d, 0x23];
const CRL_DISTRIBUTION_POINTS: &[u8] = &[0x55, 0x1d, 0x1f];
const AUTHORITY_INFO_ACCESS: &[u8] = &[0x2b, 0x06, 0x01, 0x05, 0x05, 0x07, 0x01, 0x01];
const ACCESS_OCSP: &[u8] = &[0x2b, 0x06, 0x01, 0x05, 0x05, 0x07, 0x30, 0x01];
/// The extensions this reader understands: a critical one outside them, `nameConstraints`,
/// `certificatePolicies`, `policyConstraints` and `inhibitAnyPolicy` among them, which it does not
/// process, makes a certificate unfit to chain through (RFC 5280 §4.2, §6.1.4).
const KNOWN_EXTENSIONS: [&[u8]; 7] = [
    BASIC_CONSTRAINTS,
    KEY_USAGE,
    EXT_KEY_USAGE,
    SUBJECT_KEY_ID,
    AUTHORITY_KEY_ID,
    CRL_DISTRIBUTION_POINTS,
    AUTHORITY_INFO_ACCESS,
];
/// `subjectAltName`: only matters to name matching, which a signature validator does not do.
const SUBJECT_ALT_NAME: &[u8] = &[0x55, 0x1d, 0x11];

/// The kind of public key in a certificate or a `SubjectPublicKeyInfo`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum KeyKind {
    /// RSA, with the modulus length in bits.
    Rsa(usize),
    EcP256,
    EcP384,
    Ed25519,
    /// Any other key: no verifier here can use it.
    Other,
}

/// An algorithm identifier: the OID's content octets, and the parameters element if any.
#[derive(Debug, Clone, Copy)]
pub(crate) struct AlgorithmId<'a> {
    pub(crate) oid: &'a [u8],
    pub(crate) parameters: Option<Element<'a>>,
}

/// Reads an `AlgorithmIdentifier`.
pub(crate) fn algorithm_id<'a>(element: &Element<'a>) -> Option<AlgorithmId<'a>> {
    let mut items = parts(element, 0x30)?.into_iter();
    let oid = items.next().filter(|e| e.tag == 0x06)?;
    let parameters = items.next();
    items.next().is_none().then_some(AlgorithmId {
        oid: oid.content,
        parameters,
    })
}

/// A certificate, borrowed from its DER.
#[derive(Debug, Clone)]
pub(crate) struct Certificate<'a> {
    pub(crate) der: &'a [u8],
    /// The `TBSCertificate`, whole: what the issuer signed.
    pub(crate) tbs: &'a [u8],
    pub(crate) serial: &'a [u8],
    /// The issuer `Name`, whole.
    pub(crate) issuer: &'a [u8],
    pub(crate) subject: &'a [u8],
    pub(crate) not_before: i64,
    pub(crate) not_after: i64,
    /// The `SubjectPublicKeyInfo`, whole.
    pub(crate) spki: &'a [u8],
    pub(crate) key: KeyKind,
    /// The algorithm the issuer signed with, and the signature value.
    pub(crate) signature_algorithm: AlgorithmId<'a>,
    pub(crate) signature: &'a [u8],
    /// `basicConstraints`: whether it is a CA, and the path length limit.
    pub(crate) basic_constraints: Option<(bool, Option<u64>)>,
    /// `keyUsage` as the first two bytes of the bit string, bit 0 the most significant of the
    /// first byte (digitalSignature is 0x8000).
    pub(crate) key_usage: Option<u16>,
    pub(crate) ext_key_usage: Vec<&'a [u8]>,
    /// Whether the `extKeyUsage` extension is critical.
    pub(crate) ext_key_usage_critical: bool,
    pub(crate) subject_key_id: Option<&'a [u8]>,
    pub(crate) authority_key_id: Option<&'a [u8]>,
    /// A critical extension this reader does not know.
    pub(crate) unknown_critical: bool,
    /// OCSP responders (`authorityInfoAccess`) and CRL distribution points, as URLs.
    pub(crate) ocsp_urls: Vec<String>,
    pub(crate) crl_urls: Vec<String>,
}

pub(crate) const KU_DIGITAL_SIGNATURE: u16 = 0x8000;
pub(crate) const KU_NON_REPUDIATION: u16 = 0x4000;
pub(crate) const KU_KEY_CERT_SIGN: u16 = 0x0400;
pub(crate) const KU_CRL_SIGN: u16 = 0x0200;

impl<'a> Certificate<'a> {
    /// Reads the certificate `der`, which must be that and nothing else.
    pub(crate) fn parse(der: &'a [u8]) -> Option<Self> {
        let outer = asn1::whole(der, false)?;
        let top = parts(&outer, 0x30)?;
        let [tbs, algorithm, value] = top.as_slice() else {
            return None;
        };
        let signature_algorithm = algorithm_id(algorithm)?;
        let (signature, unused) = bit_string(value)?;
        if unused != 0 {
            return None;
        }
        let mut fields = parts(tbs, 0x30)?.into_iter();
        let mut next = fields.next()?;
        if next.tag == 0xa0 {
            next = fields.next()?;
        }
        let serial = unsigned_integer(&next)?;
        // The algorithm inside the signed part must be the one outside it (RFC 5280 §4.1.1.2).
        let inner_algorithm = fields.next()?;
        if inner_algorithm.whole != algorithm.whole {
            return None;
        }
        let issuer = fields.next().filter(|e| e.tag == 0x30)?;
        let validity = parts(&fields.next()?, 0x30)?;
        let [from, to] = validity.as_slice() else {
            return None;
        };
        let (not_before, not_after) = (time(from)?, time(to)?);
        let subject = fields.next().filter(|e| e.tag == 0x30)?;
        let spki = fields.next().filter(|e| e.tag == 0x30)?;
        let mut cert = Certificate {
            der,
            tbs: tbs.whole,
            serial,
            issuer: issuer.whole,
            subject: subject.whole,
            not_before,
            not_after,
            spki: spki.whole,
            key: key_kind(&spki)?,
            signature_algorithm,
            signature,
            basic_constraints: None,
            key_usage: None,
            ext_key_usage: Vec::new(),
            ext_key_usage_critical: false,
            subject_key_id: None,
            authority_key_id: None,
            unknown_critical: false,
            ocsp_urls: Vec::new(),
            crl_urls: Vec::new(),
        };
        for field in fields {
            // [1] and [2] unique ids are skipped; [3] holds the extensions.
            if field.tag == 0xa3 {
                let list = children(field.content)?.into_iter().next()?;
                cert.extensions(&list)?;
            }
        }
        Some(cert)
    }

    fn extensions(&mut self, list: &Element<'a>) -> Option<()> {
        let mut seen: Vec<&[u8]> = Vec::new();
        for extension in parts(list, 0x30)? {
            let mut items = parts(&extension, 0x30)?.into_iter();
            let id = items.next().filter(|e| e.tag == 0x06)?;
            let mut next = items.next()?;
            let critical = if next.tag == 0x01 {
                let flag = next.content != [0];
                next = items.next()?;
                flag
            } else {
                false
            };
            if next.tag != 0x04 || items.next().is_some() {
                return None;
            }
            let value = next.content;
            // An extension may appear once (RFC 5280 §4.2).
            if seen.contains(&id.content) {
                return None;
            }
            seen.push(id.content);
            if critical && !KNOWN_EXTENSIONS.contains(&id.content) && id.content != SUBJECT_ALT_NAME {
                self.unknown_critical = true;
            }
            match id.content {
                BASIC_CONSTRAINTS => self.basic_constraints = Some(basic_constraints(value)?),
                KEY_USAGE => self.key_usage = Some(key_usage(value)?),
                EXT_KEY_USAGE => {
                    self.ext_key_usage_critical = critical;
                    let list = asn1::whole(value, false)?;
                    self.ext_key_usage = parts(&list, 0x30)?
                        .into_iter()
                        .filter(|e| e.tag == 0x06)
                        .map(|e| e.content)
                        .collect();
                }
                SUBJECT_KEY_ID => {
                    self.subject_key_id = Some(asn1::whole(value, false).filter(|e| e.tag == 0x04)?.content);
                }
                AUTHORITY_KEY_ID => self.authority_key_id = authority_key_id(value),
                AUTHORITY_INFO_ACCESS => self.ocsp_urls = ocsp_urls(value)?,
                CRL_DISTRIBUTION_POINTS => self.crl_urls = crl_urls(value)?,
                _ => {}
            }
        }
        Some(())
    }

    /// Whether `at` (seconds since the epoch) is within the validity period, ends included.
    pub(crate) const fn valid_at(&self, at: i64) -> bool {
        self.not_before <= at && at <= self.not_after
    }

    /// Whether the subject and the issuer are the same name.
    pub(crate) fn self_issued(&self) -> bool {
        self.subject == self.issuer
    }

    /// Whether this certificate may sign other certificates (RFC 5280 §4.2.1.9, §4.2.1.3): a CA
    /// by basic constraints, and with `keyCertSign` when it has a key usage.
    pub(crate) fn may_issue(&self) -> bool {
        matches!(self.basic_constraints, Some((true, _))) && self.key_usage.is_none_or(|u| u & KU_KEY_CERT_SIGN != 0)
    }
}

fn basic_constraints(value: &[u8]) -> Option<(bool, Option<u64>)> {
    let seq = asn1::whole(value, false)?;
    let mut ca = false;
    let mut limit = None;
    for item in parts(&seq, 0x30)? {
        match item.tag {
            0x01 => ca = item.content != [0],
            0x02 => limit = Some(small_integer(&item)?),
            _ => return None,
        }
    }
    Some((ca, limit))
}

fn key_usage(value: &[u8]) -> Option<u16> {
    let (bytes, _) = bit_string(&asn1::whole(value, false)?)?;
    let first = u16::from(*bytes.first().unwrap_or(&0));
    let second = u16::from(*bytes.get(1).unwrap_or(&0));
    Some(first << 8 | second)
}

/// The `keyIdentifier` `[0]` of an `AuthorityKeyIdentifier`.
fn authority_key_id(value: &[u8]) -> Option<&[u8]> {
    let seq = asn1::whole(value, false)?;
    parts(&seq, 0x30)?
        .into_iter()
        .find(|e| e.tag == 0x80)
        .map(|e| e.content)
}

fn ocsp_urls(value: &[u8]) -> Option<Vec<String>> {
    let seq = asn1::whole(value, false)?;
    let mut urls = Vec::new();
    for description in parts(&seq, 0x30)? {
        let mut items = parts(&description, 0x30)?.into_iter();
        let (method, location) = (items.next()?, items.next()?);
        if method.content == ACCESS_OCSP && location.tag == 0x86 {
            urls.extend(url(location.content));
        }
    }
    Some(urls)
}

fn crl_urls(value: &[u8]) -> Option<Vec<String>> {
    let seq = asn1::whole(value, false)?;
    let mut urls = Vec::new();
    for point in parts(&seq, 0x30)? {
        for field in parts(&point, 0x30)? {
            // distributionPoint [0] holding fullName [0] GeneralNames.
            if field.tag != 0xa0 {
                continue;
            }
            for name in children(field.content)? {
                if name.tag != 0xa0 {
                    continue;
                }
                urls.extend(
                    children(name.content)?
                        .into_iter()
                        .filter(|g| g.tag == 0x86)
                        .filter_map(|g| url(g.content)),
                );
            }
        }
    }
    Some(urls)
}

/// A URL from an `IA5String`: ASCII, printable and no longer than 2 KiB.
fn url(bytes: &[u8]) -> Option<String> {
    (bytes.len() <= 2048 && bytes.iter().all(|b| (0x21..0x7f).contains(b)))
        .then(|| String::from_utf8_lossy(bytes).into_owned())
}

const EC_PUBLIC_KEY: &[u8] = &[0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01];
const P256: &[u8] = &[0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07];
const P384: &[u8] = &[0x2b, 0x81, 0x04, 0x00, 0x22];
const RSA_ENCRYPTION: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x01];
const ED25519: &[u8] = &[0x2b, 0x65, 0x70];

/// The kind of key in a `SubjectPublicKeyInfo`.
pub(crate) fn key_kind(spki: &Element<'_>) -> Option<KeyKind> {
    let items = parts(spki, 0x30)?;
    let [algorithm, bits] = items.as_slice() else {
        return None;
    };
    let algorithm = algorithm_id(algorithm)?;
    let (key, unused) = bit_string(bits)?;
    if unused != 0 {
        return None;
    }
    Some(match algorithm.oid {
        RSA_ENCRYPTION => {
            let (outer, _) = read(key).filter(|(e, _)| e.tag == 0x30)?;
            let modulus = children(outer.content)?.into_iter().next()?;
            let modulus = unsigned_integer(&modulus)?;
            KeyKind::Rsa(
                modulus
                    .len()
                    .checked_mul(8)?
                    .saturating_sub(modulus.first()?.leading_zeros() as usize),
            )
        }
        EC_PUBLIC_KEY => match algorithm.parameters.filter(|p| p.tag == 0x06).map(|p| p.content) {
            Some(P256) => KeyKind::EcP256,
            Some(P384) => KeyKind::EcP384,
            _ => KeyKind::Other,
        },
        ED25519 => KeyKind::Ed25519,
        _ => KeyKind::Other,
    })
}

const NAME_TYPES: [(&[u8], &str); 9] = [
    (&[0x55, 0x04, 0x03], "CN"),
    (&[0x55, 0x04, 0x0a], "O"),
    (&[0x55, 0x04, 0x0b], "OU"),
    (&[0x55, 0x04, 0x06], "C"),
    (&[0x55, 0x04, 0x07], "L"),
    (&[0x55, 0x04, 0x08], "ST"),
    (&[0x55, 0x04, 0x05], "serialNumber"),
    (&[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x09, 0x01], "emailAddress"),
    (&[0x55, 0x04, 0x2a], "GN"),
];

/// A `Name` as text, most specific last as RFC 4514 writes them reversed: `CN=…, O=…, C=…`.
/// Attribute types it doesn't know are shown by their dotted OID; values that aren't text are
/// shown as hex. Never fails: a name that doesn't parse is shown as that.
pub(crate) fn name_to_string(name: &[u8]) -> String {
    let Some(seq) = asn1::whole(name, false) else {
        return String::from("(unreadable name)");
    };
    let Some(rdns) = parts(&seq, 0x30) else {
        return String::from("(unreadable name)");
    };
    let mut out: Vec<String> = Vec::new();
    for rdn in rdns.iter().rev() {
        let Some(attributes) = parts(rdn, 0x31) else {
            continue;
        };
        let texts: Vec<String> = attributes.iter().filter_map(attribute_text).collect();
        out.push(texts.join("+"));
    }
    out.join(", ")
}

fn attribute_text(attribute: &Element<'_>) -> Option<String> {
    let mut items = parts(attribute, 0x30)?.into_iter();
    let (kind, value) = (items.next().filter(|e| e.tag == 0x06)?, items.next()?);
    let label = NAME_TYPES
        .iter()
        .find(|(oid, _)| *oid == kind.content)
        .map_or_else(|| dotted(kind.content), |(_, name)| (*name).to_owned());
    let text = match value.tag {
        0x0c | 0x13 | 0x16 | 0x14 => String::from_utf8_lossy(value.content).into_owned(),
        0x1e => {
            let units: Vec<u16> = value
                .content
                .as_chunks::<2>()
                .0
                .iter()
                .map(|p| u16::from_be_bytes(*p))
                .collect();
            String::from_utf16_lossy(&units)
        }
        _ => hex(value.content),
    };
    Some(format!("{label}={}", text.chars().take(256).collect::<String>()))
}

/// The dotted decimal form of an OID's content octets, `?` for one that doesn't decode.
pub(crate) fn dotted(content: &[u8]) -> String {
    let mut arcs: Vec<u64> = Vec::new();
    let mut value = 0u64;
    for (i, byte) in content.iter().enumerate() {
        if i >= 64 || value > u64::MAX >> 8 {
            return String::from("?");
        }
        value = value << 7 | u64::from(byte & 0x7f);
        if byte & 0x80 == 0 {
            if arcs.is_empty() {
                let (first, rest) = if value < 40 {
                    (0, value)
                } else if value < 80 {
                    (1, value - 40)
                } else {
                    (2, value - 80)
                };
                arcs.extend([first, rest]);
            } else {
                arcs.push(value);
            }
            value = 0;
        }
    }
    if content.is_empty() || content.last().is_some_and(|b| b & 0x80 != 0) {
        return String::from("?");
    }
    arcs.iter().map(u64::to_string).collect::<Vec<_>>().join(".")
}

/// Lower-case hex.
pub(crate) fn hex(bytes: &[u8]) -> String {
    use core::fmt::Write as _;
    bytes.iter().fold(String::with_capacity(bytes.len() * 2), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::p256_identity;

    #[test]
    fn a_test_certificate_reads_with_its_constraints() {
        let id = p256_identity();
        let leaf = Certificate::parse(&id.certificates[0]).unwrap();
        let ca = Certificate::parse(&id.certificates[1]).unwrap();
        assert_eq!(leaf.key, KeyKind::EcP256);
        assert_eq!(name_to_string(leaf.subject), "CN=Lamina test signer");
        assert_eq!(leaf.issuer, ca.subject);
        assert!(ca.may_issue() && !leaf.may_issue());
        assert!(ca.self_issued() && !leaf.self_issued());
        assert_eq!(
            leaf.key_usage.map(|u| u & KU_DIGITAL_SIGNATURE),
            Some(KU_DIGITAL_SIGNATURE)
        );
        assert!(leaf.valid_at(1_800_000_000) && !leaf.valid_at(1_500_000_000));
        assert!(!leaf.unknown_critical);
    }

    #[test]
    fn a_repeated_extension_and_two_different_algorithms_are_refused() {
        let repeated = crate::test_support::certificate_with_a_repeated_extension();
        assert!(Certificate::parse(&repeated).is_none());
        // The algorithm inside the signed part is the first ecdsa-with-SHA256 in the bytes; make
        // it ecdsa-with-SHA384 and it no longer equals the one outside.
        let mut der = p256_identity().certificates[0].clone();
        let oid = [0x2a, 0x86, 0x48, 0xce, 0x3d, 0x04, 0x03, 0x02];
        let at = der.windows(oid.len()).position(|w| w == oid).unwrap() + oid.len() - 1;
        der[at] = 0x03;
        assert!(Certificate::parse(&der).is_none());
    }

    #[test]
    fn a_certificate_followed_by_anything_is_refused() {
        let id = p256_identity();
        let mut der = id.certificates[0].clone();
        assert!(Certificate::parse(&der).is_some());
        der.push(0);
        assert!(Certificate::parse(&der).is_none());
    }

    #[test]
    fn oids_print_dotted_and_refuse_a_truncated_arc() {
        assert_eq!(
            dotted(&[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x0b]),
            "1.2.840.113549.1.1.11"
        );
        assert_eq!(dotted(&[0x55, 0x04, 0x03]), "2.5.4.3");
        assert_eq!(dotted(&[0x2a, 0x86]), "?");
        assert_eq!(dotted(&[]), "?");
    }
}
