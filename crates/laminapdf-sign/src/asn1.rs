//! The small slice of DER that CMS `SignedData` needs: a writer, and a bounded reader for the
//! signer's certificate, the CMS, OCSP and CRL a validator reads from hostile input. No recursion
//! (each parser descends a fixed number of levels), no indefinite lengths, no tag numbers above
//! 30, and a cap on how many elements one constructed value holds.

/// The most elements one constructed value may hold: more is malformed, so the work any parser
/// does on one value is bounded by the input's length and this.
pub(crate) const MAX_CHILDREN: usize = 1024;

/// `tag` over `content`, with the shortest definite length.
pub(crate) fn tlv(tag: u8, content: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(content.len().saturating_add(6));
    out.push(tag);
    push_length(&mut out, content.len());
    out.extend_from_slice(content);
    out
}

fn push_length(out: &mut Vec<u8>, len: usize) {
    if len < 0x80 {
        out.push(u8::try_from(len).unwrap_or(0x7f));
        return;
    }
    let bytes = len.to_be_bytes();
    let skip = bytes.iter().take_while(|b| **b == 0).count();
    let used = bytes.get(skip..).unwrap_or_default();
    out.push(0x80 | u8::try_from(used.len()).unwrap_or(8));
    out.extend_from_slice(used);
}

/// A SEQUENCE of already encoded items.
pub(crate) fn sequence<'a>(items: impl IntoIterator<Item = &'a [u8]>) -> Vec<u8> {
    tlv(0x30, &items.into_iter().flatten().copied().collect::<Vec<u8>>())
}

/// A SET OF: the encodings sorted, as DER requires.
pub(crate) fn set_of(mut items: Vec<Vec<u8>>) -> Vec<u8> {
    items.sort();
    tlv(0x31, &items.concat())
}

/// An OBJECT IDENTIFIER from its content octets.
pub(crate) fn oid(content: &[u8]) -> Vec<u8> {
    tlv(0x06, content)
}

/// An OCTET STRING.
pub(crate) fn octets(bytes: &[u8]) -> Vec<u8> {
    tlv(0x04, bytes)
}

/// A NULL.
pub(crate) fn null() -> Vec<u8> {
    vec![0x05, 0x00]
}

/// An INTEGER from unsigned big-endian bytes: leading zeros dropped, one added when the high bit
/// is set. Empty and all-zero input is zero.
pub(crate) fn unsigned(be: &[u8]) -> Vec<u8> {
    let skip = be.iter().take_while(|b| **b == 0).count();
    let digits = be.get(skip..).unwrap_or_default();
    let mut content = Vec::with_capacity(digits.len().saturating_add(1));
    if digits.first().is_none_or(|b| b & 0x80 != 0) {
        content.push(0);
    }
    content.extend_from_slice(digits);
    tlv(0x02, &content)
}

/// An INTEGER from a small value.
pub(crate) fn small(value: u8) -> Vec<u8> {
    unsigned(&[value])
}

/// One element read from DER: its tag, content and the bytes of the whole element.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Element<'a> {
    pub(crate) tag: u8,
    pub(crate) content: &'a [u8],
    pub(crate) whole: &'a [u8],
}

/// Reads the element at the start of `input` and returns it with what follows. `None` for a
/// truncated element, an indefinite or oversized length, or a high tag number.
pub(crate) fn read(input: &[u8]) -> Option<(Element<'_>, &[u8])> {
    let tag = *input.first()?;
    if tag & 0x1f == 0x1f {
        return None;
    }
    let first = *input.get(1)?;
    let (len, header) = if first < 0x80 {
        (usize::from(first), 2)
    } else {
        let count = usize::from(first & 0x7f);
        if count == 0 || count > 4 {
            return None;
        }
        let mut len = 0usize;
        for b in input.get(2..2 + count)? {
            len = (len << 8) | usize::from(*b);
        }
        (len, 2 + count)
    };
    let end = header.checked_add(len)?;
    let whole = input.get(..end)?;
    Some((
        Element {
            tag,
            content: whole.get(header..)?,
            whole,
        },
        input.get(end..)?,
    ))
}

