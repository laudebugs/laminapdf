//! Text extraction, read side (ISO 32000-2 §9.4–9.10, §14.6, §14.9.4; research 03 §2.6,
//! §3–5, §8.1): a page's text-showing operators to glyphs with the text each stands for, their
//! boxes in page space, and runs of them.
//!
//! [`TextExtractor`] documents how; this module holds it, its font cache and its runs.

mod cmap;
mod encode;
mod font;
mod runs;

pub use cmap::{Code, to_unicode_coverage};
pub use encode::{EncodedGlyph, FontEncoder};
pub use runs::{PageTextRun, TextLine, is_right_to_left};

use std::sync::Arc;

use laminapdf_content::{
    FormXObject, GraphicsState, ImageDraw, MarkedContent, Matrix, Op, PathPaint, PathSegment, ShadingPaint,
    TextAdvance, TextItem, TextShow, Visitor,
};
use laminapdf_cos::{Error, Result, Warning, absent_if_malformed};
use laminapdf_model::{PageFrame, PointPt, RectPt, UserSpacePoint};
use laminapdf_syntax::{ObjRef, Object};

use font::FontCache;

/// A vector `(dx, dy)` in raw user space (y up; ADR 0027 keeps raw user space in
/// `UserSpace…` types).
///
/// Added in 0.2.0.
pub type UserSpaceVector = (f64, f64);

/// A glyph's box in page space: the baseline's start and end, then the top's end and start.
/// For unrotated horizontal text that is bottom-left, bottom-right, top-right, top-left.
///
/// Added in 0.2.0.
pub type Quad = [PointPt; 4];

/// One shown glyph.
///
/// Added in 0.2.0.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent facts about one glyph, each read on its own"
)]
pub struct Glyph {
    /// The text it stands for: possibly several characters (a ligature), possibly none (a
    /// glyph mapped to no text), U+FFFD when nothing maps it (`mapped` is `false`). Not
    /// replaced by `ActualText`: see the glyph's run.
    pub text: String,
    /// Whether a rule mapped the code (else `text` is U+FFFD).
    pub mapped: bool,
    /// The character code.
    pub code: Code,
    /// The glyph origin in raw user space (the text rendering matrix's translation, §9.4.4).
    pub origin: UserSpacePoint,
    /// How far the glyph moved the pen (with `Tc`, `Tw` and `Th`): a vector in raw user space,
    /// y up, unlike [`Glyph::quad`] (page space, y down).
    pub advance: UserSpaceVector,
    /// Its horizontal displacement `w0` (§9.4.4), in thousandths of text space: how far it
    /// moves the pen at a font size of 1, before `Tc`, `Tw` and `Th`. What a content edit
    /// rewrites the glyph with.
    ///
    /// Added in 0.9.0.
    pub width: f64,
    /// The glyph's box in page space.
    pub quad: Quad,
    /// The glyph's own drawing box in page space, where the font gives one per glyph: a Type 3
    /// glyph's `d1` box, else the box its procedure draws; for an embedded program (TrueType,
    /// OpenType, Type 1 or bare CFF), the box around its outline's points; for a standard 14
    /// font that isn't embedded, the glyph's box in its AFM metrics. It can reach past
    /// [`Glyph::quad`] (an italic overhang, an accent). `None` for other fonts, such as a
    /// non-embedded font outside the standard 14, whose glyphs are bounded by their quad here,
    /// and for a glyph with no outline.
    ///
    /// Added in 0.9.0.
    pub ink: Option<Quad>,
    /// Whether where a viewer draws the glyph, or how wide, can't be told from its font: the
    /// font states no width for it though it stands for visible text (a simple font without
    /// `/Widths` for the code or a `/MissingWidth`, not one of the standard 14), or the font's
    /// codes or widths couldn't be read whole (a CMap that isn't bundled or has entries skipped,
    /// a Type 0 font without its CIDFont). A width of 0 the font states is placed as written,
    /// and so is a combining mark, a format character or a space whatever its width.
    ///
    /// Added in 0.9.0.
    pub unplaced: bool,
    /// The size the glyph is drawn at in user space: `Tfs` scaled by the text and current
    /// transformation matrices.
    pub size: f64,
    /// Whether the font writes vertically.
    pub vertical: bool,
    /// The font's object, when the font dictionary is indirect.
    pub font: Option<ObjRef>,
    /// The font's `/BaseFont`.
    pub font_name: Arc<str>,
    /// The innermost marked-content identifier around the glyph (`/MCID`, §14.7.5).
    pub mcid: Option<i64>,
    /// The `ActualText` span the glyph is in: an index into [`PageText::actual_texts`].
    pub actual_text: Option<usize>,
    /// Drawn in text rendering mode 3 or 7: neither filled nor stroked (OCR layers).
    pub invisible: bool,
    /// Inside marked content tagged `Artifact` (§14.8.2.2): page furniture such as running
    /// headers, page numbers and decoration, not part of the document's content.
    pub artifact: bool,
    /// The clip's bounding box when the glyph was shown, in page space (§8.5.4; a box, not
    /// the clip path); `None` when nothing clipped.
    pub clip: Option<RectPt>,
    /// The colour the glyph is painted in, as approximate RGB in [0, 1]: the fill colour, the
    /// stroke colour for stroked-only text, the darker of the two for both (text rendering
    /// mode, §9.3.6). `None` for invisible text, a pattern or a colour space read no other way
    /// (for text both filled and stroked, when either colour is one), and under a blend mode
    /// other than `Normal` or a soft mask, where the colour on the page can't be told.
    pub color: Option<[f64; 3]>,
    /// How many paints the content made before this glyph, Form XObjects included: the
    /// `paint_path` calls whose [`Paint::draws`](laminapdf_content::Paint::draws) is true and
    /// the `image` and `paint_shading` calls. Anything painted with a higher count was drawn
    /// over it.
    pub paints_before: u32,
    /// Which text-showing operator drew it: the count of `Tj`, `TJ`, `'` and `"` operators the
    /// page ran before it, Form XObjects included. `laminapdf-content`'s recorder counts the
    /// same operators, which ties a glyph to the object that shows it.
    ///
    /// Added in 0.5.0.
    pub show: u32,
}

