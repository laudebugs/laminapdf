//! The PDF object model (ISO 32000-1 §7.3) and its exact serialization rules.

use std::collections::BTreeMap;
use std::fmt;

/// A reference to an indirect object: `num gen R`.
///
/// Added in 0.2.0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ObjRef {
    /// Object number.
    pub num: u32,
    /// Generation number.
    pub gen_nr: u16,
}

impl ObjRef {
    /// Creates a reference to object `num` with generation `gen_nr`.
    ///
    /// Added in 0.2.0.
    #[must_use]
    pub const fn new(num: u32, gen_nr: u16) -> Self {
        Self { num, gen_nr }
    }
}

impl fmt::Display for ObjRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {} R", self.num, self.gen_nr)
    }
}

/// How a string was (or should be) written: `(literal)` or `<hex>`.
///
/// Added in 0.2.0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StringFormat {
    /// `( … )` with backslash escapes.
    #[default]
    Literal,
    /// `< … >` uppercase hexadecimal.
    Hex,
}

/// A PDF string: raw bytes plus the syntax it was written in.
///
/// Added in 0.2.0.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PdfString {
    /// The decoded string bytes.
    pub bytes: Vec<u8>,
    /// Literal or hex form, remembered so that re-serialization round-trips.
    pub format: StringFormat,
}

impl PdfString {
    /// A literal string `( … )`.
    ///
    /// Added in 0.2.0.
    #[must_use]
    pub fn literal(bytes: impl Into<Vec<u8>>) -> Self {
        Self {
            bytes: bytes.into(),
            format: StringFormat::Literal,
        }
    }

    /// A hex string `< … >`.
    ///
    /// Added in 0.2.0.
    #[must_use]
    pub fn hex(bytes: impl Into<Vec<u8>>) -> Self {
        Self {
            bytes: bytes.into(),
            format: StringFormat::Hex,
        }
    }
}

/// A PDF name, stored as its decoded bytes without the leading `/`.
///
/// Added in 0.2.0.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default, PartialOrd, Ord)]
pub struct Name(pub Vec<u8>);

impl Name {
    /// Creates a name from its decoded bytes (no leading `/`).
    ///
    /// Added in 0.2.0.
    #[must_use]
    pub fn new(bytes: impl Into<Vec<u8>>) -> Self {
        Self(bytes.into())
    }

    /// The decoded bytes of the name.
    ///
    /// Added in 0.2.0.
    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }
}

impl From<&str> for Name {
    fn from(s: &str) -> Self {
        Self(s.as_bytes().to_vec())
    }
}

/// A dictionary with this many entries keeps an index of its keys: below it, a linear search costs
/// less than building and keeping the index.
const INDEXED_FROM: usize = 32;

/// An insertion-ordered dictionary. Lookups in a small one are linear, which is faster than an
/// index for the handful of keys real PDF dictionaries carry. A file's dictionary can be as large
/// as the file, so a large one also keeps an ordered index of its keys: reading or building one of
/// n keys takes O(n log n) comparisons rather than O(n²).
///
/// Added in 0.2.0.
#[derive(Default)]
pub struct Dict {
    entries: Vec<(Name, Object)>,
    /// Each key's position in `entries`, once there are [`INDEXED_FROM`] of them. An ordered map,
    /// not a hash map: the keys come from untrusted files, and an ordered map's cost depends on no
    /// hash seed a file could be built against.
    index: Option<BTreeMap<Vec<u8>, usize>>,
}

/// The entries, with the index built again from them: cloning the map would bring in its own
/// clone, more code in every WASM module for the same work.
impl Clone for Dict {
    fn clone(&self) -> Self {
        let mut dict = Self {
            entries: self.entries.clone(),
            index: None,
        };
        if self.index.is_some() {
            dict.reindex();
        }
        dict
    }
}

/// The entries alone: the index follows from them.
impl PartialEq for Dict {
    fn eq(&self, other: &Self) -> bool {
        self.entries == other.entries
    }
}

/// The entries alone: the index repeats their keys.
impl fmt::Debug for Dict {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Dict")
            .field("entries", &self.entries)
            .finish_non_exhaustive()
    }
}

