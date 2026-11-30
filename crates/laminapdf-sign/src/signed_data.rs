//! Reading a CMS `SignedData` (RFC 5652) from a signature's `/Contents`: the one signer, its
//! signed attributes and signature value, and the certificates the file carries. Hostile input:
//! every length is checked, nothing recurses, and the only trailing bytes allowed after the DER
//! are the zeros that pad the placeholder.

use crate::asn1::{Element, children, parts, read, whole};
use crate::x509::{AlgorithmId, algorithm_id};

pub(crate) const ID_DATA: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x07, 0x01];
const ID_SIGNED_DATA: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x07, 0x02];
pub(crate) const ID_TST_INFO: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x09, 0x10, 0x01, 0x04];
pub(crate) const CONTENT_TYPE: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x09, 0x03];
pub(crate) const MESSAGE_DIGEST: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x09, 0x04];
pub(crate) const SIGNING_TIME: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x09, 0x05];
pub(crate) const SIGNING_CERTIFICATE: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x09, 0x10, 0x02, 0x0c];
pub(crate) const SIGNING_CERTIFICATE_V2: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x09, 0x10, 0x02, 0x2f];
/// `id-aa-timeStampToken`, the unsigned attribute that carries an RFC 3161 token.
pub(crate) const TIMESTAMP_TOKEN: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x09, 0x10, 0x02, 0x0e];

/// An attribute: its type and the values, each whole.
#[derive(Debug, Clone)]
pub(crate) struct Attribute<'a> {
    pub(crate) kind: &'a [u8],
    pub(crate) values: Vec<Element<'a>>,
}

/// Who signed: the certificate by issuer and serial, or by key identifier.
#[derive(Debug, Clone, Copy)]
pub(crate) enum SignerId<'a> {
    IssuerSerial { issuer: &'a [u8], serial: &'a [u8] },
    KeyId(&'a [u8]),
}

#[derive(Debug, Clone)]
pub(crate) struct SignerInfo<'a> {
    pub(crate) id: SignerId<'a>,
    pub(crate) digest_algorithm: AlgorithmId<'a>,
    /// The `[0]` signed attributes, whole; what is signed is these bytes with the tag `SET`.
    pub(crate) signed_attributes: Option<&'a [u8]>,
    pub(crate) attributes: Vec<Attribute<'a>>,
    pub(crate) signature_algorithm: AlgorithmId<'a>,
    pub(crate) signature: &'a [u8],
    pub(crate) unsigned_attributes: Vec<Attribute<'a>>,
}

#[derive(Debug, Clone)]
pub(crate) struct SignedData<'a> {
    pub(crate) certificates: Vec<&'a [u8]>,
    /// The encapsulated content type and whether the content is present.
    pub(crate) content_type: &'a [u8],
    pub(crate) content: Option<&'a [u8]>,
    pub(crate) signer: SignerInfo<'a>,
}

impl SignedData<'_> {
    /// The DER of what the signed attributes were signed as: the `[0]` element with the `SET OF`
    /// tag (RFC 5652 §5.4).
    pub(crate) fn attributes_to_verify(info: &SignerInfo<'_>) -> Option<Vec<u8>> {
        let mut bytes = info.signed_attributes?.to_vec();
        *bytes.first_mut()? = 0x31;
        Some(bytes)
    }
}

/// Reads `der` as a `ContentInfo` holding a `SignedData` with exactly one `SignerInfo`.
/// `padding` allows the zero bytes that fill a placeholder after the DER.
pub(crate) fn parse(der: &[u8]) -> Option<SignedData<'_>> {
    let (info, rest) = read(der)?;
    if !rest.iter().all(|b| *b == 0) {
        return None;
    }
    let mut outer = parts(&info, 0x30)?.into_iter();
    let kind = outer.next().filter(|e| e.tag == 0x06)?;
    let explicit = outer.next().filter(|e| e.tag == 0xa0)?;
    if kind.content != ID_SIGNED_DATA || outer.next().is_some() {
        return None;
    }
    let signed = whole(explicit.content, false)?;
    let mut fields = parts(&signed, 0x30)?.into_iter();
    let _version = fields.next().filter(|e| e.tag == 0x02)?;
    let _digests = fields.next().filter(|e| e.tag == 0x31)?;
    let encapsulated = fields.next()?;
    let (content_type, content) = encapsulated_content(&encapsulated)?;
    let mut certificates = Vec::new();
    let mut signers = None;
    for field in fields {
        match field.tag {
            0xa0 => {
                for certificate in children(field.content)? {
                    // Other certificate forms ([0] attribute, [1] and [2]) are skipped.
                    if certificate.tag == 0x30 {
                        certificates.push(certificate.whole);
                    }
                }
            }
            0xa1 => {}
            0x31 if signers.is_none() => signers = Some(field),
            _ => return None,
        }
    }
    let infos = children(signers?.content)?;
    let [info] = infos.as_slice() else {
        return None;
    };
    Some(SignedData {
        certificates,
        content_type,
        content,
        signer: signer_info(info)?,
    })
}