/// The text a page shows, in content order.
///
/// Added in 0.2.0.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct PageText {
    /// Every glyph, in the order the content shows them.
    pub glyphs: Vec<Glyph>,
    /// The glyphs grouped into runs, in content order.
    pub runs: Vec<PageTextRun>,
    /// The text of each `ActualText` span (`BDC` with `/ActualText`), in content order.
    pub actual_texts: Vec<String>,
    /// Glyphs no rule mapped (their text is U+FFFD).
    pub unmapped: usize,
    /// The page's frame: [`PageFrame::to_user_space`] maps a quad back to user space.
    pub frame: PageFrame,
}

impl PageText {
    /// The page's text as lines, in content order (see the module docs): runs joined, a new
    /// line where the baseline moves by more than half the size or the direction turns, a
    /// space between runs over a quarter of it apart without overlapping (after the previous
    /// one, or wholly behind it) when neither has one. Each line is trimmed; empty lines are dropped.
    ///
    /// Added in 0.2.0.
    #[must_use]
    pub fn lines(&self) -> Vec<String> {
        runs::lines(&self.glyphs, &self.runs)
    }

    /// The page's lines with the runs and glyphs each is made of, in content order: what
    /// [`PageText::lines`] joins into strings, kept with their glyph ranges so an editor can
    /// tell which glyphs a line holds. Unlike [`PageText::lines`], a line whose text is empty
    /// once trimmed is kept.
    ///
    /// Added in 0.5.0.
    #[must_use]
    pub fn text_lines(&self) -> Vec<TextLine> {
        runs::text_lines(&self.glyphs, &self.runs)
    }

    /// The same text without invisible glyphs (`Tr` 3 and 7): the drawn text only (runs
    /// regrouped, `unmapped` recounted).
    ///
    /// Added in 0.2.0.
    #[must_use]
    pub fn visible(self) -> Self {
        let glyphs: Vec<Glyph> = self.glyphs.into_iter().filter(|g| !g.invisible).collect();
        let runs = runs::runs(&glyphs, &self.actual_texts);
        let unmapped = glyphs.iter().filter(|g| !g.mapped).count();
        Self {
            glyphs,
            runs,
            actual_texts: self.actual_texts,
            unmapped,
            frame: self.frame,
        }
    }
}