impl Dict {
    /// An empty dictionary.
    ///
    /// Added in 0.2.0.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The position of `key` in `entries`.
    fn position(&self, key: &[u8]) -> Option<usize> {
        match &self.index {
            Some(index) => index.get(key).copied(),
            None => self.entries.iter().position(|(k, _)| k.0 == key),
        }
    }

    /// Builds the index from the entries, one insert at a time: `collect` would bring in the
    /// map's bulk build, more code in every WASM module for no faster read of a file.
    fn reindex(&mut self) {
        let mut index = BTreeMap::new();
        for (at, (k, _)) in self.entries.iter().enumerate() {
            index.insert(k.0.clone(), at);
        }
        self.index = Some(index);
    }

    /// Looks up `key` (without the leading `/`).
    ///
    /// Added in 0.2.0.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<&Object> {
        let at = self.position(key.as_bytes())?;
        self.entries.get(at).map(|(_, v)| v)
    }

    /// Mutable lookup of `key`.
    ///
    /// Added in 0.2.0.
    pub fn get_mut(&mut self, key: &str) -> Option<&mut Object> {
        let at = self.position(key.as_bytes())?;
        self.entries.get_mut(at).map(|(_, v)| v)
    }

    /// True when `key` is present.
    ///
    /// Added in 0.2.0.
    #[must_use]
    pub fn contains_key(&self, key: &str) -> bool {
        self.position(key.as_bytes()).is_some()
    }

    /// Sets `key` to `value`. An existing key keeps its position; a new key is appended.
    ///
    /// Added in 0.2.0.
    pub fn insert(&mut self, key: impl Into<Name>, value: impl Into<Object>) {
        self.insert_entry(key.into(), value.into());
    }

    /// `insert`'s work, kept out of its generic signature so each caller's copy is only the
    /// conversions: the index adds code that every instance would otherwise repeat.
    fn insert_entry(&mut self, key: Name, value: Object) {
        if let Some(slot) = self.position(&key.0).and_then(|at| self.entries.get_mut(at)) {
            slot.1 = value;
            return;
        }
        if let Some(index) = &mut self.index {
            index.insert(key.0.clone(), self.entries.len());
            self.entries.push((key, value));
        } else {
            self.entries.push((key, value));
            if self.entries.len() >= INDEXED_FROM {
                self.reindex();
            }
        }
    }

    /// Removes `key`, returning its value.
    ///
    /// Added in 0.2.0.
    pub fn remove(&mut self, key: &str) -> Option<Object> {
        let at = self.position(key.as_bytes())?;
        let (name, removed) = self.entries.remove(at);
        if self.entries.len() < INDEXED_FROM {
            self.index = None;
        } else if let Some(index) = &mut self.index {
            index.remove(&name.0);
            // The keys after it moved down by one.
            for pos in index.values_mut().filter(|pos| **pos > at) {
                *pos -= 1;
            }
        }
        Some(removed)
    }

    /// Entries in insertion order.
    ///
    /// Added in 0.2.0.
    pub fn iter(&self) -> impl Iterator<Item = (&Name, &Object)> {
        self.entries.iter().map(|(k, v)| (k, v))
    }

    /// Entries in insertion order, with mutable values.
    ///
    /// Added in 0.2.0.
    pub fn iter_mut(&mut self) -> impl Iterator<Item = (&Name, &mut Object)> {
        self.entries.iter_mut().map(|(k, v)| (&*k, v))
    }

    /// Number of entries.
    ///
    /// Added in 0.2.0.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// True when the dictionary has no entries.
    ///
    /// Added in 0.2.0.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// `key` as a name, if present and a name.
    ///
    /// Added in 0.2.0.
    #[must_use]
    pub fn get_name(&self, key: &str) -> Option<&[u8]> {
        match self.get(key) {
            Some(Object::Name(n)) => Some(n.as_bytes()),
            _ => None,
        }
    }

    /// `key` as an integer, if present and an integer.
    ///
    /// Added in 0.2.0.
    #[must_use]
    pub fn get_int(&self, key: &str) -> Option<i64> {
        self.get(key).and_then(Object::as_int)
    }
}

impl<K: Into<Name>, V: Into<Object>> FromIterator<(K, V)> for Dict {
    fn from_iter<T: IntoIterator<Item = (K, V)>>(iter: T) -> Self {
        let mut dict = Self::new();
        for (k, v) in iter {
            dict.insert(k, v);
        }
        dict
    }
}