/// The elements `content` holds, or `None` when it isn't a whole number of them.
pub(crate) fn children(content: &[u8]) -> Option<Vec<Element<'_>>> {
    let mut rest = content;
    let mut out = Vec::new();
    while !rest.is_empty() {
        if out.len() >= MAX_CHILDREN {
            return None;
        }
        let (element, tail) = read(rest)?;
        out.push(element);
        rest = tail;
    }
    Some(out)
}

/// The elements `element` holds, when it has `tag`.
pub(crate) fn parts<'a>(element: &Element<'a>, tag: u8) -> Option<Vec<Element<'a>>> {
    (element.tag == tag).then(|| children(element.content)).flatten()
}

/// The one element `input` is, followed by nothing (or, when `padding` is set, by zero bytes).
pub(crate) fn whole(input: &[u8], padding: bool) -> Option<Element<'_>> {
    let (element, rest) = read(input)?;
    (rest.is_empty() || (padding && rest.iter().all(|b| *b == 0))).then_some(element)
}

/// The content of an INTEGER as unsigned big-endian bytes: `None` for a negative one or an empty
/// one; the sign octet is dropped.
pub(crate) fn unsigned_integer<'a>(element: &Element<'a>) -> Option<&'a [u8]> {
    if element.tag != 0x02 || element.content.first().is_none_or(|b| b & 0x80 != 0) {
        return None;
    }
    Some(element.content.strip_prefix(&[0]).unwrap_or(element.content))
}

/// A small non-negative INTEGER.
pub(crate) fn small_integer(element: &Element<'_>) -> Option<u64> {
    let digits = unsigned_integer(element)?;
    if digits.len() > 8 {
        return None;
    }
    Some(digits.iter().fold(0u64, |n, b| (n << 8) | u64::from(*b)))
}

/// A BIT STRING's bytes and its count of unused bits in the last one.
pub(crate) fn bit_string<'a>(element: &Element<'a>) -> Option<(&'a [u8], u8)> {
    if element.tag != 0x03 {
        return None;
    }
    let (unused, bytes) = element.content.split_first()?;
    (*unused < 8 && (*unused == 0 || !bytes.is_empty())).then_some((bytes, *unused))
}

/// A `UTCTime` or `GeneralizedTime` in `Z` form, as seconds since 1970-01-01T00:00:00Z. A
/// `UTCTime` year is 1950 to 2049 (RFC 5280 §4.1.2.5.1). Fractions, offsets and a missing `Z` are
/// refused.
pub(crate) fn time(element: &Element<'_>) -> Option<i64> {
    let text = element.content;
    let (year, rest) = match (element.tag, text.len()) {
        (0x17, 13) => {
            let yy = digits(text.get(..2)?)?;
            (if yy >= 50 { 1900 + yy } else { 2000 + yy }, text.get(2..)?)
        }
        (0x18, 15) => (digits(text.get(..4)?)?, text.get(4..)?),
        _ => return None,
    };
    let (rest, zulu) = rest.split_at(rest.len().checked_sub(1)?);
    if zulu != b"Z" {
        return None;
    }
    let field = |at: usize| digits(rest.get(at..at + 2)?);
    let (month, day, hour, minute, second) = (field(0)?, field(2)?, field(4)?, field(6)?, field(8)?);
    if !(1..=12).contains(&month)
        || !(1..=days_in_month(year, month)).contains(&day)
        || hour > 23
        || minute > 59
        || second > 60
    {
        return None;
    }
    Some(days_from_civil(year, month, day) * 86_400 + hour * 3600 + minute * 60 + second)
}

fn digits(text: &[u8]) -> Option<i64> {
    text.iter()
        .try_fold(0i64, |n, b| b.is_ascii_digit().then(|| n * 10 + i64::from(b - b'0')))
}