/// Extracts text page by page, parsing each font once: a page's text-showing operators to
/// glyphs with the text each stands for, their boxes in page space, and runs of them
/// (ISO 32000-2 §9.4–9.10, §14.6, §14.9.4; research 03 §2.6, §3–5, §8.1).
///
/// ```
/// # fn sample() -> Vec<u8> { std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/golden/text-std14.pdf")).unwrap() }
/// use laminapdf_text::TextExtractor;
///
/// let doc = laminapdf_model::Document::open(sample(), laminapdf_cos::OpenOptions::default())?;
/// let pages = doc.pages()?;
/// let page = pages.get(0).expect("a page");
/// let text = TextExtractor::new().page(&doc, &page)?;
/// assert_eq!(text.lines().first().map(String::as_str), Some("Courier: Hello, world! 0123456789"));
/// assert_eq!(&*text.runs[0].font_name, "Courier");
/// # Ok::<(), laminapdf_cos::Error>(())
/// ```
///
/// [`TextExtractor::page`] runs the page through [`laminapdf_content::interpret_page`] and
/// decodes every shown string with its font: codes by the font's encoding or CMap, widths
/// from `/Widths`, `/W` and `/W2` (which move the text matrix, so the interpreter sees the
/// right positions across `Tj` sequences), and Unicode by ToUnicode, then encoding and glyph
/// names, then the embedded font's `cmap`.
///
/// Each [`Glyph`] keeps its code, text, origin and advance in user space, its size, and a
/// [`Quad`] in page space (ADR 0027: the displayed `CropBox`, top-left origin, y down,
/// `/Rotate` and `/UserUnit` applied; [`PageText::frame`] maps back): the glyph's width across
/// the font's ascent and descent (descriptor, `/FontBBox`, AFM, else a default), through the
/// text rendering matrix; vertical fonts place it by the `/W2` position vector. Glyphs inside
/// marked content carry the innermost MCID (§14.7.5) and the outermost `ActualText` span
/// (§14.9.4); text drawn in rendering mode 3 or 7 is `invisible` (OCR layers).
///
/// [`PageTextRun`]s group consecutive glyphs of one font, size, direction, MCID, `ActualText`
/// span and visibility that follow each other on one baseline. A run inside
/// an `ActualText` span takes the span's text (the first run of the span; later runs of it
/// add none) and keeps its glyphs' boxes. Other runs join their glyphs' text, with a space
/// where the pen jumps forward over a quarter of the size; a run with right-to-left
/// characters is taken to be drawn in visual order and is put in logical order by UAX #9 over
/// grapheme clusters (`BidiParagraph`), as pdf.js does. [`PageText::lines`] joins the runs in
/// content order, a new line where the baseline moves by over half the size, a space between
/// runs over a quarter of it apart without overlapping (after the previous run, or wholly
/// behind it: cells drawn out of order).
///
/// Fonts are parsed once per [`TextExtractor`] (keyed by font object). Problems follow
/// ADR 0003 and are warnings on the document: `font-invalid` (a malformed font dictionary,
/// decoded with defaults), `cmap-invalid` (malformed CMap or ToUnicode entries skipped, an
/// unsupported predefined CMap, a `/UseCMap` chain too deep to follow) and
/// `unmapped-glyph` (a font with glyphs no rule maps; they extract as U+FFFD). Strict mode
/// turns each into an error; the content limits of `laminapdf-content` bound the work.
///
/// Added in 0.2.0.
#[derive(Debug, Default)]
pub struct TextExtractor {
    fonts: FontCache,
}

impl TextExtractor {
    /// An extractor with an empty font cache. Use one per document: fonts are cached by
    /// object number.
    ///
    /// Added in 0.2.0.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The text `page` of `doc` shows (its content and every Form XObject it draws).
    ///
    /// # Errors
    /// What [`laminapdf_content::interpret_page`] returns (the content limits, strict mode, an
    /// undecodable content stream), and, while reading a font, `/ActualText` or the page's
    /// boxes, the errors [`laminapdf_cos::absent_if_malformed`] returns: a reference cycle,
    /// [`Error::LimitExceeded`], [`Error::Strict`], [`Error::DataPending`] and [`Error::Source`].
    ///
    /// Added in 0.2.0.
    pub fn page(&mut self, doc: &laminapdf_model::Document, page: &laminapdf_model::Page<'_>) -> Result<PageText> {
        self.read(doc, page, None)
    }

