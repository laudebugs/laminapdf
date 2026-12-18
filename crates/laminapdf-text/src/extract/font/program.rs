//! A font's embedded program, read for the outlines of its glyphs: TrueType and OpenType through
//! skrifa, bare CFF (`/FontFile3` `/Type1C` or `/CIDFontType0C`) and Type 1 (`/FontFile`)
//! through read-fonts' PostScript readers (ISO 32000-2 §9.9, Table 124).

use std::collections::BTreeMap;

use skrifa::instance::{LocationRef, Size};
use skrifa::outline::DrawSettings;
use skrifa::raw::model::pen::ControlBoundsPen;
use skrifa::raw::ps::cff::CffFontRef;
use skrifa::raw::ps::string::Sid;
use skrifa::raw::ps::type1::Type1Font;
use skrifa::raw::types::Tag;
use skrifa::{FontRef, GlyphId, MetadataProvider};

use crate::agl;

/// The size PostScript outlines are drawn at, in pixels per em: at 1000 a coordinate is in
/// thousandths of an em, the unit glyph boxes are kept in, whatever the program's
/// `FontMatrix`.
const EM: f32 = 1000.0;

/// An embedded font program the extractor reads outlines from.
pub(super) enum Program {
    /// `/FontFile2` (TrueType), or `/FontFile3` with `/Subtype /OpenType`.
    Sfnt(Box<[u8]>),
    /// `/FontFile3` with `/Subtype /Type1C` or `/CIDFontType0C`: a bare CFF program.
    Cff(Box<[u8]>),
    /// `/FontFile`: a Type 1 program, its encrypted portion already decrypted.
    Type1(Box<Type1Font>),
}

impl std::fmt::Debug for Program {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Sfnt(bytes) => write!(f, "Sfnt({} bytes)", bytes.len()),
            Self::Cff(bytes) => write!(f, "Cff({} bytes)", bytes.len()),
            Self::Type1(font) => write!(f, "Type1({} glyphs)", font.num_glyphs()),
        }
    }
}

impl Program {
    /// The program `bytes` hold, by the descriptor key it was found under (`FontFile`,
    /// `FontFile2` or `FontFile3`) and, for `FontFile3`, the stream's `/Subtype`; `None` for a
    /// pairing Table 124 doesn't list, or a Type 1 program read-fonts can't parse.
    pub(super) fn new(key: &str, subtype: &[u8], bytes: Vec<u8>) -> Option<Self> {
        match (key, subtype) {
            ("FontFile2", _) | ("FontFile3", b"OpenType") => Some(Self::Sfnt(bytes.into())),
            ("FontFile3", b"Type1C" | b"CIDFontType0C") => Some(Self::Cff(bytes.into())),
            ("FontFile", _) => Type1Font::new(&bytes).ok().map(|font| Self::Type1(Box::new(font))),
            _ => None,
        }
    }

    /// The bytes of a TrueType or OpenType program, whose `cmap` says what text its glyphs
    /// stand for.
    pub(super) fn sfnt(&self) -> Option<&[u8]> {
        match self {
            Self::Sfnt(bytes) => Some(bytes),
            Self::Cff(_) | Self::Type1(_) => None,
        }
    }

