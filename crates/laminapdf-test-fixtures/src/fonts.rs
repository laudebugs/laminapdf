//! Font programs for tests: a Type 1 program written from rectangles, and a table read out of
//! an sfnt (the `CFF ` table of an OpenType font is a bare CFF program).

use std::fmt::Write as _;

/// One glyph of [`type1_program`]: its name, advance width and the rectangle it fills,
/// `[x_min, y_min, x_max, y_max]`, all in thousandths of an em.
pub struct Type1Glyph<'a> {
    /// The glyph name (`f`).
    pub name: &'a str,
    /// The advance width.
    pub advance: i32,
    /// The rectangle the glyph fills.
    pub ink: [i32; 4],
}

/// A Type 1 font program as a PDF's `/FontFile` holds it (Adobe Type 1 Font Format, chapters
/// 2, 6 and 7): the clear-text part, then the `eexec`-encrypted private part in binary, and no
/// trailer of zeros. Its glyphs are `glyphs`, each one rectangle. Its built-in encoding is
/// `/StandardEncoding` when `encoding` is empty, else just `encoding`'s codes and names.
/// Returns the program and its `/Length1` and `/Length2`.
#[must_use]
pub fn type1_program(name: &str, glyphs: &[Type1Glyph<'_>], encoding: &[(u8, &str)]) -> (Vec<u8>, usize, usize) {
    let encoding = if encoding.is_empty() {
        "/Encoding StandardEncoding def".to_owned()
    } else {
        let entries = encoding.iter().fold(String::new(), |mut entries, (code, name)| {
            let _ = writeln!(entries, "dup {code} /{name} put");
            entries
        });
        format!("/Encoding 256 array\n0 1 255 {{1 index exch /.notdef put}} for\n{entries}readonly def")
    };
    let clear = format!(
        "%!PS-AdobeFont-1.0: {name} 001.000\n11 dict begin\n/FontName /{name} def\n/FontType 1 def\n\
         /PaintType 0 def\n/FontMatrix [0.001 0 0 0.001 0 0] readonly def\n/FontBBox {{-500 -500 1500 1500}} readonly def\n\
         {encoding}\ncurrentdict end\ncurrentfile eexec\n"
    );
    // `lenIV -1`: the charstrings are written unencrypted, which the format allows.
    let mut private = b"dup /Private 8 dict dup begin\n/RD {string currentfile exch readstring pop} executeonly def\n\
        /ND {noaccess def} executeonly def\n/NP {noaccess put} executeonly def\n/lenIV -1 def\n/Subrs 0 array\n"
        .to_vec();
    let notdef = Type1Glyph {
        name: ".notdef",
        advance: 0,
        ink: [0; 4],
    };
    private.extend(format!("2 index /CharStrings {} dict dup begin\n", glyphs.len() + 1).into_bytes());
    for glyph in std::iter::once(&notdef).chain(glyphs) {
        let charstring = rectangle(glyph);
        private.extend(format!("/{} {} RD ", glyph.name, charstring.len()).into_bytes());
        private.extend(charstring);
        private.extend(b" ND\n");
    }
    private.extend(
        b"end\nend\nreadonly put\nnoaccess put\ndup /FontName get exch definefont pop\nmark currentfile closefile\n",
    );
    let encrypted = eexec(&private);
    let (length1, length2) = (clear.len(), encrypted.len());
    let mut program = clear.into_bytes();
    program.extend(encrypted);
    (program, length1, length2)
}

/// A glyph's charstring: `hsbw` with the rectangle's left edge as the side bearing, then the
/// rectangle (none for an empty one) and `endchar`.
fn rectangle(glyph: &Type1Glyph<'_>) -> Vec<u8> {
    const HSBW: u8 = 13;
    const RMOVETO: u8 = 21;
    const RLINETO: u8 = 5;
    const CLOSEPATH: u8 = 9;
    const ENDCHAR: u8 = 14;
    let [x0, y0, x1, y1] = glyph.ink;
    let mut out = Vec::new();
    number(&mut out, x0);
    number(&mut out, glyph.advance);
    out.push(HSBW);
    if x1 > x0 && y1 > y0 {
        // `hsbw` leaves the point at (x0, 0).
        for (dx, dy, op) in [
            (0, y0, RMOVETO),
            (x1 - x0, 0, RLINETO),
            (0, y1 - y0, RLINETO),
            (x0 - x1, 0, RLINETO),
        ] {
            number(&mut out, dx);
            number(&mut out, dy);
            out.push(op);
        }
        out.push(CLOSEPATH);
    }
    out.push(ENDCHAR);
    out
}

/// A charstring number (Type 1 Font Format §6.2).
fn number(out: &mut Vec<u8>, v: i32) {
    match v {
        -107..=107 => out.push(u8::try_from(v + 139).unwrap()),
        108..=1131 => {
            let v = v - 108;
            out.extend([u8::try_from(v / 256 + 247).unwrap(), u8::try_from(v % 256).unwrap()]);
        }
        -1131..=-108 => {
            let v = -v - 108;
            out.extend([u8::try_from(v / 256 + 251).unwrap(), u8::try_from(v % 256).unwrap()]);
        }
        _ => {
            out.push(255);
            out.extend(v.to_be_bytes());
        }
    }
}

/// `eexec` encryption (Type 1 Font Format §7.1), with four leading zero bytes.
fn eexec(plain: &[u8]) -> Vec<u8> {
    let mut r: u16 = 55665;
    [0u8; 4]
        .iter()
        .chain(plain)
        .map(|&p| {
            let c = p ^ u8::try_from(r >> 8).unwrap();
            r = u16::from(c).wrapping_add(r).wrapping_mul(52845).wrapping_add(22719);
            c
        })
        .collect()
}

/// The table tagged `tag` of the sfnt `font` (TrueType or OpenType), from its table directory.
///
/// # Panics
///
/// When `font` has no such table.
#[must_use]
pub fn sfnt_table(font: &[u8], tag: &[u8; 4]) -> Vec<u8> {
    let read = |at: usize, len: usize| &font[at..at + len];
    let u32_at = |at: usize| usize::try_from(u32::from_be_bytes(read(at, 4).try_into().unwrap())).unwrap();
    let count = usize::from(u16::from_be_bytes(read(4, 2).try_into().unwrap()));
    let record = (0..count)
        .map(|i| 12 + 16 * i)
        .find(|&record| read(record, 4) == tag)
        .unwrap_or_else(|| panic!("no {} table", String::from_utf8_lossy(tag)));
    read(u32_at(record + 8), u32_at(record + 12)).to_vec()
}