    /// [`TextExtractor::page`], also passing the page's painting events
    /// ([`Visitor::path_segment`], [`Visitor::paint_path`], [`Visitor::image`],
    /// [`Visitor::paint_shading`]), its marked content ([`Visitor::begin_marked`],
    /// [`Visitor::end_marked`]), its forms ([`Visitor::enter_xobject`],
    /// [`Visitor::leave_xobject`]), its operators ([`Visitor::operator`],
    /// [`Visitor::operator_state`]) and its text shows with the advance the extractor measured
    /// ([`Visitor::shown_text`]) to `paths` in the same walk of the content, each after the
    /// extractor's own handling, so a caller that needs the page's lines (table rules), what
    /// is painted over or under its text, or the boxes of its objects
    /// ([`laminapdf_content::Recorder`]) doesn't interpret the page twice. The result equals
    /// [`TextExtractor::page`]'s: [`Glyph::paints_before`] counts the paints either way, so a
    /// caller counting the same three calls can order its paints against the glyphs.
    ///
    /// # Errors
    /// As [`TextExtractor::page`].
    ///
    /// Added in 0.2.0.
    pub fn page_with(
        &mut self,
        doc: &laminapdf_model::Document,
        page: &laminapdf_model::Page<'_>,
        paths: &mut dyn Visitor,
    ) -> Result<PageText> {
        self.read(doc, page, Some(paths))
    }

    fn read(
        &mut self,
        doc: &laminapdf_model::Document,
        page: &laminapdf_model::Page<'_>,
        paths: Option<&mut dyn Visitor>,
    ) -> Result<PageText> {
        let frame = page.frame()?;
        let mut collector = Collector {
            doc,
            fonts: &mut self.fonts,
            frame,
            glyphs: Vec::new(),
            actual_texts: Vec::new(),
            marked: Vec::new(),
            unmapped: 0,
            error: None,
            paints: 0,
            shows: 0,
            paths,
        };
        // As a trait object, so this and extraction's annotation appearances share one copy of
        // the interpreter in WebAssembly (each visitor type would build its own).
        laminapdf_content::interpret_page(doc, page, &mut collector as &mut dyn Visitor)?;
        if let Some(error) = collector.error {
            return Err(error);
        }
        let runs = runs::runs(&collector.glyphs, &collector.actual_texts);
        Ok(PageText {
            glyphs: collector.glyphs,
            runs,
            actual_texts: collector.actual_texts,
            unmapped: collector.unmapped,
            frame,
        })
    }
}

/// How far a `TJ` number moves the pen: −n/1000 · Tfs, and Th horizontally (§9.4.3).
fn adjustment(n: f64, state: &laminapdf_content::TextState, vertical: bool) -> TextAdvance {
    let shift = -n / 1000.0 * state.font_size;
    if vertical {
        TextAdvance { tx: 0.0, ty: shift }
    } else {
        TextAdvance {
            tx: shift * state.horizontal_scaling,
            ty: 0.0,
        }
    }
}

/// How light a colour is: the luminance weights of ITU-R BT.601.
fn luminance([r, g, b]: [f64; 3]) -> f64 {
    0.299 * r + 0.587 * g + 0.114 * b
}

/// The colour a glyph is painted in under the state's text rendering mode (§9.3.6); `None`
/// under a blend mode other than `Normal` or a soft mask (§11.3.5, §11.6.5), where the colour on
/// the page depends on what lies beneath.
fn paint_color(state: &GraphicsState) -> Option<[f64; 3]> {
    if state.blend_mode != laminapdf_model::BlendMode::Normal || state.soft_mask {
        return None;
    }
    match state.text.render_mode {
        0 | 4 => state.fill.approx_rgb(),
        1 | 5 => state.stroke.approx_rgb(),
        2 | 6 => match (state.fill.approx_rgb(), state.stroke.approx_rgb()) {
            (Some(fill), Some(stroke)) => Some(if luminance(fill) <= luminance(stroke) {
                fill
            } else {
                stroke
            }),
            // A colour we can't read on either side may be the dark one: keep the text.
            _ => None,
        },
        _ => None,
    }
}

/// One open marked-content sequence.
#[derive(Debug, Clone, Copy)]
struct Marked {
    mcid: Option<i64>,
    actual_text: Option<usize>,
    artifact: bool,
}