const fn days_in_month(year: i64, month: i64) -> i64 {
    match month {
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// Days since 1970-01-01 of a proleptic Gregorian date (Howard Hinnant's algorithm).
pub(crate) const fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if month > 2 { month - 3 } else { month + 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

#[cfg(test)]
mod tests {
    #![expect(clippy::unwrap_used, reason = "tests: a panic is a test failure")]
    use super::*;

    #[test]
    fn lengths_use_the_shortest_form() {
        assert_eq!(tlv(4, &[]), [4, 0]);
        assert_eq!(tlv(4, &[0; 127]).get(..2), Some(&[4, 127][..]));
        assert_eq!(tlv(4, &[0; 128]).get(..3), Some(&[4, 0x81, 128][..]));
        assert_eq!(tlv(4, &vec![0; 300]).get(..4), Some(&[4, 0x82, 1, 44][..]));
    }

    #[test]
    fn integers_are_minimal_and_positive() {
        assert_eq!(unsigned(&[0, 0, 0x7f]), [2, 1, 0x7f]);
        assert_eq!(unsigned(&[0x80]), [2, 2, 0, 0x80]);
        assert_eq!(unsigned(&[]), [2, 1, 0]);
    }

    #[test]
    fn reads_what_it_writes_and_refuses_the_rest() {
        let item = tlv(0x30, &octets(&[1, 2, 3]));
        let (e, rest) = read(&item).unwrap();
        assert_eq!((e.tag, rest.len(), e.whole.len()), (0x30, 0, item.len()));
        assert!(read(&item[..item.len() - 1]).is_none());
        assert!(read(&[0x30, 0x80, 0, 0]).is_none(), "indefinite length");
        assert!(read(&[0x1f, 1, 0]).is_none(), "high tag number");
        assert!(
            read(&[0x04, 0x84, 0xff, 0xff, 0xff, 0xff]).is_none(),
            "length past the input"
        );
    }

    #[test]
    fn times_read_in_both_forms_and_refuse_the_rest() {
        let utc = |text: &[u8]| {
            let der = tlv(0x17, text);
            time(&read(&der).unwrap().0)
        };
        let general = |text: &[u8]| {
            let der = tlv(0x18, text);
            time(&read(&der).unwrap().0)
        };
        assert_eq!(utc(b"700101000000Z"), Some(0));
        assert_eq!(utc(b"491231235959Z"), Some(2_524_607_999));
        assert_eq!(utc(b"500101000000Z"), Some(-631_152_000));
        assert_eq!(general(b"20000229120000Z"), Some(951_825_600));
        assert_eq!(general(b"19000229120000Z"), None, "1900 is no leap year");
        assert_eq!(utc(b"2601011200Z"), None, "no seconds");
        assert_eq!(utc(b"260101120000+0100"), None, "an offset");
        assert_eq!(utc(b"261301120000Z"), None, "month 13");
    }

    #[test]
    fn a_constructed_value_holds_a_bounded_number_of_elements() {
        assert!(children(&vec![5, 0].repeat(MAX_CHILDREN)).is_some());
        assert!(children(&vec![5, 0].repeat(MAX_CHILDREN + 1)).is_none());
    }

    #[test]
    fn bit_strings_and_integers_have_their_shape() {
        let bits = |content: &[u8]| {
            let der = tlv(3, content);
            bit_string(&read(&der).unwrap().0).map(|(b, n)| (b.to_vec(), n))
        };
        assert_eq!(bits(&[0, 0xff]), Some((vec![0xff], 0)));
        assert_eq!(bits(&[3, 0xa0]), Some((vec![0xa0], 3)));
        assert_eq!(bits(&[8, 0xa0]), None);
        assert_eq!(bits(&[]), None);
        assert_eq!(bits(&[4]), None, "unused bits with no byte to hold them");
        let int = |content: &[u8]| {
            let der = tlv(2, content);
            unsigned_integer(&read(&der).unwrap().0).map(<[u8]>::to_vec)
        };
        assert_eq!(int(&[0, 0x80]), Some(vec![0x80]));
        assert_eq!(int(&[0x80]), None, "negative");
        assert_eq!(int(&[]), None);
    }
}