    /// The glyph each of a simple font's 256 codes draws, from its glyph name (`names`, by
    /// code, from the font's encoding):
    /// - in an sfnt, through the name's Unicode value in the `cmap`, else the code in the
    ///   symbol range (`U+F0xx`) or as a character;
    /// - in a CFF or Type 1 program, the glyph of that name, else the one the program's own
    ///   encoding gives the code (§9.6.5.1: a symbolic font's built-in encoding).
    pub(super) fn simple_glyphs(&self, names: &[Option<Box<str>>]) -> Vec<Option<GlyphId>> {
        let name = |code: u8| names.get(usize::from(code)).and_then(|n| n.as_deref());
        match self {
            Self::Sfnt(bytes) => {
                let Ok(font) = FontRef::new(bytes) else {
                    return Vec::new();
                };
                let charmap = font.charmap();
                // The glyph the encoding names, through its Unicode value, before the code
                // read as a character or in the symbol range: a `/Differences` entry names a
                // glyph the code alone doesn't.
                let by_text = |code: u8| {
                    let text = agl::glyph_name_to_unicode(name(code)?)?;
                    let mut chars = text.chars();
                    let ch = chars.next().filter(|_| chars.next().is_none())?;
                    charmap.map(u32::from(ch))
                };
                (0..=255u8)
                    .map(|code| {
                        by_text(code)
                            .or_else(|| charmap.map(0xF000 + u32::from(code)))
                            .or_else(|| charmap.map(u32::from(code)))
                    })
                    .collect()
            }
            Self::Cff(bytes) => {
                let Ok(font) = CffFontRef::new(bytes, 0, None) else {
                    return Vec::new();
                };
                let by_name: BTreeMap<&[u8], GlyphId> = font
                    .charset()
                    .into_iter()
                    .flat_map(|charset| charset.iter())
                    .filter_map(|(gid, sid)| Some((font.string(sid)?, gid)))
                    .collect();
                let encoding = font.encoding();
                (0..=255u8)
                    .map(|code| {
                        name(code)
                            .and_then(|n| by_name.get(n.as_bytes()).copied())
                            .or_else(|| encoding.as_ref()?.map(code))
                    })
                    .collect()
            }
            Self::Type1(font) => {
                let by_name: BTreeMap<&str, GlyphId> = font.glyph_names().map(|(gid, n)| (n, gid)).collect();
                let encoding = font.encoding();
                (0..=255u8)
                    .map(|code| {
                        name(code)
                            .and_then(|n| by_name.get(n).copied())
                            .or_else(|| encoding.as_ref()?.map(code))
                    })
                    .collect()
            }
        }
    }

    /// The glyph a CIDFont shows for `cid` (§9.7.4.2): through `/CIDToGIDMap` (`map`, `None`
    /// for the identity) in a `CIDFontType2`; in a `CIDFontType0`, through the CFF's charset
    /// when its Top DICT is CID-keyed, else the CID itself.
    pub(super) fn cid_glyph(&self, cid: u32, map: Option<&[u16]>) -> Option<GlyphId> {
        if let Some(map) = map {
            let gid = *map.get(usize::try_from(cid).ok()?)?;
            return Some(GlyphId::new(u32::from(gid)));
        }
        let cff = match self {
            Self::Cff(bytes) => Some(&bytes[..]),
            // An OpenType program's CFF table, if it has outlines of that kind.
            Self::Sfnt(bytes) => FontRef::new(bytes)
                .ok()
                .and_then(|font| font.table_data(Tag::new(b"CFF ")))
                .map(|data| data.as_bytes()),
            Self::Type1(_) => None,
        };
        let keyed = cff
            .and_then(|data| CffFontRef::new(data, 0, None).ok())
            .filter(CffFontRef::is_cid);
        match keyed {
            Some(font) => font.charset()?.glyph_id(Sid::new(u16::try_from(cid).ok()?)).ok(),
            None => Some(GlyphId::new(cid)),
        }
    }

    /// The box around `gid`'s outline in thousandths of an em (`[x_min, y_min, x_max,
    /// y_max]`): the least and greatest coordinates of its points, curve control points
    /// included, so it may be a little larger than the ink but never smaller. `None` for a
    /// glyph with no outline (a space) or one the program can't draw.
    pub(super) fn ink(&self, gid: GlyphId) -> Option<[f64; 4]> {
        let mut pen = ControlBoundsPen::new();
        match self {
            Self::Sfnt(bytes) => {
                let font = FontRef::new(bytes).ok()?;
                // An sfnt that states no em can't be scaled to one.
                if font.metrics(Size::unscaled(), LocationRef::default()).units_per_em == 0 {
                    return None;
                }
                font.outline_glyphs()
                    .get(gid)?
                    .draw(DrawSettings::unhinted(Size::new(EM), LocationRef::default()), &mut pen)
                    .ok()?;
            }
            Self::Cff(bytes) => {
                let font = CffFontRef::new(bytes, 0, None).ok()?;
                let subfont = font.subfont(font.subfont_index(gid)?, &[]).ok()?;
                font.draw(&subfont, gid, &[], Some(EM), &mut pen).ok()?;
            }
            Self::Type1(font) => {
                font.draw(gid, Some(EM), &mut pen).ok()?;
            }
        }
        let bounds = pen.bounding_box()?;
        Some([bounds.x_min, bounds.y_min, bounds.x_max, bounds.y_max].map(f64::from))
    }
}