/// A stream: its dictionary plus the raw (still encoded) bytes between `stream` and `endstream`.
///
/// Added in 0.2.0.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Stream {
    /// The stream dictionary. `/Length` is managed by the writer.
    pub dict: Dict,
    /// Raw stream bytes as stored in the file (encoded by `/Filter`, if any).
    pub data: Vec<u8>,
}

impl Stream {
    /// A stream whose bytes are stored as-is.
    ///
    /// Added in 0.2.0.
    #[must_use]
    pub fn new(dict: Dict, data: impl Into<Vec<u8>>) -> Self {
        Self {
            dict,
            data: data.into(),
        }
    }

    /// A Flate-compressed stream: compresses `decoded` and sets `/Filter /FlateDecode`
    /// (keeping the key's position if the caller already placed it).
    ///
    /// Added in 0.2.0.
    #[must_use]
    pub fn flate(mut dict: Dict, decoded: &[u8]) -> Self {
        dict.insert("Filter", Name::from("FlateDecode"));
        Self {
            dict,
            data: crate::filters::flate_encode(decoded),
        }
    }
}

/// A PDF object.
///
/// Added in 0.2.0.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum Object {
    /// `null`.
    #[default]
    Null,
    /// `true` / `false`.
    Bool(bool),
    /// An integer.
    Integer(i64),
    /// A real number.
    Real(f64),
    /// A literal or hex string.
    String(PdfString),
    /// A name.
    Name(Name),
    /// An array.
    Array(Vec<Object>),
    /// A dictionary.
    Dict(Dict),
    /// A stream (only valid as the direct value of an indirect object).
    Stream(Stream),
    /// An indirect reference.
    Ref(ObjRef),
}

impl Object {
    /// `v` as a number: an integer when it is integral and below 10¹⁵ in magnitude (`612`,
    /// not `612.0`), else a real. PDF has no NaN or infinity, so a non-finite `v` is 0.
    ///
    /// Added in 0.2.0.
    #[must_use]
    pub fn number(v: f64) -> Self {
        if !v.is_finite() {
            return Self::Integer(0);
        }
        #[expect(
            clippy::cast_possible_truncation,
            reason = "only integral values well inside i64 get here"
        )]
        if v.fract() == 0.0 && v.abs() < 1e15 {
            Self::Integer(v as i64)
        } else {
            Self::Real(v)
        }
    }

    /// `v` rounded to `decimals` decimal places (at most 15; more count as 15), then written
    /// as [`Object::number`] writes it: `rounded(v, 0)` is the nearest integer.
    ///
    /// Added in 0.2.0.
    #[must_use]
    pub fn rounded(v: f64, decimals: u8) -> Self {
        // Past 10¹⁵ every f64 is already whole, and scaling it could overflow to infinity.
        if v.abs() >= 1e15 {
            return Self::number(v);
        }
        let scale = 10f64.powi(i32::from(decimals.min(15)));
        Self::number((v * scale).round() / scale)
    }

    /// A name object.
    ///
    /// Added in 0.2.0.
    #[must_use]
    pub fn name(s: &str) -> Self {
        Self::Name(Name::from(s))
    }

    /// The integer value, if this is an integer.
    ///
    /// Added in 0.2.0.
    #[must_use]
    pub fn as_int(&self) -> Option<i64> {
        match self {
            Self::Integer(i) => Some(*i),
            _ => None,
        }
    }

    /// The numeric value of an integer or real.
    ///
    /// Added in 0.2.0.
    #[must_use]
    #[expect(clippy::cast_precision_loss, reason = "PDF numbers are approximate by definition")]
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Self::Integer(i) => Some(*i as f64),
            Self::Real(r) => Some(*r),
            _ => None,
        }
    }

    /// The dictionary, if this is a dictionary (or a stream's dictionary).
    ///
    /// Added in 0.2.0.
    #[must_use]
    pub fn as_dict(&self) -> Option<&Dict> {
        match self {
            Self::Dict(d) => Some(d),
            Self::Stream(s) => Some(&s.dict),
            _ => None,
        }
    }

    /// The array, if this is an array.
    ///
    /// Added in 0.2.0.
    #[must_use]
    pub fn as_array(&self) -> Option<&[Object]> {
        match self {
            Self::Array(a) => Some(a),
            _ => None,
        }
    }

    /// The reference, if this is a reference.
    ///
    /// Added in 0.2.0.
    #[must_use]
    pub fn as_ref(&self) -> Option<ObjRef> {
        match self {
            Self::Ref(r) => Some(*r),
            _ => None,
        }
    }

    /// Serializes this object to a fresh buffer using the crate's exact formatting rules.
    ///
    /// Added in 0.2.0.
    #[must_use]
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        self.write_to(&mut out);
        out
    }

    /// Appends the serialization of this object to `out`.
    ///
    /// Streams are written as `<<dict>>\nstream\n…\nendstream` with `/Length` set to the
    /// data length (kept in place if present, appended last otherwise).
    ///
    /// Added in 0.2.0.
    pub fn write_to(&self, out: &mut Vec<u8>) {
        match self {
            Self::Null => out.extend_from_slice(b"null"),
            Self::Bool(true) => out.extend_from_slice(b"true"),
            Self::Bool(false) => out.extend_from_slice(b"false"),
            Self::Integer(i) => out.extend_from_slice(i.to_string().as_bytes()),
            Self::Real(r) => out.extend_from_slice(format_real(*r).as_bytes()),
            Self::String(s) => write_string(s, out),
            Self::Name(n) => write_name(n.as_bytes(), out),
            Self::Array(items) => {
                out.push(b'[');
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        out.push(b' ');
                    }
                    item.write_to(out);
                }
                out.push(b']');
            }
            Self::Dict(d) => write_dict(d, out),
            Self::Stream(s) => {
                let mut dict = s.dict.clone();
                let len = i64::try_from(s.data.len()).unwrap_or(i64::MAX);
                dict.insert("Length", len);
                write_dict(&dict, out);
                out.extend_from_slice(b"\nstream\n");
                out.extend_from_slice(&s.data);
                out.extend_from_slice(b"\nendstream");
            }
            Self::Ref(r) => out.extend_from_slice(r.to_string().as_bytes()),
        }
    }
}

