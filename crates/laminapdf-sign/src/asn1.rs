//! The small slice of DER that CMS `SignedData` needs: a writer, and a bounded reader for the
//! signer's certificate. No recursion, no indefinite lengths, no tag numbers above 30.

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
        let (element, tail) = read(rest)?;
        out.push(element);
        rest = tail;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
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
}
