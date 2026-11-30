//! The structural rules of a signature dictionary ([04 §8.8]; E10 plan §9): any anomaly is a hard
//! failure, and a signature passes only if
//!
//! * `/Contents` is present, non-empty ASCII hex, with the same bytes in the file at the offset
//!   `/ByteRange` names as the dictionary's `/Contents` value;
//! * `/ByteRange` is `[0 b c d]`, with `b` at the `<` of this signature's `/Contents`;
//! * the gap between the two ranges is exactly that hex string;
//! * `c + d` is the end of a genuine revision.
//!
//! These are the checks that stop the published attacks (universal signature forgery, signature
//! wrapping, incremental saving) that pass a validator checking only the cryptography.
//!
//! [04 §8.8]: https://github.com/laudebugs/laminapdf/blob/main/docs/research/pdf/04-interactive-security.md#88-attacks-on-signatures-ruhr-universität-bochum-pdf-insecurity-research

use laminapdf_cos::{Dict, Object};

use crate::report::{SignatureClaims, SignatureFormat};

/// A signature dictionary that passed the structural rules.
#[derive(Debug)]
pub(crate) struct Structure {
    /// `/Contents`, decoded: the CMS and the zeros that pad it.
    pub(crate) contents: Vec<u8>,
    pub(crate) format: SignatureFormat,
    /// `/ByteRange`: `[0, b, c, d]`.
    pub(crate) range: [usize; 4],
    pub(crate) claims: SignatureClaims,
    /// `/M`, as the signer wrote it.
    pub(crate) modified: Option<String>,
}

impl Structure {
    /// The signed bytes `[0, b)` and `[c, c + d)`.
    pub(crate) fn ranges<'f>(&self, file: &'f [u8]) -> (&'f [u8], &'f [u8]) {
        let [_, b, c, d] = self.range;
        (
            file.get(..b).unwrap_or_default(),
            file.get(c..c.saturating_add(d)).unwrap_or_default(),
        )
    }

    /// How many bytes of the file lie after the signed revision.
    pub(crate) fn uncovered(&self, file_len: usize) -> u64 {
        let [_, _, c, d] = self.range;
        u64::try_from(file_len.saturating_sub(c.saturating_add(d))).unwrap_or(u64::MAX)
    }
}

pub(crate) fn format_of(dict: &Dict) -> SignatureFormat {
    match dict.get_name("SubFilter") {
        Some(b"ETSI.CAdES.detached") => SignatureFormat::Pades,
        Some(b"adbe.pkcs7.detached") => SignatureFormat::Pkcs7Detached,
        Some(b"ETSI.RFC3161") => SignatureFormat::DocumentTimestamp,
        Some(b"adbe.pkcs7.sha1" | b"adbe.x509.rsa_sha1") => SignatureFormat::Deprecated,
        _ => SignatureFormat::Unknown,
    }
}

/// A text string of the dictionary: PDFDocEncoding or UTF-16BE with a byte order mark, lossily.
fn text(dict: &Dict, key: &str) -> Option<String> {
    let Object::String(s) = dict.get(key)? else {
        return None;
    };
    let bytes = &s.bytes;
    let out = if let Some(units) = bytes.strip_prefix(&[0xfe, 0xff]) {
        let units: Vec<u16> = units
            .chunks_exact(2)
            .map(|p| u16::from_be_bytes([p[0], p[1]]))
            .collect();
        String::from_utf16_lossy(&units)
    } else {
        bytes.iter().map(|b| char::from(*b)).collect()
    };
    Some(out.chars().take(512).collect())
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

/// Reads the signature dictionary `dict` against `file` and the ends of the file's genuine
/// revisions, or says which rule it breaks.
///
/// # Errors
/// The text of the rule broken.
pub(crate) fn read(dict: &Dict, file: &[u8], revision_ends: &[u64]) -> Result<Structure, &'static str> {
    let Some(Object::String(value)) = dict.get("Contents") else {
        return Err("/Contents is missing or is not a string");
    };
    if value.bytes.is_empty() {
        return Err("/Contents is empty");
    }
    let Some(Object::Array(items)) = dict.get("ByteRange") else {
        return Err("/ByteRange is missing or is not an array");
    };
    let numbers: Option<Vec<usize>> = items
        .iter()
        .map(|o| o.as_int().and_then(|n| usize::try_from(n).ok()))
        .collect();
    let Some([start, b, c, d]) = numbers.as_deref().and_then(|n| <[usize; 4]>::try_from(n).ok()) else {
        return Err("/ByteRange is not four non-negative integers");
    };
    if start != 0 {
        return Err("/ByteRange does not start at byte 0");
    }
    let end = c.checked_add(d).ok_or("/ByteRange overflows")?;
    if b < 1 || c < b.saturating_add(2) || d == 0 || end > file.len() {
        return Err("/ByteRange is out of order or past the end of the file");
    }
    if !revision_ends.iter().any(|e| u64::try_from(end) == Ok(*e)) {
        return Err("/ByteRange does not end at the end of a revision");
    }
    if file.get(b) != Some(&b'<') || file.get(c - 1) != Some(&b'>') {
        return Err("/ByteRange's gap is not exactly the /Contents hex string");
    }
    let digits = file.get(b + 1..c - 1).unwrap_or_default();
    if digits.is_empty() || digits.len() % 2 != 0 {
        return Err("/Contents is not an even number of hex digits");
    }
    let decoded: Option<Vec<u8>> = digits
        .chunks_exact(2)
        .map(|pair| Some(hex_value(*pair.first()?)? << 4 | hex_value(*pair.get(1)?)?))
        .collect();
    let decoded = decoded.ok_or("/Contents holds something besides hex digits")?;
    if decoded != value.bytes {
        return Err("/Contents is not the string /ByteRange leaves out");
    }
    if decoded.iter().all(|b| *b == 0) {
        return Err("/Contents holds no signature");
    }
    Ok(Structure {
        contents: decoded,
        format: format_of(dict),
        range: [start, b, c, d],
        claims: SignatureClaims {
            name: text(dict, "Name"),
            reason: text(dict, "Reason"),
            location: text(dict, "Location"),
            contact_info: text(dict, "ContactInfo"),
        },
        modified: text(dict, "M"),
    })
}

