//! Simple fonts (Type 1, TrueType, Type 3): one-byte codes, the encoding with its `/Differences`,
//! the standard 14 and the program's own glyph names.

use std::collections::BTreeMap;

use laminapdf_cos::Result;
use laminapdf_model::SimpleEncoding;
use laminapdf_syntax::{Dict, Object};
use skrifa::instance::{LocationRef, Size};
use skrifa::outline::{DrawSettings, OutlinePen};
use skrifa::{FontRef, GlyphId, MetadataProvider};

use super::{Reader, extent, whole};
use crate::extract::cmap::Code;
use crate::{Encoding, Standard14, agl};

/// Type 1, `MMType1`, TrueType and Type 3 fonts: one byte per code.
#[derive(Debug)]
pub(super) struct Simple {
    /// Glyph names by code, from the encoding.
    pub(super) names: Vec<Option<Box<str>>>,
    /// Widths by code, in thousandths of text space (Type 3 widths already through
    /// `/FontMatrix`).
    pub(super) widths: Vec<f64>,
    /// For each code, whether the font states its width: in `/Widths`, through the descriptor's
    /// `/MissingWidth`, or a standard 14 font's metrics. A width no rule gives is 0 here, while
    /// a viewer takes the program's own.
    pub(super) widths_known: Vec<bool>,
    pub(super) zapf: bool,
    /// Code → text from the embedded font's `cmap` (for codes the names don't map).
    pub(super) program: BTreeMap<u8, char>,
    /// Ascent and descent, thousandths of text space.
    pub(super) extent: (f64, f64),
    /// Each code's own box in thousandths of text space: a Type 3 glyph's
    /// ([`type3::glyph_box`](super::type3::glyph_box)), an embedded program's outline bounds
    /// ([`outline_box`]); empty for a font with neither.
    pub(super) ink: Vec<Option<[f64; 4]>>,
}

/// The text each glyph of an sfnt program stands for, from its Unicode `cmap` (lowest code
/// point per glyph; private-use symbol codes `U+F0xx` are left out).
pub(super) fn glyph_text(program: &[u8]) -> BTreeMap<u32, char> {
    let mut out = BTreeMap::new();
    let Ok(font) = FontRef::new(program) else { return out };
    for (code_point, gid) in font.charmap().mappings() {
        if (0xF000..=0xF0FF).contains(&code_point) {
            continue;
        }
        if let Some(ch) = char::from_u32(code_point) {
            out.entry(gid.to_u32()).or_insert(ch);
        }
    }
    out
}

/// The box around a glyph's outline in thousandths of text space: the least and greatest
/// coordinates of its points, curve control points included, so the box may be a little larger
/// than the ink but never smaller. `None` for a glyph with no outline (a space) or one the
/// program can't draw.
pub(super) fn outline_box(font: &FontRef<'_>, gid: GlyphId) -> Option<[f64; 4]> {
    #[derive(Default)]
    struct Bounds(Option<[f32; 4]>);
    impl Bounds {
        fn add(&mut self, x: f32, y: f32) {
            self.0 = Some(match self.0 {
                Some([x0, y0, x1, y1]) => [x0.min(x), y0.min(y), x1.max(x), y1.max(y)],
                None => [x, y, x, y],
            });
        }
    }
    impl OutlinePen for Bounds {
        fn move_to(&mut self, x: f32, y: f32) {
            self.add(x, y);
        }
        fn line_to(&mut self, x: f32, y: f32) {
            self.add(x, y);
        }
        fn quad_to(&mut self, cx0: f32, cy0: f32, x: f32, y: f32) {
            self.add(cx0, cy0);
            self.add(x, y);
        }
        fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
            self.add(cx0, cy0);
            self.add(cx1, cy1);
            self.add(x, y);
        }
        fn close(&mut self) {}
    }
    let outline = font.outline_glyphs().get(gid)?;
    let mut bounds = Bounds::default();
    outline
        .draw(
            DrawSettings::unhinted(Size::unscaled(), LocationRef::default()),
            &mut bounds,
        )
        .ok()?;
    let em = f64::from(font.metrics(Size::unscaled(), LocationRef::default()).units_per_em);
    let [x0, y0, x1, y1] = bounds.0?.map(f64::from);
    (em > 0.0).then(|| [x0, y0, x1, y1].map(|v| v * 1000.0 / em))
}

