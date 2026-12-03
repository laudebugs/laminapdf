# E12: redaction

**Status:** Draft

E12 lets a person mark what must go, review the marks, and apply them so the text, pixels and paths under them leave the file for good, along with every copy of the same text in comments, fields, metadata, bookmarks, tags and earlier revisions. Today Lamina PDF can only find a failed redaction ([T2a](../../todos/done/T2a-covered-text-flag.md), [T2b](../../todos/done/T2b-check-failed-redactions.md)) and strip whole categories of hidden content ([E11](e11-security-and-sanitisation.md)); nothing removes content under a chosen area. The owner is asked to approve four things: the two ops (§2), the placeholder rule for glyph positions (§3, [#966](https://github.com/laudebugs/laminapdf/issues/966)), the save rules (§6) and the split of the round into nine todos (§8).

The round has one hard rule: **a redaction removes, it never hides, and it fails closed.** A box over text is not redaction (research [04 §10.1](../../research/pdf/04-interactive-security.md#101-drawing-a-black-box-is-not-redaction)): the Manafort filing and the 2025 Epstein releases leaked through copy and paste, and Bland, Iyer and Levchenko recovered names from the positions of the glyphs left beside a removed one. Hacker News users ask for real redaction more each year ([R2](../../research/hacker-news/pdf-users-on-hacker-news.md#r2-ship-real-redaction-and-catch-fake-redaction-in-any-file)). So when Lamina PDF can't remove something it removes more (the whole image, the whole run) or refuses, and a check inside the op and a check before saving both have to find nothing.

- **Round:** [full-editor §E12](../full-editor.md#e12-redaction), phase 6, milestone M9 Advanced
- **Feature-plan todo:** [E12a](../../todos/done/E12a-redaction-feature-plan.md)
- **Follows:** [ADR 0005](../../decisions/0005-document-model.md) (overlay and `LaminaPdfId`s), [0006](../../decisions/0006-op-log-and-undo.md) (ops, barriers, undo), [0007](../../decisions/0007-save-planner.md) (the planner; §3 the override, §4 the order redact, rewrite, sign), [0010](../../decisions/0010-platform-adapter.md) (capability flags), [0018](../../decisions/0018-test-strategy.md) (test tiers), [0019](../../decisions/0019-supply-chain-and-licence-hygiene.md) (licences; GPL tools only as external CLIs), [0022](../../decisions/0022-content-stream-editing.md) (the content IR; §8 is what E12 builds on), [0026](../../decisions/0026-error-and-diagnostic-contract.md) (error codes), [0027](../../decisions/0027-coordinates-units-and-page-indexing.md) (coordinates)
- **Builds on:** [E4b](../../todos/done/E4b-annotation-model-and-overlay.md) (annotations), [E5b](../../todos/done/E5b-comment-threads-and-review.md) (`SetReviewState`), [E7c](../../todos/done/E7c-content-ir.md) (`ContentOps`), [E7e](../../todos/done/E7e-text-runs-and-inline-edit.md) (lines with glyph ranges), [E11d](../../todos/done/E11d-sanitiser.md) (the walk, the budget, the in-op scan), [E11h](../../todos/done/E11h-strip-hidden-content.md) (`remove_content`, `hidden_glyphs`), [T2a](../../todos/done/T2a-covered-text-flag.md) and [T2b](../../todos/done/T2b-check-failed-redactions.md) (the failed-redaction checks)
- **Design:** [G08 Redact mode](../../design/paper/sign-protect-redact.md#g08-redact-mode-mark-and-review), [G09 Find sensitive content](../../design/paper/sign-protect-redact.md#g09-find-sensitive-content), [G10 Apply and the verification report](../../design/paper/sign-protect-redact.md#g10-apply-redactions-and-verification-report)

## 1. Where things stand

E11h shipped half of the removal engine; the other half, and every layer outside the content streams, is missing.

- **What exists.** `laminapdf-content`'s `ContentOps::remove_content(&Removal)` takes out whole objects, single glyphs (as a `TJ` gap as wide as the glyph), marked-content operators and inline `/ActualText`, `/Alt` and `/E`, in one pass, and refuses what clips what follows. `laminapdf-extract`'s `hidden_glyphs` judges each glyph of a page in the same walk as the IR's recorder. `laminapdf-ops`' sanitiser walks every object under a counted `Budget` and re-checks its own work (`sanitise-incomplete`). The model reads `Redact` annotations (`AnnotSubtype::Redact`, their quads), and `laminapdf check` reports `covered-text`, `redaction-not-applied` and `text-in-earlier-revision`.
- **What is missing for redaction:**

  | Gap | Why it matters | Todo |
  | --- | --- | --- |
  | Glyph selection by area, and positions that don't encode the removed width | `remove_content` keeps the exact advance, the measurement Bland et al. use | E12c |
  | Form XObject copy on write per use | E11h edits a form in place on every page; a mark on page 3 must not touch page 5 | E12c |
  | Vector path cutting | `remove_content` removes whole objects only; a background that crosses the mark must stay | E12g |
  | Image pixel removal | Core decodes no DCT or JPX image; a clip over an image is not removal | E12g |
  | Shadings, patterns and Type 3 procedures | Mesh shadings and patterns can draw anything; E11h leaves patterns alone (#924) | E12g |
  | Annotations, fields, metadata, bookmarks, destinations, labels, attachments, scripts, thumbnails | The same text survives in other layers | E12d |
  | Structure tree `/ActualText`, `/Alt`, `/E`, named property lists, forms' structure elements | Tags repeat the text; E11h lists the last two as kept (#928, #929) | E12h |
  | Font residue | A subset font's glyphs and `ToUnicode` entries still name the removed characters | E12h |
  | Earlier revisions, object streams, the free list | Only a full rewrite of what the trailer reaches drops them | E12i |
  | The verification report and the leak gate on save | The proof G10 shows; without it a bug saves silently | E12i, E12j |
  | Pattern search (G.07) | People can't mark what they haven't found | E12e |
  | Four-extractor leak tests | The round's proof that pdf.js, PDFium, pypdf and pdftotext recover nothing | E12f |

- **The matrix.** G.06 and G.07 have carried `round = "E12"` in `docs/capabilities/manifest.toml` since X2, with the default target `round-trip` on all four surfaces and status `unsupported` (no tagged test). This plan adds no rows and changes no target (§2).

## 2. The operations

Two manifest rows, two new ops and three read functions.

| ID | What it means | Ops and functions | Target | Todos (core and `pdf` · web · desktop) |
| --- | --- | --- | --- | --- |
| G.06 | Permanent redaction | `MarkRedaction`, `ApplyRedactions`, `verify_redactions()` | round-trip | E12b, E12c, E12g, E12d, E12h, E12i · E12b, E12j · E12b, E12j |
| G.07 | Search sensitive content to redact | `find_sensitive()` (a read) producing `MarkRedaction` ops and `terms` | round-trip | E12e · E12e · E12e |

Each row flips once. G.06 flips to `round-trip` for core and `pdf` in E12i, when `ApplyRedactions` is complete and its gate is gone, and for web and desktop in E12j, when the apply dialog and report ship. Marking alone is not redaction, so E12b flips nothing. G.07 flips in E12e.

Neither op takes an ambient input: targets are typed IDs over `LaminaPdfId`s (ADR 0005), and the text to scrub is in the payload.

| Op | Payload | `ModificationClass` | `requires_rewrite` | Barrier | Todo |
| --- | --- | --- | --- | --- | --- |
| `MarkRedaction` | `{ page: PageId, area: RedactArea, look: RedactLook, author: Option<String>, nm: Option<String> }`; `RedactArea` is `Text { quads: Vec<[UserSpacePoint; 4]> }` or `Area { rect: RectPt }`; `RedactLook` is `{ fill: Rgb, overlay_text: Option<String>, repeat: bool }` | `Annotation` | false | no | E12b |
| `ApplyRedactions` | `{ marks: Vec<AnnotId>, terms: Vec<String> }`: the accepted marks to apply, and extra literal text to scrub from every layer outside the page content (a search's matches in comments or metadata) | `Document` | true | yes | E12c (gated), completed in E12i |

- **Marks are annotations.** `MarkRedaction` writes one `Redact` annotation (§12.5.6.23) with `/QuadPoints` or `/Rect`, `/IC`, `/OverlayText`, `/Repeat`, `/DA` and an appearance that draws the outline only, so the text stays readable until applied (G08). It never copies the marked text into `/Contents`. Review reuses E5b's `SetReviewState` (`Accepted`, `Rejected`, `None` for "to review"), editing the look reuses `UpdateAnnot` with a new `AnnotSpecPatch::Redact`, and **Delete mark** is `DeleteAnnot`. A mark made by another tool has no review state, so it shows as "to review".
- **Apply names its marks.** The UI passes the accepted marks' IDs, never "all accepted marks", so a replayed log applies the same ones. A mark that is gone or isn't a `Redact` annotation fails with `redaction-mark-missing`. Applied marks leave the file; rejected and unreviewed ones stay (G10).
- **`ApplyRedactions` is class `Document`.** It changes content, annotations, fields, metadata and the catalog, so `Content` or `Annotation` would understate it. Every class it could take is forbidden at every DocMDP level, so the choice changes no verdict: a signed file is `Conflict` either way (§6).
- **The terms are document text.** They sit in the op log, which the recovery copy holds, as the unredacted document does already. The exported verification report holds hashes of the terms, never the text (§5).

Three functions read without changing anything:

- `redaction_marks(doc) -> Vec<RedactMark>`: each mark's page, area, look, review state and the text under it now (E12b).
- `find_sensitive(doc, &SensitiveQuery) -> Vec<SensitiveMatch>`: matches by literal text, regular expression or built-in pattern, in page text (including invisible OCR text), comments, form fields, document information and bookmarks, each with its layer and, for page text, its quads (E12e).
- `verify_redactions(doc, &AppliedRedactions) -> RedactionReport`: the checks of §5, run again on demand ("Check again") (E12i).

## 3. Removing content under a mark

`ApplyRedactions` first turns each mark into areas in page space (quads or the rectangle through the page's rotation and `/UserUnit`, ADR 0027), then edits each content owner through the IR. The rules below are the E12c, E12g and E12h contracts.

### 3.1 Which glyphs go

**Any glyph whose box intersects a mark's area goes, whatever its visibility.** Decided in this plan: a glyph half inside the box would otherwise show half its ink beside the overlay, and a coverage threshold trades a visible leak for neater edges. The box is the glyph's advance by the font's descent to ascent (T2a's quad), widened to the font's bounding box where the ink overhangs. An overlap of zero area (shared edges) doesn't count. Invisible text (`Tr` 3 and 7, the OCR layer), white text, tiny text and Type 3 glyphs go like any other (ADR 0022 §8). The preview (G08) draws exactly the glyphs that will go, so over-removal is visible before applying.

A run the IR can't edit glyph by glyph (rotated within a run, out of order, vertical, unreadable state) loses every glyph on the mark's line within that text object, and the report says so. A page whose content can't be parsed or exceeds `max_content_operators` fails the op with `redaction-incomplete`, naming the page.

### 3.2 Where the text after a removed stretch goes

**Proposed, pending owner decision ([#966](https://github.com/laudebugs/laminapdf/issues/966)): a fixed placeholder advance.** E12c builds this, the safe option, until the owner decides.

Each removed stretch becomes a gap whose width comes from the mark, never from the glyphs:

- **A text mark** is redrawn as a box 2 em wide (of the first removed glyph's font size) at the stretch's start, and the gap is that wide.
- **An area mark** keeps the box the person drew, and the gap ends at its far edge plus a fixed 0.25 em.

Every glyph that follows the stretch in the same text object (`BT … ET`) on the same line moves by the difference, through new absolute `Tm`s written canonically, so no `TJ` number, `Tc`, `Tw` or kerning value spans a gap. Line membership comes from E7e's line grouping. The test that pins it: two fixtures that differ only in the redacted name's length save to identical bytes.

Two residual leaks remain, and the report names them under "Text positions": text in another text object on the same line keeps its place, and a justified line's end moves by the difference. The alternative, absolute repositioning, keeps the layout but leaves the gap exactly as wide as the removed text. [#966](https://github.com/laudebugs/laminapdf/issues/966) sets out both.

**The hidden-content strip ([#926](https://github.com/laudebugs/laminapdf/issues/926)).** Covered text is a failed redaction, the case this attack targets. With the fixed advance, E12c makes `StripHiddenContent` use the same placeholder for covered glyphs and keep the exact advance for off-layer, low-contrast and tiny text, where layout matters more than width. If the owner picks absolute repositioning, E11h's exact advance already matches it and #926 closes with no change.

### 3.3 Forms, paths, images, shadings

- **Form XObjects are copied per use** (ADR 0022 §3): the copy under the mark's page gets a fresh resource name, the other pages keep the original. A form drawn twice on one page is copied per `Do`. The same helper gives [#927](https://github.com/laudebugs/laminapdf/issues/927) its option 1 (copy a form per page and blank its hidden glyphs) if the owner chooses it; that would be a follow-up on E12c, outside this round.
- **Paths are cut, not hidden** (E12g). A subpath with no point or control point inside the area stays: its shape inside follows from points outside. A stroked subpath with points inside is split at the area's edge (lines exactly, Béziers by de Casteljau subdivision) and the pieces inside go. A filled subpath wholly inside goes; one that crosses is flattened within 0.05 pt and clipped against the area as a polygon. A subpath the budget can't clip goes whole. A clip is never the answer, since it keeps the geometry in the file.
- **Image pixels are blanked in the image data** (E12g). Every pixel whose square meets the area, plus one pixel of margin for interpolation, takes the fill colour, in the image and in its `/SMask` or `/Mask`; `/Alternates` and `/OPI` go. DCT images decode with `zune-jpeg` and re-encode with `jpeg-encoder`; JPX decodes with `hayro-jpeg2000` and re-encodes as Flate; Flate, LZW, CCITT and JBIG2 re-encode as Flate. All three crates are in `Cargo.lock` already (through `hayro` and E3h), so E12g adds direct dependencies, not new code, and records the content-edit WebAssembly module's size. An image drawn on another page too is copied for this use. An image that can't be decoded or exceeds the image limits goes whole, and the report says "removed whole".
- **Shadings and patterns.** Axial and radial shadings (types 2 and 3) carry no drawn detail and stay. Function-based and mesh shadings (types 1, 4 to 7) and tiling patterns that meet the area go whole, since they can draw any picture. A Type 3 glyph is a glyph (§3.1); E12g makes sure its procedure's images aren't reached anywhere else.
- **Unused resources go.** After the removals each edited owner's `/Resources` loses the fonts, images, forms and patterns nothing draws any more; otherwise the rewrite would keep them reachable.
- **The overlay** is drawn last as new page content: the fill box and, if set, `/OverlayText` in Helvetica, repeated when `/Repeat` is true, tagged as an `Artifact`.

### 3.4 Fonts and tags (E12h)

- **Fonts.** Each font whose shown glyphs changed loses the `ToUnicode` and `/Differences` entries for codes nothing shows any more, and its embedded program is re-subset to the glyphs still shown (TrueType, CFF and OpenType through `subsetter`; Type 3 by dropping `/CharProcs`). A Type 1 program, which `subsetter` can't cut, stays and the report lists it under "Fonts" as kept: it can reveal which letters the font held, not their order. That is a warning, not a leak, because the text is gone from every content stream.
- **Tags.** A structure element whose marked content lost glyphs loses `/ActualText`, `/Alt` and `/E`, and so does every ancestor whose text included it (ADR 0022 §4's pruning for emptied elements). Named property lists in `/Properties` ([#929](https://github.com/laudebugs/laminapdf/issues/929)) and form-level structure elements ([#928](https://github.com/laudebugs/laminapdf/issues/928)) are cleared too: E11h could leave them listed, redaction can't. A figure whose image was blanked loses its `/Alt`.

## 4. Scrubbing every other layer (E12d)

The text to scrub is each applied mark's removed text (whitespace collapsed, NFKC, case-insensitive) plus the payload's `terms`. The scrub reuses E11d's walk and `Budget`, and charges the same work limit.

| Layer | Action |
| --- | --- |
| Annotations | One whose rectangle meets an area goes, with its popup and replies; elsewhere, a match in `/Contents`, `/RC`, `/T`, `/Subj` or a reply is replaced and the appearance regenerated with E4's builders, or the annotation goes when it can't be |
| Form fields | A widget meeting an area loses its appearance and its field's `/V` and `/DV`; a matching value anywhere is cleared and its appearance regenerated (E8c); XFA goes (`RemoveXfa`) when the file has it |
| Metadata | Matches in Info, the document XMP packet, object-level `/Metadata` streams and `/PieceInfo` are replaced |
| Navigation | Matching outline titles and page labels are replaced; a matching named-destination name is renamed (`redacted-1`, …) with every reference |
| Attachments | Matching file names and descriptions are replaced; an attachment whose bytes hold a term (searched as UTF-8, UTF-16 and inside ZIP-based office files) or can't be searched is a leak with the fix **Remove attachment** |
| Scripts | A JavaScript action or name-tree entry holding a term goes |
| Thumbnails | Every `/Thumb` on a page with a mark goes |

**Replacements have a fixed text.** A match in a string is replaced with `[redacted]`, never shortened in place, so the remaining string doesn't encode the length. Strings are compared after decoding (PDFDocEncoding, UTF-16, UTF-8 and hex strings), so an encoded copy can't slip through.

Text that matches a mark elsewhere in page content is not removed: the person chose what to mark. The apply dialog lists it ("The same text appears unmarked on pages 5 and 9") with **Mark them too** before anything is applied (E12j).

## 5. The verification report and the leak gate (E12i, E12j)

`ApplyRedactions` runs `verify_redactions` on its own result before it returns. G10's ten rows are the report's sections:

| Row | Check | On failure |
| --- | --- | --- |
| Page text | Every page's text, invisible included, read with `laminapdf-extract`: no glyph inside an applied area, no term in the page's marked content | Hard: the op fails |
| Text positions | Every gap on an affected line has the §3.2 width; residual leaks listed | Hard; residuals are warnings |
| How the pages look | The edge renders each changed page and checks each area shows only the fill (E12j) | Leak: save blocked |
| Images and drawings | Every image drawn in an area decodes to the fill there; no path point or control point inside an area | Hard |
| Comments and form fields | No term in any annotation or field string, appearance or XFA | Hard |
| Document information | No term in Info, XMP or `/PieceInfo` | Hard |
| Bookmarks, links and page labels | No term in titles, destination names, labels or URIs | Hard |
| Accessibility tags and alt text | No term in `/ActualText`, `/Alt` or `/E`, and no glyph's element keeps them | Hard |
| Earlier versions | The save will be a full rewrite: one revision, no free-list entries, no object the trailer doesn't reach, object streams written fresh | Hard |
| Attachments | No term in an attachment, or a leak with the fix | Leak: save blocked |

- **Hard failures roll back.** A hard row that fails means a bug in the scrubbers, so the op fails with `redaction-incomplete`, the transaction rolls back and nothing is saved, as `sanitise-incomplete` does.
- **Leaks block the save.** A leak is something the person can fix (an attachment to remove) or that only the edge can see (the render check). The op succeeds and records the report; the planner refuses every save with `redaction-leak` while the latest report holds a leak. There is no override: the fixes are an op ("Remove attachment") or undo. "Check again" runs `verify_redactions` after a fix.
- **A byte scan backs the checks.** Every string and every decoded stream the writer will write, except content streams, is searched for each term in each encoding §4 names. The four-extractor suite (E12f) is the external proof; this scan is the one each apply pays for.
- **The report is JSON**, schema `laminapdf.redaction/1`: one section per row with its result, how it was checked, object numbers and counts, and each term as a SHA-256 hash. It never holds document text, so sharing it leaks nothing. The panel shows the text from the session.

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
| `AppendOnly`, usage rights (UR3) | Allowed when the rights grant `/Annots /Create`, else a violation | `Conflict` (a rewrite drops the rights signature) | The usage-rights banner, as in E9 |
| `RequiresRewrite` (another reason pending: a sanitise, a repaired base, encryption changed) | Joins the full rewrite | Joins the full rewrite | As `Free` |
| `Conflict` | Save refused unless overridden | Save refused unless overridden: with `invalidate_signatures`, the full rewrite removes the signatures' `/V` and `/Perms` entries and keeps the fields unsigned (ADR 0007 §3); **Save a copy** writes a new file and leaves the original | G10's signature notice; redact, then sign again |
| Any, with a leak in the report | Save allowed (marks only) | Save refused: `redaction-leak` | The danger strip and the disabled Save with its reason (G10) |

- **Order in one save** is ADR 0007 §4's: the redaction's full rewrite first, then a pending `Sign` as an incremental revision on top. The output has exactly two revisions and no redacted content in either (E12i's test, moved from E10d).
- **An encrypted base stays encrypted.** The rewrite re-encrypts every object under the existing key (E11b), and the earlier ciphertext revisions go with the rest.
- **A mark over a signature's appearance** shows a warning row in the review list (G08); applying it removes the appearance, and the signature is invalidated by the rewrite anyway.

Each `would_violate` verdict above is a test on `fixtures/signed/` (no certification, P1, P2, P3, FieldMDP lock, usage rights), since a misclassified op is a security bug.

## 7. Differences between the shells

The shells behave the same, and E12 adds no server feature: nothing leaves the device.

| Area | Flag | Web | Desktop |
| --- | --- | --- | --- |
| Engine | none | The content-edit WebAssembly module (with the image decoders) loads when Redact mode opens; the base module has no `ApplyRedactions` and answers `extract-module-not-loaded` | Built in |
| Large files | none: the web `Limits` | Above the limits, the apply dialog suggests the desktop app before applying (G10) | No suggestion |
| Render check | none | The worker's renderer | The engine's renderer |
| Phone | none: breakpoints | Redact isn't offered; More shows "Redact on a larger screen" (G08) | Not applicable |

No `Platform` capability flag is new: the differences are the module load and `Limits`, which exist already. The web reader's network indicator never counts a request for E12, because none is made.

## 8. Todos

Each todo is one reviewable pull request under about 1,500 changed lines. The ready set had two todos, E12c and E12d, that each held three or four separately hard pieces, so this plan splits them into five and adds the interface as its own todo. `ApplyRedactions` stays behind the off-by-default `unstable-redaction` cargo feature from E12c until E12i, so no partial redaction is ever public.

| Todo | Scope | Depends on | Size |
| --- | --- | --- | --- |
| [E12b](../../todos/ready/E12b-mark-and-review.md) | `MarkRedaction`, `AnnotSpecPatch::Redact`, `redaction_marks()`, the mark's appearance; Redact mode, the review panel, the preview; E4f's covered-text notice offers the tool | E4b, E5b, E12a | L |
| [E12c](../../todos/ready/E12c-apply-content-removal.md) | `ApplyRedactions` behind `unstable-redaction`; areas from marks; glyph selection (§3.1); the placeholder (§3.2) and #926's covered text; Form XObject copy on write; overlay drawing; removal of applied marks | E7c, E7e, E11h, E12b | L |
| [E12g](../../todos/ready/E12g-paths-images-shadings.md) (new) | Path cutting, image pixel blanking with the three decoders, shadings, patterns and Type 3 procedures, unused-resource pruning (§3.3) | E12c | L |
| [E12d](../../todos/ready/E12d-scrub-and-rewrite.md) (narrowed) | Scrubbing annotations, fields, metadata, navigation, attachments, scripts and thumbnails (§4) | E8c, E11d, E12c | L |
| [E12h](../../todos/ready/E12h-fonts-and-tags.md) (new) | Font residue and the structure tree, named property lists, forms' structure elements (§3.4; #928, #929 for redaction) | E7i, E12c | M |
| [E12i](../../todos/ready/E12i-verify-and-ungate.md) (new) | `verify_redactions`, `RedactionReport`, `redaction-incomplete` and `redaction-leak`, `RewriteReason::Redaction`, the redact-then-sign test; removes the gate; library parity; G.06 core and `pdf` | E10d, E12d, E12g, E12h | L |
| [E12j](../../todos/ready/E12j-apply-dialog-and-report.md) (new) | The apply dialog, the report panel, the render check, the blocked Save and its fixes, e2e on web and desktop; G.06 web and desktop | E12b, E12i | L |
| [E12e](../../todos/ready/E12e-sensitive-search.md) | `find_sensitive`, the pattern library, the Find sensitive tab; G.07 | C5b, E12b, E12j | M |
| [E12f](../../todos/ready/E12f-leak-tests.md) | The fixture set, the four-extractor harness, the revision check, the nightly and PR lanes; round close | E12e, E12i, T2b, X3a | M |

The order that matters: E12b, then E12c; then E12g, E12d and E12h in parallel; then E12i, E12j, E12e and E12f. [E18g](../../todos/ready/E18g-leases-and-base-revisions.md) now waits on E12i, where `ApplyRedactions` becomes public.

## 9. Fixtures

Lamina PDF's own builders write every new fixture (`MIT OR Apache-2.0`), from a generator test in `crates/laminapdf-ops/tests/` run with `UPDATE_GOLDEN=1`, with provenance in a new `fixtures/redaction/` section of `fixtures/README.md`. Each file carries secret markers (`SECRET-<layer>-<n>`, plus realistic values for E12e) and an `.expected.json` listing where they are.

- **Text** (E12c): `text-line.pdf` (a name in a `TJ` line); `width-a.pdf` and `width-b.pdf` (the same page with names of different widths, for the identical-bytes test); `text-td-words.pdf` (each word placed by `Td`); `text-justified.pdf` (`Tw` and kerning); `text-type0.pdf` (Identity-H with `ToUnicode`); `text-type3.pdf`; `text-ocr.pdf` (a scanned image with an invisible text layer); `text-white.pdf`; `partial-glyph.pdf` (a mark edge through a glyph); `form-shared.pdf` (a form drawn on two pages and twice on one).
- **Graphics** (E12g): `image-dct.pdf`, `image-jpx.pdf`, `image-flate-smask.pdf`, `image-ccitt.pdf`, `image-inline.pdf`, `image-shared.pdf` (one image on two pages), `image-undecodable.pdf`, `path-signature.pdf` (a vector signature), `path-background.pdf` (a fill crossing the mark), `shading-mesh.pdf`, `pattern-tiling.pdf`.
- **Layers** (E12d, E12h): `layers.pdf` with the secret in a comment thread, a FreeText appearance, a field value, Info, XMP, object-level XMP, `/PieceInfo`, an outline title, a destination name, a page label, an attachment name and body, a script and a thumbnail; `tagged.pdf` (`/ActualText`, `/Alt`, `/E`, a named property list, a form with structure elements); `font-subset.pdf` (a character only the secret uses).
- **History and structure** (E12i): `history.pdf` (three revisions, the secret in the first only); `objstm.pdf` (xref and object streams); `encrypted.pdf` (R6, the redaction keeps the protection); `fixtures/signed/*` for §6.
- **Search** (E12e): `sensitive.pdf` with documentation-only values: emails at `example.org`, the Luhn-valid test card `4111 1111 1111 1111`, the IBAN `GB82 WEST 1234 5698 7654 32`, the NI number `QQ 12 34 56 C` and UK postcodes, each also in a comment and in Info.
- **Marks from other tools:** none committed (no licensable Acrobat file); E12b's builder writes marks in Acrobat's shape, and the manual Acrobat check is in its acceptance.

## 10. Tests

Each op gets the tests its todo lists ([ADR 0018](../../decisions/0018-test-strategy.md)). "Round-trip" means lamina, pdf.js and PDFium open the output and show the same page count and the text outside the marks, and `qpdf --check` passes.

| Op or function | Unit | Golden | Round-trip | Differential | Fuzz | e2e |
| --- | --- | --- | --- | --- | --- | --- |
| `MarkRedaction` (E12b) | the annotation's keys and appearance; review state; the `would_violate` table of §6 | the mark's appearance | lamina, pdf.js and PDFium read the mark; qpdf `--check`; Acrobat shows it as a mark (manual) | — | `ops_json` | Playwright and WebdriverIO: mark text, mark an area, accept, reject, preview |
| `ApplyRedactions`, text (E12c) | §3.1 selection; §3.2 gaps; forms copied per use; the token scan of every content stream for the removed codes | `width-a` and `width-b` save to the same bytes; the text fixtures' outputs | the round-trip readers show no removed text | pdf.js and PDFium extract the same text as lamina outside the marks | a new `redact` target: random marks on every fuzz seed; no panic, no glyph left in an area | — |
| `ApplyRedactions`, graphics (E12g) | path cutting; pixel blanking per codec, decode-and-check; whole-image fallback | the graphics fixtures' outputs | the readers render each area as the fill (hayro and PDFium) | — | `redact` covers images and paths | — |
| `ApplyRedactions`, layers (E12d, E12h) | each layer of §4 and §3.4 on `layers.pdf`, `tagged.pdf`, `font-subset.pdf` | the scrubbed `layers.pdf` | `laminapdf reveal` lists no term | — | `redact` on mutated `layers.pdf` | — |
| `verify_redactions` (E12i) | each row; a deliberately broken scrubber fails with `redaction-incomplete`; a leaking attachment gives `redaction-leak` and blocks the save | `RedactionReport` JSON per fixture | one revision; T2b's `check` gives no `covered-text`, `redaction-not-applied` or `text-in-earlier-revision` | — | — | — |
| Redact then sign (E12i) | — | — | two revisions; pyHanko validates; no secret in either | — | — | — |
| Interface (E12j) | Vitest for the dialog, the panel, the blocked Save | — | — | — | — | Playwright and WebdriverIO: apply, see the report, fix a leak, save; axe on each screen |
| `find_sensitive` (E12e) | positive and negative samples per pattern; regex errors | — | — | — | the regex input (bounded) | search, mark, apply, verify the text is gone |
| Leak suite (E12f) | — | — | pdf.js, PDFium, pypdf and pdftotext (an external CLI, ADR 0019) recover no marker from any fixture; images show blanked pixels | the four tools against each other | — | — |

Across every op:

- apply then undo leaves the overlay empty and the next save byte-identical (ADR 0006 §3), and redo re-applies the same bytes;
- the same marks save to the same bytes on native and `wasm32`;
- no document text appears in an error message, a log line, a crash report or the exported report, and a test greps each for the fixtures' markers;
- the corpus tier marks each corpus page's first text run and applies it, with no panic and every row of §5 passing;
- new fuzz targets add `fixtures/regressions/<target>` folders that join `laminapdf-model`'s regression guard list.

## 11. Decisions on the open questions

1. **Glyph-position leaks: fixed placeholder advance or absolute repositioning?** Proposed, pending owner decision ([#966](https://github.com/laudebugs/laminapdf/issues/966)). The plan proceeds with the fixed placeholder advance (§3.2), the more leak-resistant option, and E12c builds it. Owner: the repository owner, before E12c merges.
2. **Partially covered glyphs: any intersection or a coverage threshold?** Any intersection of positive area (§3.1). Not referred: a threshold can only leave ink beside the box, and the preview shows over-removal before anything is applied.
3. **Does the hidden-content strip follow?** For covered text, yes, with the fixed advance (§3.2), in E12c; [#926](https://github.com/laudebugs/laminapdf/issues/926) closes with E12c or with #966's other answer.
4. **Hidden text inside Form XObjects ([#927](https://github.com/laudebugs/laminapdf/issues/927))** stays the owner's call for the sanitiser. Redaction always copies a form per use (§3.3), so either answer is cheap after E12c.
5. **Unapplied marks and the sanitiser ([#907](https://github.com/laudebugs/laminapdf/issues/907))** stay as decided: `StripAnnotations` keeps them. Apply first, then sanitise (ADR 0007 §4).
6. **Can a leak be saved anyway?** No. `redaction-leak` has no override; the fixes are an op or undo (§5).
7. **Fonts that can't be re-subset** (Type 1) are a report warning, not a leak (§3.4). Revisit if E12f finds a case where they matter.
8. **The plan's location:** `docs/plans/editor/`, as E1 to E11 use.

Redaction is the feature where a quiet bug does the most harm, so this plan makes every gap visible: removal goes wider rather than narrower, the op checks its own result and rolls back, the save refuses while anything leaks, and four other tools have to agree that nothing is left. With #966 answered, E12b and E12c can start.