struct Collector<'a, 'p> {
    doc: &'a laminapdf_cos::Document,
    fonts: &'a mut FontCache,
    frame: PageFrame,
    glyphs: Vec<Glyph>,
    actual_texts: Vec<String>,
    marked: Vec<Marked>,
    unmapped: usize,
    /// The first error met inside a visitor call (which can't return one); the walk goes on
    /// and [`TextExtractor::page`] returns it.
    error: Option<Error>,
    /// How many paints came so far ([`Glyph::paints_before`]).
    paints: u32,
    /// How many text-showing operators came so far ([`Glyph::show`]).
    shows: u32,
    /// Where path events go besides ([`TextExtractor::page_with`]).
    paths: Option<&'p mut dyn Visitor>,
}

impl Collector<'_, '_> {
    fn show(&mut self, show: &TextShow<'_>) -> Result<TextAdvance> {
        let Some(font_ref) = show.font() else {
            return Ok(TextAdvance::default());
        };
        let Some(dict) = font_ref.dict.as_deref().and_then(Object::as_dict) else {
            return Ok(TextAdvance::default());
        };
        let font = self.fonts.get(self.doc, font_ref.object, dict)?;
        let font_name = Arc::clone(&font.name);
        let state = &show.state.text;
        let vertical = font.vertical();
        let invisible = matches!(state.render_mode, 3 | 7);
        let color = paint_color(show.state);
        let clip = show.state.clip_box.map(|b| self.frame.rect_to_page(&b));
        let (mcid, actual_text, artifact) = self.marks();
        let (ascent, descent) = font.extent;
        let mut tm = show.tm;
        let mut total = TextAdvance::default();
        let mut unmapped = false;
        let step = |advance: TextAdvance, tm: &mut Matrix, total: &mut TextAdvance| {
            *tm = Matrix::translate(advance.tx, advance.ty).then(tm);
            *total = *total + advance;
        };
        for item in show.items() {
            match item {
                TextItem::Adjust(n) => step(adjustment(n, state, vertical), &mut tm, &mut total),
                TextItem::Text(bytes) => {
                    let mut rest = bytes;
                    while let Some((code, used)) = font.next_code(rest) {
                        rest = rest.get(used..).unwrap_or_default();
                        let (w0, w1) = font.displacement(code);
                        let advance = state.glyph_advance(
                            w0 / 1000.0,
                            w1 / 1000.0,
                            0.0,
                            font::ExtractFont::is_word_space(code),
                            vertical,
                        );
                        let user = tm.then(&show.state.ctm);
                        let trm = state.text_space_matrix().then(&user);
                        let (x0, y0) = user.apply(0.0, 0.0);
                        let (x1, y1) = user.apply(advance.tx, advance.ty);
                        // The box in glyph space (thousandths), relative to the pen: the width
                        // across the ascent and descent, moved by the position vector when
                        // writing vertically (§9.7.4.3).
                        let (left, bottom) = if vertical {
                            let (vx, vy) = font.position_vector(code);
                            (-vx, -vy)
                        } else {
                            (0.0, 0.0)
                        };
                        let corner = |x: f64, y: f64| {
                            let (ux, uy) = trm.apply((left + x) / 1000.0, (bottom + y) / 1000.0);
                            self.frame.to_page(UserSpacePoint::new(ux, uy))
                        };
                        let quad = [
                            corner(0.0, descent),
                            corner(w0, descent),
                            corner(w0, ascent),
                            corner(0.0, ascent),
                        ];
                        let ink = font
                            .ink_box(code)
                            .map(|[x0, y0, x1, y1]| [corner(x0, y0), corner(x1, y0), corner(x1, y1), corner(x0, y1)]);
                        let text = font.unicode(code);
                        let mapped = text.is_some();
                        unmapped |= !mapped;
                        self.unmapped += usize::from(!mapped);
                        let text = text.unwrap_or_else(|| char::REPLACEMENT_CHARACTER.to_string());
                        self.glyphs.push(Glyph {
                            // Read before `text` moves into its field.
                            unplaced: font.unplaced(code, &text),
                            text,
                            mapped,
                            code,
                            origin: UserSpacePoint::new(trm.e, trm.f),
                            advance: (x1 - x0, y1 - y0),
                            width: w0,
                            quad,
                            ink,
                            size: trm.c.hypot(trm.d),
                            vertical,
                            font: font_ref.object,
                            font_name: Arc::clone(&font_name),
                            mcid,
                            actual_text,
                            invisible,
                            artifact,
                            clip,
                            color,
                            paints_before: self.paints,
                            show: self.shows,
                        });
                        step(advance, &mut tm, &mut total);
                    }
                }
            }
        }
        if unmapped {
            self.doc.report(Warning::UnmappedGlyph {
                object: font_ref.object.map(|r| r.num),
            })?;
        }
        Ok(total)
    }