/// The standard 14 font a `/BaseFont` names, its subset tag dropped, with the common aliases
/// (`Arial` → Helvetica, `TimesNewRoman` → Times, `CourierNew` → Courier) readers apply.
pub(super) fn standard_font(base_font: &[u8]) -> Option<Standard14> {
    let name = std::str::from_utf8(base_font).ok()?;
    let name = match name.split_once('+') {
        Some((tag, rest)) if tag.len() == 6 => rest,
        _ => name,
    };
    if let Some(font) = Standard14::from_base_font(name) {
        return Some(font);
    }
    let (family, style) = name.split_once([',', '-']).unwrap_or((name, ""));
    let bold = style.contains("Bold");
    let italic = style.contains("Italic") || style.contains("Oblique");
    let base = match family {
        "Arial" | "ArialMT" | "Helvetica" => "Helvetica",
        "TimesNewRoman" | "TimesNewRomanPS" | "TimesNewRomanPSMT" | "Times" => "Times",
        "CourierNew" | "CourierNewPSMT" | "Courier" => "Courier",
        "Symbol" => return Some(Standard14::Symbol),
        _ => return None,
    };
    let full = match (base, bold, italic) {
        ("Times", false, false) => "Times-Roman".to_owned(),
        ("Times", true, false) => "Times-Bold".to_owned(),
        ("Times", false, true) => "Times-Italic".to_owned(),
        ("Times", true, true) => "Times-BoldItalic".to_owned(),
        (b, false, false) => b.to_owned(),
        (b, true, false) => format!("{b}-Bold"),
        (b, false, true) => format!("{b}-Oblique"),
        (b, true, true) => format!("{b}-BoldOblique"),
    };
    Standard14::from_base_font(&full)
}

pub(super) fn fixed(bytes: &[u8], len: usize) -> Option<(Code, usize)> {
    let len = len.min(bytes.len());
    Some((crate::extract::cmap::code_of(bytes.get(..len)?)?, len))
}

impl Simple {
    pub(super) fn load(reader: &mut Reader<'_>, dict: &Dict) -> Result<Self> {
        let base_font = reader.name(dict, "BaseFont")?;
        let standard = standard_font(&base_font);
        let descriptor = reader.dict(dict, "FontDescriptor")?;
        let flags = match &descriptor {
            Some(d) => reader.number(d, "Flags")?.and_then(whole).unwrap_or(0),
            None => 0,
        };
        // Bit 3 (value 4): symbolic (§9.8.2, Table 121).
        let symbolic = flags & 4 != 0;
        let program = reader.program(descriptor.as_ref())?;
        let type3 = reader.name(dict, "Subtype")? == b"Type3";

        // The base encoding: the named one, else the standard 14 font's built-in one, else
        // StandardEncoding for a nonsymbolic font (§9.6.5.1); a symbolic font's built-in
        // encoding is in its program, which is not read.
        let declared = SimpleEncoding::read(dict, |o| reader.resolve(o))?;
        let named = |name: &[u8], reader: &mut Reader<'_>| match Encoding::from_pdf_name(name) {
            Ok(e) => Some(e),
            Err(_) if name == b"StandardEncoding" => Some(Encoding::Standard),
            Err(_) => {
                reader.issues.font = true;
                None
            }
        };
        let builtin = standard
            .map(Standard14::builtin_encoding)
            .or((!symbolic && !type3).then_some(Encoding::Standard));
        reader.issues.font |= declared.malformed;
        let base = match &declared.base {
            Some(name) => named(name, reader),
            None => None,
        }
        .or(builtin);
        let differences = declared.differences;
        let mut glyph_names: Vec<Option<Box<str>>> = (0..=255u8)
            .map(|code| base.and_then(|e| e.glyph_name(code)).map(Into::into))
            .collect();
        if let Some(differences) = differences {
            apply_differences(reader, &differences, &mut glyph_names);
        }

