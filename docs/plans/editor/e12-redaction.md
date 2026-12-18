# E12: redaction

**Status:** Draft

E12 lets a person mark what must go, review the marks, and apply them so the text, pixels and paths under them leave the file for good, along with the copies of that text the apply step finds in comments, fields, metadata, bookmarks, tags and earlier revisions. Today Lamina PDF can only find a failed redaction ([T2a](../../todos/done/T2a-covered-text-flag.md), [T2b](../../todos/done/T2b-check-failed-redactions.md)) and strip whole categories of hidden content ([E11](e11-security-and-sanitisation.md)); nothing removes content under a chosen area. The owner is asked to approve three things: the two ops (§2), the save rules (§6) and the split of the round into fourteen todos (§9). On 2026-12-03 the owner decided two questions this plan raised: the placeholder rule for glyph positions (§3.2, [#966](https://github.com/laudebugs/laminapdf/issues/966)) and a fresh `/ID[0]` on a redaction save (§6, [#967](https://github.com/laudebugs/laminapdf/issues/967)).

The round has one hard rule: **a redaction removes, it never hides, and it fails closed.** A box over text is not redaction (research [04 §10.1](../../research/pdf/04-interactive-security.md#101-drawing-a-black-box-is-not-redaction)): the TSA screening manual, the Calipari report and the Manafort filing all leaked through copy and paste, and Bland, Iyer and Levchenko recovered names from the positions of the glyphs left beside a removed one. Hacker News users ask for real redaction more each year ([R2](../../research/hacker-news/pdf-users-on-hacker-news.md#r2-ship-real-redaction-and-catch-fake-redaction-in-any-file)). So when Lamina PDF can't remove something it removes more (the whole image, the whole word) or refuses, a check inside the op has to find nothing, and the save checks the bytes it writes again.

- **Round:** [full-editor §E12](../full-editor.md#e12-redaction), phase 6, milestone M9 Advanced
- **Feature-plan todo:** [E12a](../../todos/done/E12a-redaction-feature-plan.md)
- **Follows:** [ADR 0005](../../decisions/0005-document-model.md) (overlay and `LaminaPdfId`s), [0006](../../decisions/0006-op-log-and-undo.md) (ops, barriers, undo), [0007](../../decisions/0007-save-planner.md) (the planner; §3 the override, §4 the order redact, rewrite, sign, §5 `/ID`, with its redaction exception), [0010](../../decisions/0010-platform-adapter.md) (capability flags), [0018](../../decisions/0018-test-strategy.md) (test tiers), [0019](../../decisions/0019-supply-chain-and-licence-hygiene.md) (licences; GPL tools only as external CLIs), [0022](../../decisions/0022-content-stream-editing.md) (the content IR; §8 is what E12 builds on), [0026](../../decisions/0026-error-and-diagnostic-contract.md) (error codes), [0027](../../decisions/0027-coordinates-units-and-page-indexing.md) (coordinates)
- **Builds on:** [E4b](../../todos/done/E4b-annotation-model-and-overlay.md) (annotations), [E5b](../../todos/done/E5b-comment-threads-and-review.md) (`SetReviewState`), [E7c](../../todos/done/E7c-content-ir.md) (`ContentOps`), [E7e](../../todos/done/E7e-text-runs-and-inline-edit.md) (lines with glyph ranges), [E11d](../../todos/done/E11d-sanitiser.md) (the walk, the budget, the in-op scan), [E11h](../../todos/done/E11h-strip-hidden-content.md) (`remove_content`, `hidden_glyphs`), [T2a](../../todos/done/T2a-covered-text-flag.md) and [T2b](../../todos/done/T2b-check-failed-redactions.md) (the failed-redaction checks)
- **Design:** [G08 Redact mode](../../design/paper/sign-protect-redact.md#g08-redact-mode-mark-and-review), [G09 Find sensitive content](../../design/paper/sign-protect-redact.md#g09-find-sensitive-content), [G10 Apply and the verification report](../../design/paper/sign-protect-redact.md#g10-apply-redactions-and-verification-report)

## 1. Where things stand

E11h shipped half of the removal engine; the other half, and every layer outside the content streams, is missing.

- **What exists.** `laminapdf-content`'s `ContentOps::remove_content(&Removal)` takes out whole objects, single glyphs (as a `TJ` gap as wide as the glyph), marked-content operators and inline `/ActualText`, `/Alt` and `/E`, in one pass, and refuses what clips what follows. `laminapdf-extract`'s `hidden_glyphs` judges each glyph of a page in the same walk as the IR's recorder. `laminapdf-ops`' sanitiser walks every object under a counted `Budget` and re-checks its own work (`sanitise-incomplete`). The model reads `Redact` annotations (`AnnotSubtype::Redact`, their quads), and `laminapdf check` reports `covered-text`, `redaction-not-applied` and `text-in-earlier-revision`.
- **What is missing for redaction:**

  | Gap | Why it matters | Todo |
  | --- | --- | --- |
  | Glyph selection by area, and positions that don't encode the removed width | `remove_content` keeps the exact advance, the measurement Bland et al. use | E12b, E12c |
  | The draw graph: copy on write along every draw path, and pruning of the originals | E11h edits a form in place on every page; a replaced original left in a shared `/Resources` survives the rewrite | E12g |
  | Vector path cutting, shadings, patterns, soft-mask groups | `remove_content` removes whole objects only; a background that crosses the mark must stay | E12h |
  | Image pixel removal | Core decodes no DCT or JPX image; a clip over an image is not removal | E12k |
  | Annotations, fields, actions, navigation, scripts | The same text survives in other layers | E12d |
  | Metadata, attachments, templates, thumbnails, and the other catalog-level layers | As above | E12l |
  | Structure tree, named property lists, forms' structure elements, font residue | Tags repeat the text; E11h lists the first two as kept (#928, #929); a subset font names the removed characters | E12m |
  | Earlier revisions, object streams, the free list, `/ID[0]` | Only a full rewrite of what the trailer reaches drops them; `/ID[0]` can hash the original (§6) | E12n |
  | The verification report and the leak gate on save | The proof G10 shows; without it a bug saves silently | E12i, E12n, E12j |
  | Pattern search (G.07) | People can't mark what they haven't found | E12e |
  | Four-extractor leak tests | The round's proof that pdf.js, PDFium, pypdf and pdftotext recover nothing | E12f |

- **The matrix.** G.06 and G.07 have carried `round = "E12"` in `docs/capabilities/manifest.toml` since X2, with the default target `round-trip` on all four surfaces and status `unsupported` (no tagged test). This plan adds no rows and changes no target (§2).

## 2. The operations

Two manifest rows, two new ops and four read functions.

| ID | What it means | Ops and functions | Target | Todos (core and `pdf` · web · desktop) |
| --- | --- | --- | --- | --- |
| G.06 | Permanent redaction | `MarkRedaction`, `ApplyRedactions`, `redaction_selection()`, `verify_redactions()` | round-trip | E12b, E12c, E12g, E12h, E12k, E12d, E12l, E12m, E12i, E12n, E12o · E12b, E12j · E12b, E12j |
| G.07 | Search sensitive content to redact | `find_sensitive()` (a read) producing `MarkRedaction` ops and `terms` | round-trip | E12e · E12e · E12e |

Each row flips once per surface. G.06 flips to `round-trip` for core and `pdf` in E12o, when `ApplyRedactions` is complete and public, and for web and desktop in E12j, when the apply dialog and report ship. Marking alone is not redaction, so E12b flips nothing. G.07 flips in E12e.

Neither op takes an ambient input: targets are typed IDs over `LaminaPdfId`s (ADR 0005), and the text to scrub is in the payload.

| Op | Payload | `ModificationClass` | `requires_rewrite` | Barrier | Todo |
| --- | --- | --- | --- | --- | --- |
| `MarkRedaction` | `{ page: PageId, area: RedactArea, look: RedactLook, author: Option<String>, nm: Option<String> }`; `RedactArea` is `Text { quads: Vec<[UserSpacePoint; 4]> }` or `Area { rect: UserSpaceRect }` (built in user space, as every annotation op's geometry is, by E12b); `RedactLook` is `{ fill: Rgb, overlay_text: Option<String>, repeat: bool }` | `Annotation` | false | no | E12b |
| `ApplyRedactions` | `{ marks: Vec<AnnotId>, terms: Vec<String> }`: the accepted marks to apply, and the confirmed terms to scrub from every layer outside the page content (§4) | `Document` | true | yes | E12c (behind a cfg), completed in E12i and E12n, public in E12o |

- **Marks are annotations.** `MarkRedaction` writes one `Redact` annotation (§12.5.6.23) with `/QuadPoints` or `/Rect`, `/IC`, `/OverlayText`, `/Repeat`, `/DA` and an appearance that draws the outline only, so the text stays readable until applied (G08). It writes no `/RO` and never copies the marked text into `/Contents`. Applying draws the overlay from `/IC` and `/OverlayText` and ignores another tool's `/RO`, which can hold any content; the report says so. Review reuses E5b's `SetReviewState` (`Accepted`, `Rejected`, `None` for "to review"), editing the look reuses `UpdateAnnot` with a new `AnnotSpecPatch::Redact`, and **Delete mark** is `DeleteAnnot`. A mark made by another tool has no review state, so it shows as "to review".
- **Apply names its marks and its terms.** The UI passes the accepted marks' IDs, never "all accepted marks", and the terms the person confirmed (§4), so a replayed log applies the same ones. A mark that is gone or isn't a `Redact` annotation fails with `redaction-mark-missing`. Applied marks leave the file; rejected and unreviewed ones stay (G10).
- **`ApplyRedactions` is class `Document`.** It changes content, annotations, fields, metadata and the catalog, so `Content` or `Annotation` would understate it. Every class it could take is forbidden at every DocMDP level, so the choice changes no verdict: a signed file is `Conflict` either way (§6).
- **The terms are document text.** They sit in the op log and the recovery copy, as the unredacted document does already; both are dropped once the redacted file is saved (§8). No report, export, error or log holds them (§5).

Four functions read without changing anything:

- `redaction_marks(doc) -> Vec<RedactMark>`: each mark's page, area, look, review state and the text under it now (E12b).
- `redaction_selection(doc, page, &[RedactArea]) -> RedactSelection`: exactly which glyphs §3.1 removes, with the derived terms of §4. The preview draws from it and `ApplyRedactions` removes from it, so they can't disagree (E12b).
- `find_sensitive(doc, &SensitiveQuery) -> Vec<SensitiveMatch>`: matches by literal text, regular expression or built-in pattern, in page text (including invisible OCR text), comments, form fields, document information and bookmarks, each with its layer and, for page text, its quads (E12e).
- `verify_redactions(doc, &AppliedRedactions) -> RedactionReport`: the checks of §5, run again on demand ("Check again") (E12i).

## 3. Removing content under a mark

`ApplyRedactions` first turns each mark into areas in page space (quads or the rectangle through the page's rotation and `/UserUnit`, ADR 0027), then edits each content owner through the IR. The rules below are the contracts of E12b, E12c, E12g, E12h, E12k and E12m.

### 3.1 Which glyphs go

**Any glyph whose box intersects a mark's area goes, whatever its visibility.** Decided in this plan: a glyph half inside the box would otherwise show half its ink beside the overlay, and a coverage threshold trades a visible leak for neater edges. The box is the glyph's quad (advance by the font's descent to ascent, as T2a draws it) joined with the glyph's own ink box from its outline; a Type 3 glyph uses its `d1` box, or the box its procedure draws when `d1` or `/FontBBox` is zero. An overlap of zero area (shared edges) doesn't count. A mark that takes part of a word takes the whole word (Unicode word boundaries; in scripts written without spaces, the glyphs the mark meets), so "Jo" never stays beside a removed "hn". Invisible text (`Tr` 3 and 7), white text, tiny text and Type 3 glyphs go like any other (ADR 0022 §8). The preview (G08) draws exactly `redaction_selection`'s glyphs, so over-removal is visible before applying.

*As built in E12b, text marks:* a text mark's quads are a selection's line boxes, which reach into the lines above and below where a font's ascent and descent are tall (an ascent of 1000 and a descent of −300 at 12 points with 14 points of leading overlap by 1.6 points), so judging them by any overlap took the next line's first word. A text mark takes a glyph when it crosses the glyph's middle line (halfway between the bottom and the top of its quad) or its low line (a fifth of an em above the baseline) for any length; the low line catches another tool's mark drawn tight round the letters of a font whose stated ascent is far above them (an `/Ascent` of 2600 puts the middle line 13 points above a 12-point baseline). Area marks keep the any-overlap rule. Vertical writing has no baseline under the pen, so there the middle line alone judges. Two over-selections remain, both visible in the preview and on the safe side: with very tight leading (under about 0.6 em) the low line of the line below can lie inside a mark's box, and with a towering stated ascent a mark drawn as the font's full box crosses the middle lines of the lines around it. This is a refinement for text marks only, not a change to what an area takes: a glyph partly under a text mark still goes when the mark crosses its middle, and the preview shows the result.

*As built in E12b, word boundaries:* whole words follow UAX #29, which splits at the `@` of an email address, the `-` of a phone number and a hyphenated name, so a mark over part of one leaves the rest (`@example.com`, `555-`, `Jo-`); the preview shows it. Widening to the whitespace-delimited token is proposed in [#973](https://github.com/laudebugs/laminapdf/issues/973).

*As built in E12c, word boundaries (Proposed, pending owner decision ([#973](https://github.com/laudebugs/laminapdf/issues/973))):* behind `cfg(laminapdf_unstable_redaction)` only, E12c builds the most leak-resistant option: after the UAX #29 words, a mark takes the whole token it meets part of, the run of glyphs between white space (or a jump wide enough to read as a space), so `john.smith@example.com`, `555-1234` and `Jo-Ann,` go whole, trailing punctuation with them. A token holding a character of a script written without spaces keeps UAX #29's rule. The gated preview and apply share it through `redaction_selection`; the shipped preview (default builds, E12b) keeps UAX #29 until the owner decides. If the owner picks #973's narrower recommendation, only `widen_to_tokens` in `laminapdf-ops`' `redaction/select.rs` changes.

*As built in E12b, fail closed:* a page whose text-showing operators draw glyphs the extractor can't place (a font missing from the resources or not a font; a simple font that states no width for a visible character, not one of the standard 14; a predefined CMap that isn't bundled, an encoding CMap with entries skipped, or a Type 0 font without its CIDFont) gives the selection the `UnreadableText` warning (combining marks, format characters and stated widths of 0 are placed as written), and the preview treats the page as failed; a mark's corners are held within 10⁷ points of the page, so an area as large as a float allows still takes everything. A Type 3 glyph's box is its `d1` box joined with what its procedure draws (a form by its `/BBox` through its `/Matrix`); a procedure that shows text or a shading, or names a form or image the font's resources don't have, makes the glyph reach ten em on every side.

*As built in E12b:* a glyph's own drawing box is read per glyph only for Type 3 fonts (`laminapdf_text::Glyph::ink`: the `d1` box, else the box the procedure draws). Other fonts' glyphs are judged by their quad, the advance across the font's ascent and descent; ink that reaches past the advance or the ascent (an italic overhang, an accent) isn't read from the outline yet. *Since E12p*, embedded TrueType and OpenType programs (simple fonts, and a CIDFontType2 in a Type 0 font) fill it too, from the box around the outline's points (curve control points included, so it can be a little larger than the ink, never smaller); the standard 14 and the programs the extractor didn't read waited for E12t. *Since [E12t](../../todos/done/E12t-ink-boxes-std14-and-cff.md)* (closes [#969](https://github.com/laudebugs/laminapdf/issues/969)), a standard 14 font written by name has each glyph's AFM `B` box. Bare CFF programs (`/FontFile3 /Type1C` and `/CIDFontType0C`) and Type 1 programs (`/FontFile`) give their outlines' boxes, as an sfnt does. A simple font's code finds its glyph by name, else through the program's own encoding; a CID finds its glyph through the CFF's charset when the CFF is CID-keyed. A glyph whose quad misses a mark while its ink meets it is now taken in every font the extractor reads; it still stays in an embedded font whose program can't be parsed and in a non-embedded font that isn't one of the standard 14, which are judged by their quads.

- **OCR layers.** Invisible text over a scanned image is often misaligned with the ink. For `Tr` 3 text, a whole word goes when any of its glyphs comes within 1 pt of an area. Snapping and line re-layout (§3.2) leave `Tr` 3 text over an image where it is: moving it would misalign it further from the scan, and its gap already lies under the image's blanked pixels. A page with an OCR layer where an area over an image removed no text gets a warning row ("The recognised text may not line up with the scan").
- **What the IR can't split.** A run the IR can't edit glyph by glyph (rotated within a run, out of order, vertical, unreadable state) loses every glyph on the mark's line within that text object, and the report says so. A page whose content can't be parsed or exceeds `max_content_operators` fails the op with `redaction-incomplete`, naming the page. Operators the IR doesn't know (inside `BX … EX`) and PostScript XObjects on an edited owner are dropped, since nothing can say what they draw.

### 3.2 Where the text after a removed stretch goes

**A fixed placeholder advance, with no opt-out (decided by the owner on 2026-12-03, [#966](https://github.com/laudebugs/laminapdf/issues/966)).** E12c builds it.

Each removed stretch on a line becomes a gap of one fixed width, 2 em of the first removed glyph's font size, and the overlay box over it is that wide. The gap never depends on the glyphs:

- **Text marks** are redrawn per line as 2 em boxes.
- **Area marks over text** are snapped the same way: on each line the area crosses, the text gap and its box become 2 em, and the area's box is kept only where it covers no text (an image, a drawing). The review panel shows the snapped boxes and says why (a G08 deviation, recorded in the area document by E12b).
- **The rest of the visual line moves.** Every glyph after the stretch in writing order on the same visual line (to its right in left-to-right text, to its left in right-to-left text; E7e's line grouping, across text objects) moves by the difference, written with new absolute `Tm`s, so no `TJ` number, `Tc`, `Tw` or kerning value spans a gap. The move stops at a column or tab gap: a horizontal gap wider than 2 em between kept glyphs, which starts another column or table cell whose position the removed text didn't set.
- **Centred and right-aligned lines are re-anchored.** A line whose start, in writing order, isn't at the paragraph's common start edge (centred, right-aligned in left-to-right text, left-aligned in right-to-left text) keeps its far edge and moves its start instead, so neither end depends on the removed width. A line whose alignment E7e can't tell is treated as centred.
- **A justified line goes ragged.** On a line that lost glyphs, word and character spacing (`Tw`, `Tc`) reset to zero, so the line's end no longer encodes what was removed.

The test that pins it: two fixtures that differ only in the redacted name's length save to identical bytes (with non-embedded standard 14 fonts, a fixed entropy seed for `/ID`, §6, and both area and text marks). Two residual leaks remain, and the report names both under "Text positions": where the paragraph breaks its lines still reflects the original text's length, to within a word; and a line whose alignment was misjudged (a centred line read as flush) keeps one end that depends on the width. Fixtures cover centred, right-aligned and right-to-left lines. The decision rules out the alternative, absolute repositioning, as an opt-in too: it keeps the layout but leaves the gap exactly as wide as the removed text. [#966](https://github.com/laudebugs/laminapdf/issues/966) sets out the options.

*As built in E12c* (behind the `cfg`):

- **Lines.** A visual line is every glyph on one baseline (direction to a thousandth, baselines within 0.4 em of the line's first, an em being the page's median glyph size), whatever order the content draws them in, so a line drawn in several passes moves as one, and a drop cap or a heading lends no slack to join two lines. It splits into segments at gaps wider than 2 em, so the next column stays where it is.
- **The rewrite.** Every text object that holds a glyph of a segment that lost glyphs (or an operator inside `BX … EX`) is written again whole. Each glyph it keeps is drawn at an absolute place (a `Tm`, then the glyphs that follow at their natural advance), and every `Td`, `TD` (its leading kept as `TL`), `T*`, `TJ` number, `Tc` and `Tw` goes. An object that inherits spacing starts with `0 Tc 0 Tw`, and each later object that drew with spacing a rewritten one set sets it again itself.
- **The layout.** Each removed stretch is a 2 em gap. Between two kept glyphs a jump of more than a tenth of an em that doesn't follow a space becomes a fixed quarter em, and any other jump goes. White space between two removed stretches goes with them. Every kept glyph of the segment gets a new place, or the apply is refused.
- **The edge kept.** The writing start when a line within 3 em above or below starts there too; else the far edge when one ends there; else the middle when one shares the middle but not the start (centred text); else the writing start (a lone line, a heading, an indented first line). Edges are rounded to a thousandth of a point.
- **Invisible text over an image** keeps its place.
- **The overlay.** The gap's box is the first removed glyph's quad height and 2 em long, where the gap is after the layout (a little left or right of the preview's box). An area mark keeps its own box only for pieces that don't touch the band, across the whole page, of a line it removed text from. `/RO` is never drawn; reporting that it was ignored is [E12i](../../todos/ready/E12i-verify-and-report.md)'s.
- **Refused** with `redaction-incomplete` (nothing removed):
  - a page whose selection warns `UnreadableText`
  - a mark that meets a Form XObject's drawing, or takes a glyph a form draws (lifted by E12g for forms it can copy, §3.3)
  - a text mark whose corners cross, or whose quads cover the middle of a visible glyph it didn't take (its box would hide text that stays); the corners are read in Acrobat's or the standard's order by which of them goes round a convex shape, in the shipped preview too
  - text a form draws, a drawing (path, image, shading, form) or an annotation's rectangle within half an em of the line's band, or a glyph off the baseline (a superscript, a subscript in its own text object) whose middle is within a quarter em of it, after a removed stretch and within 2 em of the segment's end
  - a glyph kept in a rewritten text object that the layout didn't place again and that follows a removed glyph in content order with no line move, text matrix or `BT` between them, on whatever line or column it lands: the pen placed it (a `TJ` number, a rise, a tab), so its place holds the width
  - two glyphs of a line that overlap along it by more than half the narrower one's natural advance, whatever their baselines (text drawn twice: a fake bold, an invisible copy over the text)
  - text outside a text object on a line under a mark, clipping text, a line that can't be measured
  - a removed glyph inside marked content whose named property list holds replacement text (cleared by E12m)
  - a removed Type 3 glyph on a page whose Type 3 fonts have a procedure that shows text or draws an `XObject` (cut by E12m; E12g leaves the refusal)
  - content that can't be parsed
- **Refused where it needn't be** (6.1% of the review's fixture runs), each a blocker for E12o: a link or other annotation on the text after a removed stretch (its rectangle should move with the text, or the annotation go first); right-to-left marks positioned one by one; and the off-line glyph check's fixed quarter em, which should follow the glyph's size.
- **Over-removal.** A text object whose glyphs can't be split (vertical writing) loses all of them.
- **Residual leaks**, all still open until E12o ungates the op:
  - where the paragraph breaks its lines, to within a word
  - a misjudged alignment: a lone right-aligned or centred line keeps the start its width set
  - a `Tc` or `Tw` set outside a text object for one line stays where it is in the stream
  - a kept line whose producer relied on spacing a rewritten line set keeps that value
  - a narrow gutter: two columns less than 2 em apart are one segment, so the second moves with the first and is placed after it again (the output is wrong, not leaking: its new place depends only on what is kept)
  - text more than 2 em after a removed stretch keeps its place as a column. Placed from the pen it is refused (above), but placed by a line move or a text matrix its place can still hold the width: words placed one by one with `Td` from the name's start, or a text object placed where the name ended plus a gap, are positioned by numbers the producer computed from the name. A blocker for E12o
  - an edge misjudged: a lone centred or right-aligned line keeps its start, and a line (an indented one, say) whose end falls within half a point of a neighbour's end by chance keeps its end; either holds the width. A blocker for E12o
  - an underline or other drawing that starts before a removed stretch and ends after it keeps its length, and one more than half an em from the line is taken as not on it
  - a text mark that took only invisible text draws no box; its gap keeps its place under the scan, and the invisible text after it, placed from the pen, keeps its place too
  - a flat quad in a text mark (no area) takes nothing and is skipped
  - the layers outside the page content, paths, images, shadings, patterns, appearances, fonts, tags and earlier revisions (E12d, E12g, E12h, E12k, E12l, E12m, E12n)
- **Moved to other todos:** #926, the strip's covered text, to [E12q](../../todos/done/E12q-strip-covered-placeholder.md), since the sanitiser ships and this layout is gated; per-glyph ink boxes (#969) to [E12p](../../todos/done/E12p-glyph-ink-boxes.md), and the fuzz target and the differential to [E12r](../../todos/done/E12r-redact-fuzz.md), both of which E12o waits for.

**The hidden-content strip ([#926](https://github.com/laudebugs/laminapdf/issues/926)).** Covered text is a failed redaction, the case this attack targets. So [E12q](../../todos/done/E12q-strip-covered-placeholder.md) (split out of E12c) makes `StripHiddenContent` use the same placeholder for covered glyphs and keep the exact advance for off-layer, low-contrast and tiny text, where layout matters more than width.

*As built (E12q, closes #926).* The line layout and the text rewrite moved out from behind the `cfg` into `redaction/relay/`, which both ops call; `ApplyRedactions` stays gated. The strip takes the covered glyphs of the page's own text objects through it once the page is planned. On 2026-12-18 the owner decided that the cover goes too: a box left as wide as the covered text would tell its width as well as the gap did. So the strip deletes each cover that is a path filled in a device colour, drawn after the text, and laid over nothing that stays except a filled shape behind it that holds it whole. It draws a box of the cover's colour over each 2 em gap, as applying draws a mark's. Otherwise, or where the relayout refuses the line, the text goes with the exact gap and the page lists `covered-text-width`. Covered text inside a form keeps the exact gap, listed the same way.

### 3.3 The draw graph: copy on write and pruning (E12g)

Removal happens in copies, and the originals must then become unreachable, or the full rewrite keeps them.

- **Copy on write along the draw path.** Every owner a mark reaches is copied for that use, recursively: page → form A → form B, a pattern's cell, a Type 3 glyph procedure, a soft mask's `/G` group. Annotations are not edited in place: one whose rectangle meets an area goes whole (§4), and the graph only decides whether its appearance streams are still drawn by another annotation. Each copy gets a fresh resource name in its parent's copy. A form drawn twice on one page is copied per `Do`.
- **Shared `/Resources` and `/Contents`.** A page whose resource dictionary or content stream is shared with another page gets its own copy before anything changes, so the other page keeps the original. Nothing is over-redacted on a page without a mark.
- **Pruning by what is drawn.** After the removals, a graph of what is actually drawn, document-wide (every `Do`, pattern, shading, Type 3 procedure, soft mask and annotation appearance from every page), decides what stays. Each replaced original leaves every resource dictionary that names it unless the graph shows it still drawn on a page without a mark. Fonts, images, forms and patterns nothing draws leave their dictionaries too.
- **The check.** No pre-apply version of an edited object is reachable from the trailer, unless the graph shows it drawn where no area reaches.

*As built in E12g* (behind the `cfg`):

- **The copy is the form's content, written into the page.** A Form XObject a mark reaches is copied by writing its content into the page's own content in place of the `Do`, as drawing it does (ISO 32000-2 §8.10.1: `q`, its `/Matrix`, its `/BBox` as a clip, the content, `Q`; its `/OC` as a marked-content sequence). Each resource it names goes into the page's own resources under a fresh name; a name its resources lack gets a fresh name too, so it still finds nothing. There is one copy per `Do`, and a form inside a copy is copied in turn when a mark reaches it, round after round up to the reader's form depth. In the page, the form's text goes through E12c's selection, line layout, refusals and overlay with the page's own text, so the width pairs hold inside forms: "Jo" and "Bartholomew" give the same content, nested or not. A form counts as reached when its drawing's box meets a mark, when it shows a glyph a mark takes, or when it shows text on that glyph's visual line, so the rest of the line moves with it.
- **The box is left out when it clips nothing.** When what the form draws lies inside its box, the copy has no clip, so a box sized to the text leaves no trace of the width. The recorded bounds stop short of what a form paints when it paints a shading with `sh` (which fills the clip, already cut to the box), draws a form or an `XObject` it can't tell is an image, shows text in a Type 3 font (whose procedures draw past the glyph's box), in a font it didn't name itself (the caller's or a graphics state's, which may be Type 3), or in a stroking or clipping rendering mode (a stroke reaches past the glyph's box), so those copies keep the box, as do copies with no bounds recorded. Glyph ink that overshoots the bounds' assumed ascent and descent (a tall accent) can still show a sliver past a box the copy left out: what the form's producer clipped, not anything removed. When the box is kept, its four edges join the drawings E12c checks after a removed stretch: an edge within 2 em past the line's end refuses the apply.
- **One transformation per laid-out line.** A line's removed glyphs and every glyph the layout moves must be drawn through one transformation. Text placed by a `cm` or a form's matrix of its own, where the removed text ended, keeps that place in the operator however its glyphs move, so it is refused. This closed a leak E12c had on page content too (`q 1 0 0 1 x 700 cm BT … ET Q` after the name). A line laid out from its far edge or its middle is refused too when its transformation isn't the page's own and nothing off the line (another line's text, a drawing) shares it: a right-aligned line placed by a `cm` set from its own width keeps that `cm`. A lone line laid out from its start keeps its transformation, as E12c's lone line keeps its start (the residual below).
- **Refused** (`redaction-incomplete`, "a mark reaches into a form that can't be copied"):
  - a transparency group drawn with transparency (an alpha below 1, a blend mode, a soft mask in effect) or holding any (a graphics state that isn't opaque, a pattern, an `XObject`)
  - a form with `/StructParent`, `/StructParents` or marked content with an MCID (its structure is E12m's)
  - a reference (`/Ref`) or proxy (`/OPI`) form, a `/FormType` other than 1, a missing `/BBox`
  - content that closes a `q`, `BT` or marked-content sequence it didn't open, or leaves a text object or marked-content sequence open (a `q` left open is closed)
  - a form whose resources hold a form, Type 3 font, tiling pattern or soft mask's group (a graphics state's, or a shading pattern's graphics state's) with no resources of its own (in the page it would read the page's)
  - a form that paints with a pattern (by `scn` or `SCN`, or the `sc` and `SC` lenient readers accept, or one the page chose before drawing it), drawn through a transformation other than the page's own: a pattern's space is the default space of the stream that paints with it (ISO 32000-2 §8.7.2), which the copy changes to the page's, so the pattern would shift
  - a form whose colour spaces include `/DefaultGray`, `/DefaultRGB` or `/DefaultCMYK`, which stand in for device spaces across the form
  - an inline image whose bytes mention a colour space the form's resources hold, anywhere (an indexed space's base, after a key holding `ID`); a device space is copied
  - a `Do` inside a text object (as E12c, "a mark reaches into a form": it is part of the text object, not a drawing of its own)
  - a form that draws itself, copied until the depth runs out ("its forms nest deeper than the reader follows")
  - more than 1,024 form drawings copied into one page ("its marks reach more drawings of forms than applying copies"): forms that each draw the next twice would otherwise double the page each round. Each copy also spends the page's length from the work budget, since it splices the page's operators
- **PostScript XObjects** the marked page draws go.
- **Shared `/Resources` and `/Contents`.** E12c's `PageContentWriter` already writes the marked page's own resources, its own content array and new streams, never the shared objects; E12g's fixtures pin that. Once a page is done, every name its content no longer uses leaves its own resources (the copied forms, and what only the removed text drew), unless a form, Type 3 font, pattern or soft-mask group it names has no resources of its own.
- **The graph.** The originals are the content streams a marked page drew before or along the way, the forms it copied, and the appearance streams and `/RO` of the marks that went. What is drawn starts from every page's content and from the appearances and widget icons (`/MK` `/I`, `/RI`, `/IX`) of every annotation that is seen. An annotation is unseen, and what it draws counts for nothing, when it is hidden (`/F` bit 2), its rectangle is empty or lies off its page's crop box (one that zooms and turns with the page), or an applied mark meets it. It is unsure when it is not viewed and not printed, in an optional content group off as the file opens (the reader can turn it on), or off the crop box with `NoZoom` or `NoRotate`: an original only such an annotation draws refuses the apply ("an annotation that may be shown draws something it replaced"), since keeping and deleting would both guess. Not viewed but printed counts as seen. Deleting a truly unseen annotation's drawing of an original is the behaviour: an appearance dictionary left without its normal appearance goes whole, never left without `/N`. The dictionaries on the way (`/AP`, `/MK`, a states dictionary) count as drawn too, so one shared with an applied mark stays. A shading pattern's graphics state is followed to its soft mask's group. It follows `Do`, Type 3 glyph procedures, tiling and shading patterns, `sh`, and the soft-mask groups and fonts of graphics states, each name read against the resources it is drawn with (a stream without its own reads its caller's). Content that can't be read counts as drawing everything its resources hold. Each original nothing draws leaves every dictionary that names it (an array holds `null` in its place) and is deleted. Then a walk from the trailer must reach none of them, or the apply is refused ("an object it replaced is still reachable"). The graph shares the sanitiser's work budget; past it, the apply fails with `limit-exceeded`.
- **Still refused or left:**
  - text in a Type 3 glyph procedure: E12c's refusal stays
  - pattern cells and soft-mask groups under a mark are E12h's; their text isn't read as page text, so it isn't refused either, a residual of the gated op
  - only the marked page's own resources lose what nothing draws; unused resources elsewhere stay
  - a kept clip edge more than 2 em past the line's end keeps its place, as a drawing does (a blocker for E12o)
  - a lone right-aligned or centred line placed by a `cm` or a form's matrix set from its width keeps that transformation, the same leak as E12c's lone line keeping its start (a blocker for E12o already)
  - content that can't be read counts as drawing everything its resources hold, so an original it may draw stays
  - a page drawing an original somewhere no one sees it (a second `Do` placed off the page, under an opaque box, clipped away) keeps it: the graph doesn't judge where a page's drawings land (a blocker for E12o)
  - an annotation that meets an applied mark keeps its place but its appearance loses every original it drew, including drawings of it outside the mark, until E12d removes such annotations whole
- **Measured residuals** (review round 1): a kept clip whose right edge lies 40 or 150 points past the line gave the Jo and Bartholomew files different content (the edge is past the 2 em reach), so the clip-edge item above is a hard blocker for E12o, not a refinement.

### 3.4 Paths, shadings and patterns (E12h)

- **Paths are cut, not hidden.** A subpath with no point or control point inside the area stays: its shape inside follows from points outside. A stroked subpath with points inside is split at the area's edge (lines exactly, Béziers by de Casteljau subdivision) and the pieces inside go. A filled subpath wholly inside goes; one that crosses is flattened within 0.05 pt and clipped against the area as a polygon. A subpath the budget can't clip goes whole. A clip is never the answer, since it keeps the geometry in the file.
- **Shadings.** Axial and radial shadings (types 2 and 3) carry no drawn detail and stay. Function-based and mesh shadings (types 1, 4 to 7) that meet an area go whole.
- **"A pattern goes whole"** means the operator that paints with it (the fill, the stroke or the `sh`) leaves the content, and the pattern leaves the resources when §3.3's graph shows nothing else draws it. Tiling patterns and shading patterns of types 1 and 4 to 7 that meet an area go whole.
- **Soft-mask groups** (`/SMask` in an `ExtGState`, its `/G` form) are owners on the draw path (§3.3): their content under an area is removed like a form's.

### 3.5 Image pixels (E12k)

- **Pixels are blanked in the image data.** Every pixel whose square meets the area, plus one pixel of margin for interpolation, takes the fill colour, in the image and in its `/SMask` or `/Mask`; `/Alternates`, `/OPI` and object-level `/Metadata` go.
- **Decoders and encoders.** DCT decodes with `zune-jpeg` and re-encodes with `jpeg-encoder`, from the pixels only: no APPn segment (EXIF thumbnails included) passes through. JPX decodes with `hayro-jpeg2000`, CCITT with `hayro-ccitt` and JBIG2 with `hayro-jbig2`; they, Flate and LZW re-encode as Flate. A JBIG2 image is decoded with its `/JBIG2Globals`, and the shared globals stream is never edited. All of these crates are in `Cargo.lock` already (through `hayro`, E3h and `laminapdf-extract`), so E12k adds direct dependencies, not new code.
- **What can't be decoded goes.** An image that can't be decoded or exceeds the image limits goes whole, and the report says "removed whole".
- **Determinism.** `zune-jpeg`'s SIMD and scalar paths can round differently, and float maths may differ between targets. E12k pins the scalar path (or records that both paths give the same pixels on the fixtures) so native and `wasm32` write the same bytes.

### 3.6 Fonts and tags (E12m)

- **Fonts.** Each font whose shown glyphs changed loses the `ToUnicode` and `/Differences` entries for codes nothing shows any more, and its program is cut to the glyphs still shown: TrueType, CFF and OpenType through `subsetter`; Type 1 by editing `CharStrings` (decrypt, drop, re-encrypt); Type 3 by dropping `/CharProcs`. `/CharSet` and `/CIDSet` are rewritten to match. A program that can't be cut is a warning that needs acknowledgement (§5): it can reveal which letters the font held, not their order.
- **Tags.** A structure element whose marked content lost glyphs loses `/ActualText`, `/Alt` and `/E`, and so does every ancestor whose text included it (ADR 0022 §4's pruning for emptied elements). Any element whose `/ActualText`, `/Alt`, `/E` or `/T` holds a term loses that entry too, wherever it sits. Named property lists in `/Properties` ([#929](https://github.com/laudebugs/laminapdf/issues/929)) and form-level structure elements ([#928](https://github.com/laudebugs/laminapdf/issues/928)) are cleared: E11h could leave them listed, redaction can't. A figure whose image was blanked loses its `/Alt`.

### 3.7 The overlay

The overlay is drawn last, as a content stream of its own appended to the page's `/Contents` and tagged as an `Artifact`: the fill box and, if set, `/OverlayText` in Helvetica, repeated when `/Repeat` is true. Keeping it apart lets §5's render check draw the page without it.

## 4. Scrubbing every other layer (E12d, E12l)

**The terms.** The apply dialog shows every term, editable, and the person confirms them; the confirmed list is the payload's `terms`, with a search's matches outside page text added (E12e).

- **Default terms are whole stretches.** Each applied mark contributes the whole text it removed on each line (a name broken across two lines gives one term per line). Single words are offered beside them, unticked, only when a word has four characters or more and isn't on the document language's stopword list, so "the", "home" or "will" never become terms by accident.
- **How a term matches.** After NFKC (tables pinned, §11), case folding and whitespace collapse, a term matches as a whole-word sequence (Unicode word boundaries, UAX #29) in text: strings, XMP text nodes, text extracted from content and attachments. In scripts written without spaces (Han, Hiragana, Katakana, Thai, Lao, Khmer, Myanmar) it matches as a substring.
- **Short terms are kept, matched narrowly.** A term under three characters (initials, a two-digit value) would match everywhere inside text, so it is matched only as an exact whole value: a field value, an Info entry, an outline title or a label equal to it. It is never dropped silently.
- **What isn't searched is said.** A term not searched in some layer (a short term inside longer text, a body that can't be read) is a report warning that needs acknowledgement before saving (§5).

**Replacements have a fixed text.** A match in a string is replaced with `[redacted]`, never shortened in place, so the remaining string doesn't encode the length. Strings are compared after decoding (PDFDocEncoding, UTF-16, UTF-8 and hex strings), so an encoded copy can't slip through.

| Layer | Action | Todo |
| --- | --- | --- |
| Annotations | One whose rectangle meets an area goes, with its popup and replies; elsewhere, a match in `/Contents`, `/T`, `/Subj`, a reply, or `/RC` (matched across XHTML spans, then rewritten as plain text) is replaced and the appearance regenerated with E4's builders, or the annotation goes when it can't be | E12d |
| Form fields | A widget meeting an area loses its appearance and its field's `/V` and `/DV`; a match in a value, `/Opt`, `/RV`, `/TU` or `/MK` captions is replaced and the appearance regenerated (E8c); field `/AA` scripts go with all scripts; XFA goes (`RemoveXfa`) | E12d |
| Actions and navigation | Every action is searched: `URI`, `GoToR` and `Launch` file specifications (`/F`), `SubmitForm` URLs, remote `/D` names; a match replaces the string or removes the action. Matching outline titles and page labels are replaced; a matching named-destination name is renamed (`redacted-1`, …) with every reference | E12d |
| Scripts | All JavaScript goes on apply (document scripts, `/OpenAction`, every `/AA`), as `StripActiveContent` removes it; the report lists it | E12d |
| Metadata | Info and every XMP packet (document, page, image, font) are searched; matches are replaced and XMP is written again without its original padding; XMP thumbnails (`xmpGImg`) go, and object-level XMP of an edited image goes | E12l |
| Private data | `/PieceInfo` goes whole, on every object: it can't be read reliably, so it isn't searched | E12l |
| Attachments | Every embedded file is found wherever it sits: the `/EmbeddedFiles` tree, `/AF` (on the catalog, pages, annotations and structure elements), File Attachment annotations, `/Collection` portfolios, RichMedia and 3D assets. Names and descriptions are replaced. A body that isn't plain text or a ZIP-based office file parsed within the budget can't be searched, and that is a leak, as is a match. The ZIP reader is a small one in `laminapdf-ops` (central directory, stored and deflated members) over `miniz_oxide`, already a core dependency (MIT, Apache-2.0 or Zlib), with the members' XML read by `quick-xml` (MIT), already under the XMP reader, so it adds no crate and little to the WebAssembly module; the fix is **Remove attachment** | E12l |
| Other catalog layers | `/OCProperties` group names, article thread info (`/Threads`, `/I`), `/SpiderInfo` and web-capture content-set names are searched and replaced; page `/Templates` (named, hidden pages a script can spawn) can't be marked, so a template holding a term is removed from the names tree with its page, and listed | E12l |
| Thumbnails | Every `/Thumb` goes on every page | E12l |
| After the signature override | With `invalidate_signatures`, `/DSS` (certificates, CRLs, OCSP, VRI) goes with the signatures, and each signature widget's appearance (which can show a signer's name) is removed | E12l |

**Unmarked copies.** Text that matches a term elsewhere in page content is not removed: the person chose what to mark. The apply dialog lists visible copies ("The same text appears unmarked on pages 5 and 9") with **Mark them too**, and the report repeats them as a warning row. A copy the person can't see (in an off layer, invisible or white text) is a leak, with **Mark them too** as its fix: nobody chose to keep what they couldn't see. A page template holding a term is removed (the row above), never left as an unmarked copy.

## 5. The verification report and the leak gate (E12i, E12j)

`ApplyRedactions` runs `verify_redactions` on its own result before it returns. G10's ten rows are the report's sections, plus "Fonts", "Unmarked copies" and "Terms not searched", thirteen in all:

| Row | Check | On failure |
| --- | --- | --- |
| Page text | Every reachable content stream (pages, forms drawn or not, marked-content `/Stm` references, soft-mask groups, patterns, Type 3 procedures, appearances), read with `laminapdf-extract`, invisible text included: no glyph inside an applied area | Hard: the op fails |
| Text positions | Every gap on an affected line is the §3.2 width; no `Tw` or `Tc` on such a line; the residual named | Hard; the residual is a warning |
| How the pages look | The edge renders each changed page with the overlay stream left out, and each area must show only the page background or a blanked image's fill (E12j) | Leak |
| Images and drawings | Every image drawn in an area is decoded and its pixels there checked directly; no path point or control point inside an area | Hard |
| Comments and form fields | No term in any annotation or field string, appearance text or XFA | Hard |
| Document information | No term in Info or any XMP packet; no `/PieceInfo` | Hard |
| Bookmarks, links and page labels | No term in titles, destination names, labels or action strings | Hard |
| Accessibility tags and alt text | No term in `/ActualText`, `/Alt`, `/E` or `/T`, and no glyph-losing element keeps them | Hard |
| Fonts | No `ToUnicode` entry for a removed code; every changed font cut, or acknowledged | Warning that needs acknowledgement |
| Earlier versions | The save will be a full rewrite: one revision, no free-list entries, no object the trailer doesn't reach, object streams written fresh, a fresh `/ID[0]` (§6) | Hard |
| Attachments | No term in an attachment, and every body searchable | Leak |
| Unmarked copies | Visible copies listed; hidden ones (off layers, invisible or white text) | Visible: warning; hidden: leak |
| Terms not searched | A term or layer left out of the search (§4) | Warning that needs acknowledgement |

- **Hard failures roll back.** A hard row that fails means a bug in the removal or the scrubbers, so the op fails with `redaction-incomplete`, the transaction rolls back and nothing is saved, as `sanitise-incomplete` does.
- **The report lives in the overlay.** The `RedactionReport` the op wrote is part of the document state, with the overlay generation it was computed at, so an undo of the apply clears it and the SDK, the CLI and the reader all see the same one. Any op after it (a fix such as `DeleteAttachment`) makes it stale.
- **A stale report is recomputed by the save.** `verify_redactions` stays a pure read: it returns a fresh report and stores nothing, which is what **Check again** shows. The save is what decides: when the stored report is stale it runs `verify_redactions` on the current state first, and blocks or proceeds on that result. So an SDK or CLI user who removes a leaking attachment and saves needs no extra call.
- **Leaks block the save.** A leak is something the person can fix (an attachment to remove, a hidden copy to mark) or that only the edge can see (the render check). The op succeeds and records the report; every save, `save_copy` included, is refused with `redaction-leak` while the current report (recomputed if stale) holds a leak, and warnings needing acknowledgement block it until `SaveOptions` acknowledges them by row. There is no override for a leak: the fixes are an op or undo.
- **The save checks again, on its own bytes.** Whenever a save includes an applied redaction, the planner writes to a readable buffer first (as ADR 0007 §4 does before signing), runs the byte scan and the hard checks over what it wrote, and only then commits to the sink. A finding fails the save with `redaction-leak`, and nothing reaches the sink. The desktop may buffer to a temporary file, since the bytes in it are already redacted. On the web the buffer lives in WebAssembly memory; a save that can't allocate it fails with `limit-exceeded` before anything is written, and the apply dialog's `Limits` check (§8) suggests the desktop app first. With a pending `Sign`, the scan runs on the rewrite, before signing: the signing revision adds only the signature dictionary, its field and appearance, and `/DSS`, which the scan doesn't need to see again.
- **The byte scan reads text-bearing objects only.** It searches every string, every name (with `#xx` escapes decoded: old-style `/Dests` keys, resource keys, `/BaseFont`, `/FontName`, an image's `/Name`), and every decoded stream that holds text (XMP, scripts, attachments' text, appearance and form content through extraction), for each term in each encoding §4 names, with §4's matching rule applied to the decoded characters. It skips font programs, image data and ICC profiles, whose bytes would match a short term by chance and make a file unsaveable; §3.5 and §3.6 check those directly.
- **The scan leaves accepted copies alone.** Page and form content is the business of the verify rows ("Page text", "Unmarked copies"), so the byte scan skips content streams and the visible unmarked copies the report lists and the person accepted, by location (owner and glyph range). Every other match is a finding. The four-extractor suite (E12f) is the external proof; this scan is the one each apply pays for.
- **The report holds no document text.** JSON, schema `laminapdf.redaction/1`: one section per row with its result, how it was checked, object numbers and counts. Terms appear only as ordinals with a count ("term 3: 2 matches"), never as text, hashes or lengths, since a hash of a short name can be reversed by guessing. **Copy as text** follows the same rule. The panel shows the terms themselves from the session, which already holds them.
- **The claim matches the checks.** G10's "All 10 checks passed. Nothing you redacted can be found in the file" becomes "All 13 checks passed. The text under your marks, and the copies listed here, can't be found in the file." E12j records the change as a deviation in the area document.

## 6. Saving and the save constraint

`MarkRedaction` is an annotation and saves like one. `ApplyRedactions` requires a rewrite: `RequiresRewrite` on an unsigned file and `Conflict` on any signed one, because a rewrite changes the bytes a signature covers (ADR 0007 §2, §3).

| Constraint | `MarkRedaction` | `ApplyRedactions` | What the user sees |
| --- | --- | --- | --- |
| `Free` | Incremental save | Full rewrite, one revision; the planner adds `RewriteReason::Redaction` | Status bar: "Saving now keeps the marks only; nothing is removed until you apply" (G08); after applying, the report |
| `AppendOnly`, approval signatures only | Allowed, incremental | `Conflict` | The confirm dialog names each signature that will be removed (G10, `signed`) |
| `AppendOnly`, DocMDP P1 | Violation: `Conflict` | `Conflict` | The constraint banner on the first mark |
| `AppendOnly`, DocMDP P2 | Violation: `Conflict` (P2 allows no annotations) | `Conflict` | As P1 |
| `AppendOnly`, DocMDP P3 | Allowed, incremental | `Conflict` | As approval |
| `AppendOnly`, FieldMDP or `/Lock` | Allowed (a mark is no field change) | `Conflict` | As approval |
| `AppendOnly`, usage rights (UR3) | Allowed when the rights grant `/Annots /Create` (and `/Modify`, `/Delete` for editing and deleting marks), else a violation | `Conflict` (a rewrite drops the rights signature) | The usage-rights banner, as in E9 |
| `RequiresRewrite` (another reason pending: a sanitise, a repaired base, encryption changed) | Joins the full rewrite | Joins the full rewrite | As `Free` |
| `Conflict` | Save refused unless overridden | Save refused unless overridden: with `invalidate_signatures`, the full rewrite removes the signatures' `/V` and `/Perms` entries and keeps the fields unsigned (ADR 0007 §3), and §4's override row removes `/DSS` and the signature appearances; **Save a copy** writes a new file and leaves the original | G10's signature notice; redact, then sign again |
| Leak in the current report | — | Every save that includes the applied redaction is refused (`redaction-leak`), whatever else is pending | The danger strip and the disabled Save with its reason (G10) |

- **Order in one save** is ADR 0007 §4's: the redaction's full rewrite first, scanned (§5), then a pending `Sign` as an incremental revision on top. The output has exactly two revisions and no redacted content in either (E12n's test, moved from E10d).
- **A fresh random `/ID[0]` (decided by the owner on 2026-12-03, [#967](https://github.com/laudebugs/laminapdf/issues/967)).** The decision is a stated exception to ADR 0007 §5, which otherwise keeps `/ID[0]` and derives it from a hash of the content for a new document. For a file Lamina PDF built (deterministically) or another producer hashed, `/ID[0]` then confirms a guess at the redacted text. E12n builds the exception: a save that applies a redaction writes a fresh random `/ID[0]` from the save's entropy seed (E11b). An R2–R4 encrypted file, whose key depends on `/ID[0]`, has its `/U` computed again for the new identifier (`/O` doesn't depend on `/ID[0]`); this is the stated exception to the rule #901 and #958 fixed. The identical-bytes test of §3.2 fixes the seed, so both outputs share one fresh `/ID[0]`, and asserts it differs from the source's.
- **An encrypted base stays encrypted.** The rewrite re-encrypts every object (E11b), and the earlier ciphertext revisions go with the rest.
- **A mark over a signature's appearance** shows a warning row in the review list (G08); applying it removes the appearance, and the signature is invalidated by the rewrite anyway.

Each `would_violate` verdict above is a test on `fixtures/signed/` (no certification, P1, P2, P3, FieldMDP lock, usage rights), since a misclassified op is a security bug. E12b also checks the usage-rights verdicts of `UpdateAnnot` (`/Modify`), `DeleteAnnot` (`/Delete`) and `SetReviewState` (`/Create`) on marks.

## 7. Crate and package changes

| Where | Change | Todo |
| --- | --- | --- |
| `laminapdf-ops` | `Redact` annotation writing keys (with the other annotations' writers); `AnnotSpecPatch::Redact` | E12b |
| `laminapdf-ops` | `MarkRedaction`; `redaction_marks`, `redaction_selection` (over `laminapdf-extract`'s glyph boxes) | E12b |
| `laminapdf-content` | Line re-layout with absolute `Tm`s, `Tw`/`Tc` reset, the overlay stream; recursive copy on write, the draw graph and pruning (as built, in `laminapdf-ops`' `redaction/apply/`, over the content IR); path cutting and polygon clipping; image blanking | E12c, E12g, E12h, E12k |
| `laminapdf-ops` | `ApplyRedactions` and its parts, behind `cfg(laminapdf_unstable_redaction)` until E12o; the scrubbers over E11d's walk; fonts and tags | E12c to E12m |
| `laminapdf-ops` | `verify_redactions`, `RedactionReport`, the report in the overlay with its generation | E12i |
| `laminapdf-save` | `RewriteReason::Redaction`, recomputing a stale report, the buffered save-time scan, the fresh `/ID[0]`, the acknowledgement option | E12n |
| `laminapdf-text` | `find_sensitive`, the pattern library | E12e |
| `laminapdf`, `laminapdf-wasm`, `@laminapdf/sdk` | The ops and functions, the report type, examples, `fixtures/ops/v1/` samples | E12b, E12o, E12e |
| `@laminapdf/ui` | Redact mode, the Redact toolbar, the review panel and inspector, the preview (E12b); the apply dialog with the terms list, the verification report panel, the blocked Save and its fixes (E12j); the Find sensitive tab (E12e) | E12b, E12j, E12e |
| `apps/web`, `apps/desktop` | The render check over the worker's and the engine's renderer; the large-file suggestion | E12j |

**The gate is a compiler `cfg`, not a Cargo feature.** A Cargo feature would be reachable by anyone (`--all-features` in CI and in `cargo xtask since`, docs.rs's builds, a dependent crate turning it on). Instead the partial op sits behind `#[cfg(laminapdf_unstable_redaction)]`, set only through `RUSTFLAGS="--cfg laminapdf_unstable_redaction"`, as tokio's `tokio_unstable` is. The workspace's `[lints.rust] unexpected_cfgs` declares it. A dedicated CI step (`cargo xtask check redaction`, on the Linux x64 leg) lints (clippy, native and `wasm32`) and tests `laminapdf-content` and `laminapdf-ops` with the flag in its own target directory. The published artefacts are checked to lack the op: the packaged crates build without the flag, `cargo xtask check since` fails when any published crate's rustdoc JSON names `ApplyRedactions` or `PlacedText`, and the WebAssembly smoke test greps every built module's `.d.ts`. E12o removes the `cfg`.

**The partial op is safe only because it is gated.** Between E12c and E12o it removes less than a redaction must: E12c failed closed only for marks that reach into a form, and E12g copies the forms it can and refuses the rest; pattern cells, annotation appearances, soft masks, paths and images under a mark stay in place until E12h, E12k and E12d, and the other layers until E12d, E12l and E12m. Nothing outside the `cfg` builds may call it.

## 8. Differences between the shells

The shells behave the same, and E12 adds no server feature: nothing leaves the device.

| Area | Flag | Web | Desktop |
| --- | --- | --- | --- |
| Engine | none | The content-edit WebAssembly module (with the image decoders) loads when Redact mode opens; the base module has no `ApplyRedactions` and answers `extract-module-not-loaded` | Built in |
| Large files | none: the web `Limits` | Above the limits, the apply dialog suggests the desktop app before applying (G10) | No suggestion |
| Render check | none | The worker's renderer | The engine's renderer |
| Recovery copy | none | Dropped once the redacted file is saved, since it holds the unredacted document and the terms | The same |
| Phone | none: breakpoints | Redact isn't offered; More shows "Redact on a larger screen" (G08) | Not applicable |

No `Platform` capability flag is new: the differences are the module load and `Limits`, which exist already. The web reader's network indicator never counts a request for E12, because none is made. Hosted collaboration ([E18g](../../todos/ready/E18g-leases-and-base-revisions.md)) inherits three requirements: a redaction purges every earlier base the server keeps, the terms never sync, and each client purges its recovery copy.

## 9. Todos

Each todo is one reviewable pull request under about 1,500 changed lines. The ready set had two todos, E12c and E12d, that each held several separately hard pieces, so this plan splits them into eight, splits the completion into three (check, save, release), and adds the interface as its own todo. `ApplyRedactions` stays behind the `cfg` from E12c until E12o, so no partial redaction is ever public.

| Todo | Scope | Depends on | Size |
| --- | --- | --- | --- |
| [E12b](../../todos/done/E12b-mark-and-review.md) | `MarkRedaction`, `AnnotSpecPatch::Redact`, `redaction_marks()`, `redaction_selection()` (§3.1, the derived terms), the mark's appearance; Redact mode, the review panel, the preview; E4f's covered-text notice offers the tool | E4b, E5b, E12a | L |
| [E12c](../../todos/done/E12c-apply-content-removal.md) | `ApplyRedactions` behind the `cfg`; areas from marks; text removal; the placeholder and line re-layout (§3.2); the overlay stream; removal of applied marks | E7c, E7e, E11h, E12b | L |
| [E12p](../../todos/done/E12p-glyph-ink-boxes.md) (split from E12c) | Per-glyph ink boxes for outline fonts (#969), before E12o | E12c | M |
| [E12t](../../todos/done/E12t-ink-boxes-std14-and-cff.md) (split from E12p) | Ink boxes for the standard 14 and the CFF and Type 1 programs, before E12o | E12p | M |
| [E12q](../../todos/done/E12q-strip-covered-placeholder.md) (split from E12c) | The strip's covered text through the placeholder layout (#926) | E12c | L |
| [E12r](../../todos/done/E12r-redact-fuzz.md) (split from E12c) | The `redact` fuzz target and the pdf.js and PDFium extraction differential, before E12o | E12c | M |
| [E12g](../../todos/done/E12g-draw-graph-and-copy-on-write.md) (new) | Recursive copy on write, shared `/Resources` and `/Contents`, the draw graph, pruning, the reachability check (§3.3) | E12c | L |
| [E12h](../../todos/ready/E12h-paths-shadings-patterns.md) (new) | Path cutting, shadings, patterns, soft-mask groups, unknown operators and PostScript XObjects (§3.1, §3.4) | E12g | L |
| [E12k](../../todos/ready/E12k-image-pixels.md) (new) | Image pixel blanking with the decoders and encoders (§3.5) | E12g | L |
| [E12d](../../todos/ready/E12d-scrub-annotations-fields-actions.md) (narrowed) | Terms, the fixed replacement, annotations, fields, actions and navigation, all scripts (§4) | E8c, E11d, E12c | L |
| [E12l](../../todos/ready/E12l-scrub-metadata-attachments.md) (new) | Metadata and XMP, `/PieceInfo`, attachments wherever they sit, other catalog layers, thumbnails, `/DSS` after the override (§4) | E11d, E12c, E12d | L |
| [E12m](../../todos/ready/E12m-fonts-and-tags.md) (new) | Font residue and the structure tree (§3.6; #928, #929 for redaction) | E7i, E12c, E12d | L |
| [E12i](../../todos/ready/E12i-verify-and-report.md) (new) | `verify_redactions` and every row of §5, the report in the overlay (and the ignored `/RO` E12c can't report yet); `redaction-incomplete` and `redaction-mark-missing` exist since E12c | E12d, E12h, E12k, E12l, E12m | L |
| [E12n](../../todos/ready/E12n-save-scan-and-rewrite.md) (new) | The save: recomputing a stale report, the buffered byte scan, `redaction-leak`, acknowledgements, `RewriteReason::Redaction`, the fresh `/ID[0]`, the redact-then-sign test | E10d, E12i | L |
| [E12o](../../todos/ready/E12o-ungate-and-sdk.md) (new) | Removes the `cfg`; library parity (`laminapdf`, `@laminapdf/sdk`, the JSON schema, `fixtures/ops/v1/`); G.06 core and `pdf` | E12n, E12p, E12r | M |
| [E12j](../../todos/ready/E12j-apply-dialog-and-report.md) (new) | The apply dialog with the terms list, the report panel, the render check, the blocked Save and its fixes, e2e on web and desktop; G.06 web and desktop | E12b, E12o | L |
| [E12e](../../todos/ready/E12e-sensitive-search.md) | `find_sensitive`, the pattern library, the Find sensitive tab; G.07 | C5b, E12b, E12j | M |
| [E12f](../../todos/ready/E12f-leak-tests.md) | The fixture set, the four-extractor harness, the revision check, the nightly and PR lanes; round close | E12e, E12o, T2b, X3a | M |

The order that matters: E12b, then E12c; then E12g and E12d in parallel; then E12h and E12k after E12g, and E12l and E12m after E12d (they reuse its term matcher); then E12i, E12n and E12o; then E12j, E12e and E12f. [E18g](../../todos/ready/E18g-leases-and-base-revisions.md) waits on E12o, where `ApplyRedactions` becomes public.

**Size watch.** E12c (removal, the line re-layout with alignment and columns, the overlay, the gate) and E12l (many layers plus the ZIP reader) are the two most likely to pass the budget. If E12c does, the alignment and column rules split out as a todo of their own before E12g; if E12l does, attachments split out.

## 10. Fixtures

Lamina PDF's own builders write every new fixture (`MIT OR Apache-2.0`), from a generator test in `crates/laminapdf-ops/tests/` run with `UPDATE_GOLDEN=1`, with provenance in a new `fixtures/redaction/` section of `fixtures/README.md`. Each file carries secret markers (`SECRET-<layer>-<n>`, plus realistic values for E12e) and an `.expected.json` listing where they are.

- **Text** (E12b, E12c): `text-line.pdf` (a name in a `TJ` line); `width-a.pdf` and `width-b.pdf` (the same page with names of different widths, standard 14 fonts not embedded, text and area marks); `text-justified.pdf` (`Tw` and kerning); `text-centred.pdf`, `text-right.pdf` and `text-rtl.pdf` (aligned lines, in width pairs); `text-columns.pdf` (two columns on one baseline); `text-short-terms.pdf` (initials, a two-digit value and a CJK name, also in a field and Info); `text-split-bt.pdf` (one visual line in several text objects); `text-area-mark.pdf` (an area drawn around a name); `text-td-words.pdf`; `text-type0.pdf` (Identity-H with `ToUnicode`); `text-type3.pdf` (one with a zero `/FontBBox`); `text-ocr.pdf` and `text-ocr-misaligned.pdf` (scans with invisible text, one offset from the ink); `text-white.pdf`; `partial-glyph.pdf`; `bx-ex.pdf`.
- **The draw graph** (E12g): `form-shared.pdf` (a form on two pages and twice on one); `form-nested.pdf` (page → form → form); `resources-shared.pdf` and `contents-shared.pdf` (two pages sharing one dictionary or stream).
- **Graphics** (E12h, E12k): `image-dct.pdf` (with EXIF APP1), `image-jpx.pdf`, `image-flate-smask.pdf`, `image-ccitt.pdf`, `image-jbig2-globals.pdf` (globals shared by two images), `image-inline.pdf`, `image-shared.pdf`, `image-undecodable.pdf`, `smask-group.pdf`, `path-signature.pdf`, `path-background.pdf`, `shading-mesh.pdf`, `pattern-tiling.pdf`.
- **Layers** (E12d, E12l, E12m): `layers.pdf` with the secret in a comment thread, `/RC` split across spans, a FreeText appearance, a field value, `/Opt` and `/TU`, a URI action, a `GoToR` file name, an outline title, a destination name, a page label, a script; `catalog.pdf` with Info, XMP with an `xmpGImg` thumbnail, object-level XMP, `/PieceInfo`, an attachment in the name tree, a `.docx` attachment, an `/AF` on a structure element, a File Attachment annotation, an off layer holding the secret, a page template, a thread, `/Thumb`; `tagged.pdf` (`/ActualText`, `/Alt`, `/E`, a named property list, a form with structure elements); `font-subset.pdf` (TrueType), `font-type1.pdf` and `font-cidset.pdf`.
- **History and structure** (E12n): `history.pdf` (three revisions, the secret in the first only); `objstm.pdf`; `encrypted.pdf` (R6) and `encrypted-r4.pdf` (the `/ID[0]` change); `signed-dss.pdf` (with `/DSS`); `fixtures/signed/*` for §6, the usage-rights files included.
- **Search** (E12e): `sensitive.pdf` with documentation-only values: emails at `example.org`, the Luhn-valid test card `4111 1111 1111 1111`, the IBAN `GB82 WEST 1234 5698 7654 32`, the NI number `QQ 12 34 56 C` and UK postcodes, each also in a comment and in Info.
- **Marks from other tools:** none committed (no licensable Acrobat file); E12b's builder writes marks in Acrobat's shape, one with `/RO`, and the manual Acrobat check is in its acceptance.

## 11. Tests

Each op gets the tests its todo lists ([ADR 0018](../../decisions/0018-test-strategy.md)). "Round-trip" means lamina, pdf.js and PDFium open the output and show the same page count and the text outside the marks, and `qpdf --check` passes.

| Op or function | Unit | Golden | Round-trip | Differential | Fuzz | e2e |
| --- | --- | --- | --- | --- | --- | --- |
| `MarkRedaction`, `redaction_selection` (E12b) | the annotation's keys and appearance; review state; §3.1's selection on the text fixtures; the `would_violate` table of §6 | the mark's appearance | lamina, pdf.js and PDFium read the mark; qpdf `--check`; Acrobat shows it as a mark (manual) | — | `ops_json` | Playwright and WebdriverIO: mark text, mark an area, accept, reject, preview |
| `ApplyRedactions`, text (E12c; its fuzz target, differential and golden outputs moved to [E12r](../../todos/done/E12r-redact-fuzz.md)) | §3.2 gaps, the ragged line, the snapped area; a token scan of every content stream for the removed codes | `width-a` and `width-b` save to the same bytes | the readers show no removed text | pdf.js and PDFium extract the same text as lamina outside the marks | a new `redact` target: random marks on every fuzz seed; its oracle is the full `verify_redactions` plus a marker scan | — |
| Draw graph (E12g) | each sharing case; no pre-apply version reachable; pages without marks unchanged | — | — | — | `redact` | — |
| Graphics (E12h, E12k) | path cutting; pixel blanking per codec, checked by decoding; JBIG2 globals untouched; no APPn passed through | the graphics outputs | hayro and PDFium render each area without the overlay as background or fill | — | `redact` | — |
| Layers (E12d, E12l, E12m) | each row of §4 and §3.6 on its fixture | the scrubbed `layers.pdf` | `laminapdf reveal` lists no term | — | `redact` on mutated `layers.pdf` | — |
| `verify_redactions` (E12i) and the save (E12n) | each row; a broken scrubber fails with `redaction-incomplete`; a leak refuses `save` and `save_copy`; a fix op followed by a save recomputes the stale report; the save-time scan catches a leak a stale report missed; `/ID[0]` differs from the source's | `RedactionReport` JSON per fixture | one revision; T2b's `check` gives no `covered-text`, `redaction-not-applied` or `text-in-earlier-revision` | — | — | — |
| Redact then sign (E12n) | — | — | two revisions; pyHanko validates; no secret in either | — | — | — |
| Interface (E12j) | Vitest for the dialog, the terms list, the panel, the blocked Save, Copy as text holding no term | — | — | — | — | Playwright and WebdriverIO: apply, see the report, fix a leak, save; axe on each screen |
| `find_sensitive` (E12e) | positive and negative samples per pattern; regex errors and bounds | — | — | — | the regex input | search, mark, apply, verify the text is gone |
| Leak suite (E12f) | — | — | pdf.js, PDFium, pypdf (text, metadata, outlines, annotations, attachments) and pdftotext (an external CLI, ADR 0019) recover no marker; `qpdf --qdf` output grepped in every encoding; pixels checked directly | the four tools against each other | — | — |

Across every op:

- apply then undo leaves the overlay empty (the report with it) and the next save byte-identical (ADR 0006 §3), and redo re-applies the same bytes;
- the same marks and seed save to the same bytes on native and `wasm32`; E12b pins the Unicode normalisation tables' version so terms match the same way everywhere;
- no document text appears in an error message, a log line, a crash report or the exported report, and a test greps each for the fixtures' markers;
- the corpus tier marks each corpus page's first text run and applies it, with no panic and every row of §5 passing;
- new fuzz targets add `fixtures/regressions/<target>` folders that join `laminapdf-model`'s regression guard list.

## 12. Decisions on the open questions

1. **Glyph-position leaks: fixed placeholder advance or absolute repositioning?** The fixed placeholder advance, with no opt-out: decided by the owner on 2026-12-03 ([#966](https://github.com/laudebugs/laminapdf/issues/966)). It applies across the visual line, with justified lines made ragged and area marks over text snapped (§3.2), and E12c builds it.
2. **Partially covered glyphs: any intersection or a coverage threshold?** Any intersection of positive area, with per-glyph ink boxes (§3.1). Not referred: a threshold can only leave ink beside the box, and the preview shows over-removal before anything is applied.
3. **`/ID[0]` on a redaction save.** A fresh random one: decided by the owner on 2026-12-03 ([#967](https://github.com/laudebugs/laminapdf/issues/967)), as a stated exception to [ADR 0007 §5](../../decisions/0007-save-planner.md#5-writers) (§6). E12n builds it.
4. **Does the hidden-content strip follow?** For covered text, yes, with the fixed advance (§3.2), in [E12q](../../todos/done/E12q-strip-covered-placeholder.md) (split out of E12c), which closes [#926](https://github.com/laudebugs/laminapdf/issues/926).
5. **Hidden text inside Form XObjects ([#927](https://github.com/laudebugs/laminapdf/issues/927)).** For the sanitiser, the owner decided on 2026-12-03 to edit a shared form only when every place that draws it hides the text. Where the drawings differ, the text stays and is reported, so visible text never changes. No todo builds this rule yet. Redaction is unaffected: it always copies along the draw path (§3.3).
6. **Unapplied marks and the sanitiser ([#907](https://github.com/laudebugs/laminapdf/issues/907))** stay as decided: `StripAnnotations` keeps them. Apply first, then sanitise (ADR 0007 §4).
7. **Can a leak be saved anyway?** No. `redaction-leak` has no override; the fixes are an op or undo (§5).
8. **Which terms are scrubbed elsewhere?** By default the whole removed stretch per line; single words only when offered (four characters or more, not stopwords) and ticked; whole-word matching in spaced scripts, substrings in scripts without spaces; short terms as exact whole values; every term confirmed in the apply dialog, and anything left unsearched acknowledged (§4).
9. **The gate:** a compiler `cfg`, not a Cargo feature (§7).
10. **Fonts that can't be cut** are a warning the person acknowledges before saving (§3.6, §5).
11. **Scripts:** all JavaScript goes on apply (§4); a redacted file has no reason to keep any, and searching scripts for terms is unreliable.
12. **The plan's location:** `docs/plans/editor/`, as E1 to E11 use.

Redaction is the feature where a quiet bug does the most harm, so this plan makes every gap visible: removal goes wider rather than narrower, the op checks its own result and rolls back, the save checks the bytes it writes and refuses while anything leaks, and four other tools have to agree that nothing is left. With #966 and #967 decided, E12b can start, and E12c after it.