    /// What the open marked content says of a glyph shown now: the innermost MCID, the
    /// outermost `ActualText` span, and whether any sequence is an artifact.
    fn marks(&self) -> (Option<i64>, Option<usize>, bool) {
        let mcid = self.marked.iter().rev().find_map(|m| m.mcid);
        let actual_text = self.marked.iter().find_map(|m| m.actual_text);
        (mcid, actual_text, self.marked.iter().any(|m| m.artifact))
    }

    /// The `/ActualText` of a property list, decoded as a text string (§7.9.2.2).
    fn actual_text(&self, marked: &MarkedContent<'_>) -> Result<Option<String>> {
        let Some(value) = marked.properties.and_then(|p| p.get("ActualText")) else {
            return Ok(None);
        };
        let Some(value) = absent_if_malformed(self.doc.deref(value))? else {
            return Ok(None);
        };
        Ok(match &*value {
            Object::String(s) => Some(laminapdf_syntax::text::decode_text_string(&s.bytes)),
            _ => None,
        })
    }
}

impl Visitor for Collector<'_, '_> {
    fn path_segment(&mut self, segment: &PathSegment, ctm: &Matrix) {
        if let Some(paths) = self.paths.as_deref_mut() {
            paths.path_segment(segment, ctm);
        }
    }

    fn paint_path(&mut self, paint: &PathPaint<'_>) {
        if paint.paint.draws() {
            self.paints = self.paints.saturating_add(1);
        }
        if let Some(paths) = self.paths.as_deref_mut() {
            paths.paint_path(paint);
        }
    }

    fn image(&mut self, image: &ImageDraw<'_>) {
        self.paints = self.paints.saturating_add(1);
        if let Some(paths) = self.paths.as_deref_mut() {
            paths.image(image);
        }
    }

    fn paint_shading(&mut self, shading: &ShadingPaint<'_>) {
        self.paints = self.paints.saturating_add(1);
        if let Some(paths) = self.paths.as_deref_mut() {
            paths.paint_shading(shading);
        }
    }

    fn operator(&mut self, op: &Op<'_>, depth: usize) {
        if let Some(paths) = self.paths.as_deref_mut() {
            paths.operator(op, depth);
        }
    }

    fn operator_state(&mut self, op: &Op<'_>, state: &GraphicsState, depth: usize) {
        if let Some(paths) = self.paths.as_deref_mut() {
            paths.operator_state(op, state, depth);
        }
    }

    fn show_text(&mut self, show: &TextShow<'_>) -> TextAdvance {
        let advance = match self.show(show) {
            Ok(advance) => advance,
            Err(error) => {
                self.error.get_or_insert(error);
                TextAdvance::default()
            }
        };
        self.shows = self.shows.saturating_add(1);
        advance
    }

    fn shown_text(&mut self, show: &TextShow<'_>, advance: TextAdvance) {
        if let Some(paths) = self.paths.as_deref_mut() {
            paths.shown_text(show, advance);
        }
    }

    fn begin_marked(&mut self, marked: &MarkedContent<'_>) {
        let actual_text = match self.actual_text(marked) {
            Ok(Some(text)) => {
                self.actual_texts.push(text);
                Some(self.actual_texts.len() - 1)
            }
            Ok(None) => None,
            Err(error) => {
                self.error.get_or_insert(error);
                None
            }
        };
        self.marked.push(Marked {
            mcid: marked.mcid,
            actual_text,
            artifact: marked.tag.as_bytes() == b"Artifact",
        });
        if let Some(paths) = self.paths.as_deref_mut() {
            paths.begin_marked(marked);
        }
    }

    fn end_marked(&mut self) {
        self.marked.pop();
        if let Some(paths) = self.paths.as_deref_mut() {
            paths.end_marked();
        }
    }

    fn enter_xobject(&mut self, form: &FormXObject<'_>) {
        if let Some(paths) = self.paths.as_deref_mut() {
            paths.enter_xobject(form);
        }
    }

    fn leave_xobject(&mut self, form: &FormXObject<'_>) {
        if let Some(paths) = self.paths.as_deref_mut() {
            paths.leave_xobject(form);
        }
    }
}