macro_rules! impl_from {
    ($($t:ty => $variant:ident),* $(,)?) => {
        $(impl From<$t> for Object {
            fn from(v: $t) -> Self { Self::$variant(v.into()) }
        })*
    };
}

impl_from! {
    bool => Bool, i64 => Integer, i32 => Integer, u32 => Integer, f64 => Real,
    PdfString => String, Name => Name, Vec<Object> => Array, Dict => Dict,
    Stream => Stream, ObjRef => Ref,
}

/// Formats a real: never an exponent, at most 6 fractional digits, trailing zeros and a
/// trailing `.` trimmed, `-0` becomes `0`. Non-finite values (which PDF cannot express)
/// are written as `0`.
///
/// Added in 0.2.0.
#[must_use]
pub fn format_real(value: f64) -> String {
    if !value.is_finite() {
        return "0".to_owned();
    }
    let mut s = format!("{value:.6}");
    if s.contains('.') {
        let trimmed = s.trim_end_matches('0').trim_end_matches('.').len();
        s.truncate(trimmed);
    }
    if s == "-0" {
        s.clear();
        s.push('0');
    }
    s
}

/// Bytes that must be `#xx`-escaped inside a name besides those outside `!`..`~`.
fn name_needs_escape(b: u8) -> bool {
    !(b'!'..=b'~').contains(&b) || b"#()<>[]{}/%".contains(&b)
}

const HEX_UPPER: &[u8; 16] = b"0123456789ABCDEF";

fn push_hex(b: u8, out: &mut Vec<u8>) {
    let digit = |nibble: u8| HEX_UPPER.get(usize::from(nibble)).copied().unwrap_or(b'0');
    out.push(digit(b >> 4));
    out.push(digit(b & 0x0F));
}

pub(crate) fn write_name(bytes: &[u8], out: &mut Vec<u8>) {
    out.push(b'/');
    for &b in bytes {
        if name_needs_escape(b) {
            out.push(b'#');
            push_hex(b, out);
        } else {
            out.push(b);
        }
    }
}