        let (widths, widths_known) = Self::widths(reader, dict, descriptor.as_ref(), &glyph_names, standard, type3)?;
        let (program, outlines) = program.map_or_else(
            || (BTreeMap::new(), Vec::new()),
            |bytes| {
                let by_glyph = glyph_text(&bytes);
                let Ok(font) = FontRef::new(&bytes) else {
                    return (BTreeMap::new(), Vec::new());
                };
                let charmap = font.charmap();
                // The glyph the encoding names, through its Unicode value, before the code read
                // as a character or in the symbol range: a `/Differences` entry names a glyph
                // the code alone doesn't.
                let named = |code: u8| {
                    let name = glyph_names.get(usize::from(code))?.as_deref()?;
                    let text = agl::glyph_name_to_unicode(name)?;
                    let mut chars = text.chars();
                    let ch = chars.next().filter(|_| chars.next().is_none())?;
                    charmap.map(u32::from(ch))
                };
                let gids: Vec<Option<GlyphId>> = (0..=255u8)
                    .map(|code| {
                        named(code)
                            .or_else(|| charmap.map(0xF000 + u32::from(code)))
                            .or_else(|| charmap.map(u32::from(code)))
                    })
                    .collect();
                let text = gids
                    .iter()
                    .enumerate()
                    .filter_map(|(code, gid)| Some((u8::try_from(code).ok()?, *by_glyph.get(&gid.as_ref()?.to_u32())?)))
                    .collect();
                let boxes = gids.iter().map(|gid| gid.and_then(|g| outline_box(&font, g))).collect();
                (text, boxes)
            },
        );
        let extent = extent(reader, dict, descriptor.as_ref(), standard)?;
        let ink = if type3 {
            Self::type3_boxes(reader, dict, &glyph_names)?
        } else {
            outlines
        };
        Ok(Self {
            names: glyph_names,
            widths,
            widths_known,
            zapf: standard == Some(Standard14::ZapfDingbats),
            program,
            extent,
            ink,
        })
    }

    /// Each code's glyph box, from the procedure its glyph name names in `/CharProcs`, with
    /// what a `Do` draws read from the font's `/Resources`.
    fn type3_boxes(reader: &mut Reader<'_>, dict: &Dict, names: &[Option<Box<str>>]) -> Result<Vec<Option<[f64; 4]>>> {
        let matrix = match reader.get(dict, "FontMatrix")? {
            Some(m) => reader.numbers(&m)?,
            None => Vec::new(),
        };
        let matrix = laminapdf_model::Matrix::from_slice(&matrix)
            .unwrap_or_else(|| laminapdf_model::Matrix::scale(0.001, 0.001));
        let Some(procs) = reader.dict(dict, "CharProcs")? else {
            return Ok(Vec::new());
        };
        let xobjects = Self::type3_xobjects(reader, dict)?;
        let lookup = |name: &[u8]| xobjects.iter().find(|(n, _)| n.as_slice() == name).map(|(_, b)| *b);
        let mut boxes = Vec::with_capacity(names.len());
        for name in names {
            let found = match name.as_deref().and_then(|n| procs.get(n)) {
                Some(value) => match reader.resolve(value)? {
                    Some(object) => reader.stream(&object)?,
                    None => None,
                },
                None => None,
            };
            boxes.push(
                found
                    .as_deref()
                    .and_then(|p| super::type3::glyph_box(p, &lookup))
                    .map(|b| super::type3::in_text_space(b, &matrix)),
            );
        }
        Ok(boxes)
    }

    /// The XObjects a Type 3 font's `/Resources` names, each an image or a form with its box.
    fn type3_xobjects(reader: &mut Reader<'_>, dict: &Dict) -> Result<Vec<(Vec<u8>, super::type3::XObjectBox)>> {
        use super::type3::XObjectBox;
        let Some(resources) = reader.dict(dict, "Resources")? else {
            return Ok(Vec::new());
        };
        let Some(xobjects) = reader.dict(&resources, "XObject")? else {
            return Ok(Vec::new());
        };
        let mut out = Vec::new();
        for (name, value) in xobjects.iter() {
            let Some(object) = reader.resolve(value)? else { continue };
            let Object::Stream(stream) = &*object else { continue };
            let subtype = reader.name(&stream.dict, "Subtype")?;
            let found = match subtype.as_slice() {
                b"Image" => Some(XObjectBox::Image),
                b"Form" => {
                    let bbox = match reader.get(&stream.dict, "BBox")? {
                        Some(b) => reader.numbers(&b)?,
                        None => Vec::new(),
                    };
                    let m = match reader.get(&stream.dict, "Matrix")? {
                        Some(m) => reader.numbers(&m)?,
                        None => Vec::new(),
                    };
                    let m = laminapdf_model::Matrix::from_slice(&m).unwrap_or(laminapdf_model::Matrix::IDENTITY);
                    match bbox[..] {
                        [x0, y0, x1, y1] => Some(XObjectBox::Form([x0.min(x1), y0.min(y1), x0.max(x1), y0.max(y1)], m)),
                        _ => None,
                    }
                }
                _ => None,
            };
            if let Some(found) = found {
                out.push((name.as_bytes().to_vec(), found));
            }
        }
        Ok(out)
    }

    pub(super) fn widths(
        reader: &mut Reader<'_>,
        dict: &Dict,
        descriptor: Option<&Dict>,
        names: &[Option<Box<str>>],
        standard: Option<Standard14>,
        type3: bool,
    ) -> Result<(Vec<f64>, Vec<bool>)> {
        let stated_missing = match descriptor {
            Some(d) => reader.number(d, "MissingWidth")?,
            None => None,
        };
        let missing = stated_missing.unwrap_or(0.0);
        // Type 3 widths are in glyph space: `/FontMatrix` maps them to text space (§9.6.4).
        let scale = if type3 {
            let matrix = match reader.get(dict, "FontMatrix")? {
                Some(m) => reader.numbers(&m)?,
                None => Vec::new(),
            };
            matrix.first().copied().unwrap_or(0.001) * 1000.0
        } else {
            1.0
        };
        let first = reader.number(dict, "FirstChar")?;
        let listed = reader.get(dict, "Widths")?;
        // §9.6.2.1: codes outside `/Widths` take `/MissingWidth`; only a font without
        // `/Widths` (a standard 14 font written by name) takes the AFM widths.
        let afm = if listed.is_none() { standard } else { None };
        let mut known = vec![stated_missing.is_some(); 256];
        let mut widths: Vec<f64> = (0..256)
            .map(|code| {
                let name = names.get(code).and_then(Option::as_deref);
                match (afm, name) {
                    (Some(font), Some(name)) => match font.width(name) {
                        Some(w) => {
                            if let Some(slot) = known.get_mut(code) {
                                *slot = true;
                            }
                            f64::from(w)
                        }
                        None => missing,
                    },
                    _ => missing,
                }
            })
            .collect();
        if let (Some(first), Some(list)) = (first, listed) {
            // A slot that isn't a number keeps its place (with the missing width), so the
            // widths after it stay with their codes; where the font is drawn is then a guess.
            let (list, flawed) = reader.numbers_kept(&list, missing)?;
            reader.issues.placement |= flawed;
            let first = whole(first).and_then(|n| usize::try_from(n).ok()).unwrap_or(0);
            for (i, w) in list.into_iter().enumerate() {
                let at = first.saturating_add(i);
                if let Some(slot) = widths.get_mut(at) {
                    *slot = w * scale;
                }
                if let Some(slot) = known.get_mut(at) {
                    *slot = true;
                }
            }
        }
        Ok((widths, known))
    }

    pub(super) fn unicode(&self, code: Code) -> Option<String> {
        let index = usize::try_from(code.value).ok()?;
        if let Some(name) = self.names.get(index).and_then(Option::as_deref) {
            let text = if self.zapf {
                agl::zapf_dingbats_to_unicode(name)
            } else {
                agl::glyph_name_to_unicode(name)
            };
            if text.is_some() {
                return text;
            }
        }
        let code = u8::try_from(code.value).ok()?;
        self.program.get(&code).map(char::to_string)
    }
}

/// `/Differences [code /name /name … code /name …]` (§9.6.5.1).
fn apply_differences(reader: &mut Reader<'_>, differences: &Object, names: &mut [Option<Box<str>>]) {
    let Some(items) = differences.as_array() else {
        reader.issues.font = true;
        return;
    };
    let mut code: Option<usize> = None;
    for item in items {
        match item {
            Object::Integer(n) => code = usize::try_from(*n).ok(),
            Object::Name(name) => {
                if let Some(c) = code {
                    if let (Some(slot), Ok(name)) = (names.get_mut(c), std::str::from_utf8(&name.0)) {
                        *slot = Some(name.into());
                    }
                    code = Some(c + 1);
                } else {
                    reader.issues.font = true;
                }
            }
            _ => reader.issues.font = true,
        }
    }
}