fn encapsulated_content<'a>(element: &Element<'a>) -> Option<(&'a [u8], Option<&'a [u8]>)> {
    let mut items = parts(element, 0x30)?.into_iter();
    let kind = items.next().filter(|e| e.tag == 0x06)?;
    let content = match items.next() {
        None => None,
        Some(wrapper) if wrapper.tag == 0xa0 => {
            let octets = whole(wrapper.content, false)?;
            // The content is an OCTET STRING, or a constructed one for BER (refused: DER only).
            (octets.tag == 0x04).then_some(octets.content)
        }
        Some(_) => return None,
    };
    items.next().is_none().then_some((kind.content, content))
}

fn signer_info<'a>(element: &Element<'a>) -> Option<SignerInfo<'a>> {
    let mut fields = parts(element, 0x30)?.into_iter();
    let _version = fields.next().filter(|e| e.tag == 0x02)?;
    let sid = fields.next()?;
    let id = match sid.tag {
        0x30 => {
            let mut items = children(sid.content)?.into_iter();
            let issuer = items.next().filter(|e| e.tag == 0x30)?;
            let serial = items.next().filter(|e| e.tag == 0x02)?;
            SignerId::IssuerSerial {
                issuer: issuer.whole,
                serial: crate::asn1::unsigned_integer(&serial)?,
            }
        }
        0x80 => SignerId::KeyId(sid.content),
        _ => return None,
    };
    let digest_algorithm = algorithm_id(&fields.next()?)?;
    let mut next = fields.next()?;
    let (signed_attributes, signed_list) = if next.tag == 0xa0 {
        let list = attribute_list(&next)?;
        let held = (Some(next.whole), list);
        next = fields.next()?;
        held
    } else {
        (None, Vec::new())
    };
    let signature_algorithm = algorithm_id(&next)?;
    let signature = fields.next().filter(|e| e.tag == 0x04)?.content;
    let mut unsigned_attributes = Vec::new();
    if let Some(unsigned) = fields.next() {
        if unsigned.tag != 0xa1 {
            return None;
        }
        unsigned_attributes = attribute_list(&unsigned)?;
    }
    fields.next().is_none().then_some(SignerInfo {
        id,
        digest_algorithm,
        signed_attributes,
        attributes: signed_list,
        signature_algorithm,
        signature,
        unsigned_attributes,
    })
}

/// The attributes in a `[0]` or `[1]` implicit `SET OF Attribute`.
fn attribute_list<'a>(set: &Element<'a>) -> Option<Vec<Attribute<'a>>> {
    let mut out = Vec::new();
    for attribute in children(set.content)? {
        let mut items = parts(&attribute, 0x30)?.into_iter();
        let kind = items.next().filter(|e| e.tag == 0x06)?;
        let values = items.next().filter(|e| e.tag == 0x31)?;
        if items.next().is_some() {
            return None;
        }
        out.push(Attribute {
            kind: kind.content,
            values: children(values.content)?,
        });
    }
    Some(out)
}

impl<'a> SignerInfo<'a> {
    /// The single value of the attribute `kind` among the signed attributes: `Err(())` when it
    /// appears twice or with several values, which RFC 5652 §11 forbids for these.
    pub(crate) fn signed_attribute(&self, kind: &[u8]) -> Result<Option<Element<'a>>, ()> {
        single(&self.attributes, kind)
    }

    pub(crate) fn unsigned_attribute(&self, kind: &[u8]) -> Result<Option<Element<'a>>, ()> {
        single(&self.unsigned_attributes, kind)
    }
}

fn single<'a>(attributes: &[Attribute<'a>], kind: &[u8]) -> Result<Option<Element<'a>>, ()> {
    let mut found = attributes.iter().filter(|a| a.kind == kind);
    let Some(first) = found.next() else {
        return Ok(None);
    };
    match (found.next(), first.values.as_slice()) {
        (None, [value]) => Ok(Some(*value)),
        _ => Err(()),
    }
}

#[cfg(test)]
mod tests {
    #![expect(clippy::unwrap_used, reason = "tests: a panic is a test failure")]
    use super::*;

    #[test]
    fn something_that_is_not_signed_data_is_refused() {
        assert!(parse(&[]).is_none());
        assert!(parse(&[0x30, 0x00]).is_none());
        assert!(parse(&crate::asn1::sequence([crate::asn1::oid(ID_DATA).as_slice()])).is_none());
    }

    #[test]
    fn one_attribute_value_is_required() {
        let value = Element {
            tag: 0x04,
            content: &[1],
            whole: &[4, 1, 1],
        };
        let twice = [
            Attribute {
                kind: CONTENT_TYPE,
                values: vec![value],
            },
            Attribute {
                kind: CONTENT_TYPE,
                values: vec![value],
            },
        ];
        assert!(single(&twice, CONTENT_TYPE).is_err());
        assert!(single(&twice[..1], CONTENT_TYPE).unwrap().is_some());
        assert!(single(&twice[..1], MESSAGE_DIGEST).unwrap().is_none());
    }
}