pub(crate) fn write_literal_string(bytes: &[u8], out: &mut Vec<u8>) {
    out.push(b'(');
    for &b in bytes {
        match b {
            b'\\' | b'(' | b')' => {
                out.push(b'\\');
                out.push(b);
            }
            b'\r' => out.extend_from_slice(b"\\r"),
            _ => out.push(b),
        }
    }
    out.push(b')');
}

fn write_string(s: &PdfString, out: &mut Vec<u8>) {
    match s.format {
        StringFormat::Literal => write_literal_string(&s.bytes, out),
        StringFormat::Hex => {
            out.push(b'<');
            for &b in &s.bytes {
                push_hex(b, out);
            }
            out.push(b'>');
        }
    }
}

fn write_dict(d: &Dict, out: &mut Vec<u8>) {
    out.extend_from_slice(b"<<");
    for (k, v) in d.iter() {
        out.push(b' ');
        write_name(k.as_bytes(), out);
        out.push(b' ');
        v.write_to(out);
    }
    out.extend_from_slice(b" >>");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ser(o: &Object) -> String {
        String::from_utf8_lossy(&o.to_bytes()).into_owned()
    }

    /// A dictionary as a plain list of its entries: what [`Dict`] must agree with, indexed or not.
    #[derive(Default)]
    struct Plain(Vec<(String, i64)>);

    impl Plain {
        fn insert(&mut self, key: &str, value: i64) {
            match self.0.iter_mut().find(|(k, _)| k == key) {
                Some(slot) => slot.1 = value,
                None => self.0.push((key.to_owned(), value)),
            }
        }

        fn remove(&mut self, key: &str) -> Option<i64> {
            let at = self.0.iter().position(|(k, _)| k == key)?;
            Some(self.0.remove(at).1)
        }
    }

    /// Where `dict` and `plain` disagree after step `step`, in its entries or a lookup of `keys`.
    fn disagreement(dict: &Dict, plain: &Plain, keys: usize, step: &str) -> Option<String> {
        let entries: Vec<(String, i64)> = dict
            .iter()
            .map(|(k, v)| {
                (
                    String::from_utf8_lossy(&k.0).into_owned(),
                    v.as_int().unwrap_or(i64::MIN),
                )
            })
            .collect();
        if entries != plain.0 {
            return Some(format!("{step}: entries {entries:?}"));
        }
        (0..=keys)
            .map(|k| format!("K{k}"))
            .find(|key| {
                let want = plain.0.iter().find(|(k, _)| k == key).map(|(_, v)| *v);
                dict.get(key).and_then(Object::as_int) != want || dict.contains_key(key) != want.is_some()
            })
            .map(|key| format!("{step}: lookup of {key}"))
    }

    #[test]
    fn a_dictionary_should_agree_with_a_plain_list_of_its_entries_either_side_of_its_index() {
        let mut found = Vec::new();
        for keys in [1_usize, 31, 32, 33, 64, 200] {
            let (mut dict, mut plain) = (Dict::new(), Plain::default());
            for step in 0..keys * 3 {
                // Keys come back in a scattered order, so most steps after the first pass replace one.
                let key = format!("K{}", (step * 7) % (keys + 1));
                let value = i64::try_from(step).unwrap_or(i64::MAX);
                dict.insert(key.as_str(), value);
                plain.insert(&key, value);
                if step % 5 == 4 {
                    let gone = format!("K{}", step % (keys + 1));
                    if dict.remove(&gone).and_then(|o| o.as_int()) != plain.remove(&gone) {
                        found.push(format!("{keys} keys, step {step}: removing {gone}"));
                    }
                }
                found.extend(disagreement(&dict, &plain, keys, &format!("{keys} keys, step {step}")));
            }
        }
        assert_eq!(found, Vec::<String>::new());
    }

    #[test]
    fn number_writes_integral_values_as_integers() {
        assert_eq!(
            (Object::number(612.0), Object::number(0.5), Object::number(-3.0)),
            (Object::Integer(612), Object::Real(0.5), Object::Integer(-3))
        );
    }

    #[test]
    fn number_writes_a_non_finite_value_as_zero() {
        assert_eq!(
            [f64::NAN, f64::INFINITY].map(Object::number),
            [Object::Integer(0), Object::Integer(0)]
        );
    }

    #[test]
    fn rounded_leaves_a_huge_value_as_it_is() {
        assert_eq!(Object::rounded(1e300, 15), Object::Real(1e300));
    }

    #[test]
    fn rounded_to_no_decimals_is_the_nearest_integer() {
        assert_eq!(
            (Object::rounded(95.5, 0), Object::rounded(-292.6, 0)),
            (Object::Integer(96), Object::Integer(-293))
        );
    }

    #[test]
    fn rounded_rounds_then_writes_a_whole_result_as_an_integer() {
        assert_eq!(
            (
                Object::rounded(-12.004, 2),
                Object::rounded(-12.345, 2),
                Object::rounded(600.098, 3)
            ),
            (Object::Integer(-12), Object::Real(-12.35), Object::Real(600.098))
        );
    }

    #[test]
    fn format_real_trims_trailing_zeros() {
        assert_eq!(format_real(0.5), "0.5");
    }

    #[test]
    fn format_real_drops_trailing_dot_for_whole_numbers() {
        assert_eq!(format_real(1.0), "1");
    }

    #[test]
    fn format_real_keeps_sign_of_negative_fraction() {
        assert_eq!(format_real(-0.25), "-0.25");
    }

    #[test]
    fn format_real_turns_negative_zero_into_zero() {
        assert_eq!(format_real(-0.0), "0");
    }

    #[test]
    fn format_real_turns_tiny_negative_rounding_to_zero_into_zero() {
        assert_eq!(format_real(-0.000_000_1), "0");
    }

    #[test]
    fn format_real_never_uses_an_exponent() {
        assert_eq!(format_real(1e20), "100000000000000000000");
    }

    #[test]
    fn format_real_rounds_exact_tie_half_to_even() {
        // 2^-7 = 0.0078125 is exactly representable: a true tie at 6 decimals.
        assert_eq!(format_real(0.007_812_5), "0.007812");
    }

    #[test]
    fn format_real_rounds_to_six_digits() {
        assert_eq!(format_real(1.0 / 3.0), "0.333333");
    }

    #[test]
    fn name_escapes_delimiters_space_and_hash() {
        assert_eq!(
            ser(&Object::Name(Name::new(&b"a b#(c)/%"[..]))),
            "/a#20b#23#28c#29#2F#25"
        );
    }

    #[test]
    fn name_escapes_non_ascii_with_uppercase_hex() {
        assert_eq!(ser(&Object::Name(Name::new(vec![0xE9, b'x']))), "/#E9x");
    }

    #[test]
    fn literal_string_escapes_parens_backslash_and_cr() {
        assert_eq!(
            ser(&PdfString::literal(&b"a(b)c\\d\re\n"[..]).into()),
            "(a\\(b\\)c\\\\d\\re\n)"
        );
    }

    #[test]
    fn hex_string_is_uppercase() {
        assert_eq!(ser(&PdfString::hex(vec![0xAB, 0x01]).into()), "<AB01>");
    }

    #[test]
    fn dict_uses_single_spaces() {
        let d: Dict = [
            ("K", Object::from(1)),
            ("K2", Object::Array(vec![Object::Null, true.into()])),
        ]
        .into_iter()
        .collect();
        assert_eq!(ser(&d.into()), "<< /K 1 /K2 [null true] >>");
    }

    #[test]
    fn empty_dict_serializes_as_double_brackets_with_space() {
        assert_eq!(ser(&Dict::new().into()), "<< >>");
    }

    #[test]
    fn stream_appends_length_last_when_absent() {
        let s = Stream::new([("Type", Object::name("X"))].into_iter().collect(), b"abc".to_vec());
        assert_eq!(ser(&s.into()), "<< /Type /X /Length 3 >>\nstream\nabc\nendstream");
    }

    #[test]
    fn stream_keeps_caller_length_position() {
        let d: Dict = [("Length", Object::from(99)), ("Filter", Object::name("F"))]
            .into_iter()
            .collect();
        assert_eq!(
            ser(&Stream::new(d, b"ab".to_vec()).into()),
            "<< /Length 2 /Filter /F >>\nstream\nab\nendstream"
        );
    }

    #[test]
    fn dict_insert_keeps_existing_key_position() {
        let mut d: Dict = [("A", 1), ("B", 2)].into_iter().collect();
        d.insert("A", 3);
        assert_eq!(ser(&d.into()), "<< /A 3 /B 2 >>");
    }
}