#[cfg(test)]
mod tests {
    #![expect(clippy::unwrap_used, reason = "tests: a panic is a test failure")]
    use super::*;

    /// A file `head <hex> tail` and its dictionary.
    fn sample(hex: &str, range: Option<[i64; 4]>, value: &[u8]) -> (Vec<u8>, Dict) {
        let head = b"%PDF-1.7 head ";
        let tail = b" tail %%EOF\n";
        let mut file = head.to_vec();
        file.push(b'<');
        file.extend_from_slice(hex.as_bytes());
        file.push(b'>');
        file.extend_from_slice(tail);
        let b = i64::try_from(head.len()).unwrap();
        let c = b + i64::try_from(hex.len()).unwrap() + 2;
        let d = i64::try_from(tail.len()).unwrap();
        let mut dict = Dict::new();
        dict.insert(
            "Contents",
            Object::String(laminapdf_syntax::PdfString::hex(value.to_vec())),
        );
        let [a, b, c, d] = range.unwrap_or([0, b, c, d]);
        dict.insert("ByteRange", Object::Array(vec![a.into(), b.into(), c.into(), d.into()]));
        (file, dict)
    }

    fn read_sample(file: &[u8], dict: &Dict) -> Result<Structure, &'static str> {
        read(dict, file, &[u64::try_from(file.len()).unwrap()])
    }

    #[test]
    fn a_whole_dictionary_passes() {
        let (file, dict) = sample("3003020101", None, &[0x30, 0x03, 0x02, 0x01, 0x01]);
        let s = read_sample(&file, &dict).unwrap();
        assert_eq!(s.contents, [0x30, 3, 2, 1, 1]);
        assert_eq!(s.ranges(&file).0, b"%PDF-1.7 head ");
        assert_eq!(s.uncovered(file.len()), 0);
    }

    #[test]
    fn every_anomaly_is_a_hard_failure() {
        let good = [0x30, 0x03, 0x02, 0x01, 0x01];
        let (file, dict) = sample("3003020101", None, &good);
        let (b, c, d) = (14, 14 + 12, 12);
        let mut cases: Vec<(&str, Result<Structure, &'static str>)> = Vec::new();
        let mut run = |name, range: Option<[i64; 4]>, hex: &str, value: &[u8]| {
            let (f, dd) = sample(hex, range, value);
            cases.push((name, read_sample(&f, &dd)));
        };
        run("shifted start", Some([1, b, c, d]), "3003020101", &good);
        run("gap too small", Some([0, b + 1, c, d]), "3003020101", &good);
        run("gap too large", Some([0, b - 1, c, d]), "3003020101", &good);
        run("c moved", Some([0, b, c + 1, d - 1]), "3003020101", &good);
        run("d past the end", Some([0, b, c, d + 1]), "3003020101", &good);
        run("zero length second range", Some([0, b, c, 0]), "3003020101", &good);
        run("negative", Some([0, -1, c, d]), "3003020101", &good);
        run("non-hex", None, "30030201zz", &[0x30, 0x03, 0x02, 0x01, 0x00]);
        run("odd digits", None, "300302010", &good);
        run("different value", None, "3003020101", &[0x30, 0x03, 0x02, 0x01, 0x02]);
        run("empty", None, "", &[]);
        run("all zero", None, "0000000000", &[0; 5]);
        for (name, result) in cases {
            assert!(result.is_err(), "{name} must fail");
        }
        // Not the end of a revision.
        assert!(read(&dict, &file, &[5]).is_err());
        // No /Contents or no /ByteRange.
        let mut no_contents = dict.clone();
        no_contents.remove("Contents");
        assert!(read_sample(&file, &no_contents).is_err());
        let mut no_range = dict.clone();
        no_range.remove("ByteRange");
        assert!(read_sample(&file, &no_range).is_err());
        let mut null_contents = dict;
        null_contents.insert("Contents", Object::Null);
        assert!(read_sample(&file, &null_contents).is_err());
    }
}
