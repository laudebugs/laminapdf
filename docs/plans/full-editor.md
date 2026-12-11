# Plan: full-featured PDF editor (web and desktop)

- **Status:** Draft
- **Date:** 2026-10-28
- **Builds on:** [architecture plan](architecture.md) ("Later rounds", ADRs 0012 and 0013, principles 2–3 on ops and the save planner) and the [architecture research report](../research/architecture/app-and-package-architecture.md) (editing and Cloudflare sections)
- **Depends on:** the readers ([web-app.md](web-app.md) C1–C7, [desktop-app.md](desktop-app.md) D1–D7) and the library's model, decryption, ops, save and extraction crates ([pdf-library.md](pdf-library.md) B2–B5 and B9)
- **Research:** [06 Feature inventory](../research/pdf/06-feature-inventory.md) (§2 groups, §3 operations, §7 difficulty, §9 phasing, §10 traps), [04 Interactive and security](../research/pdf/04-interactive-security.md), [03 Text and fonts](../research/pdf/03-text-and-fonts.md), [05 §3 processing](../research/pdf/05-creating-pdfs-from-code.md#3-processing-operations-under-the-hood)
- **UI/UX:** [ui-ux.md §5.7](ui-ux.md#57-trust-surfaces-r9r13) sets the editor's UI rules (modes, explicit save, two named signing actions, redaction mark → review → apply, organiser grid); each E round registers its mode and commands
- **Roadmap:** [roadmap.md](roadmap.md)

## 1. Goal

Grow the web and desktop readers into one **Acrobat-class editor** that covers all 13 feature groups (A–M, ~180 operations) in [06 §3](../research/pdf/06-feature-inventory.md#3-full-operation-inventory-with-mechanisms), in the order of [06 §9](../research/pdf/06-feature-inventory.md#9-suggested-phasing). Every operation is a typed `Op` in the core, so each one ships to the web app, the desktop app and the `@laminapdf/sdk` / `lamina` packages in the same PR ([architecture §2](architecture.md#2-the-architecture-in-one-picture)). Documents stay on the device; server features are optional and opt-in.

## 2. Scope and non-goals

**In scope:** every operation in 06 §3, each with a target status in the capability matrix (§3). Some reach only `read` (for example 3D, XFA) by design.

**Non-goals**

- XFA authoring or dynamic XFA rendering. XFA is detected and reported (`unsupported` with a warning); static XFA falls back to its AcroForm if present.
- Executing PDF JavaScript ([ADR 0021](../decisions/0021-pdf-javascript-policy.md)). Form formatting, validation and calculation come from the Acrobat helper calls, recognised as data and run natively.
- A browser-grade HTML/CSS engine. HTML → PDF uses Cloudflare Browser Run or a headless browser as an external converter.
- Real-time co-editing of content streams. Collaboration covers annotations, form values and page order only ([report, editing section](../research/architecture/app-and-package-architecture.md)).

## 3. Tracking: the capability matrix

The capability matrix is the editor's roadmap and progress report ([06 §10](../research/pdf/06-feature-inventory.md#10-implications-for-lamina), [architecture §7 cross-cutting](architecture.md#7-to-dos)).

- **Rows:** one per operation in 06 §3, with a stable ID `<group>.<nn>` in the order the operations appear there (for example `C.04` = reorder pages).
- **Columns:** `core` (Rust), `pdf` (`@laminapdf/sdk`), `web`, `desktop`, `target round`.
- **Statuses:**
  - `unsupported`: detected and reported to the user, never silently dropped.
  - `read`: displayed or extracted faithfully.
  - `write`: can be created or changed; output passes qpdf `--check` and opens correctly in pdf.js and PDFium.
  - `round-trip`: open → change → save → reopen in lamina, pdf.js and PDFium preserves the feature and everything else in the file (golden and differential tests).
- **Mechanics** (built in [X2](../todos/done/X2-capability-matrix.md)): the manifest [`docs/capabilities/manifest.toml`](../capabilities/manifest.toml) (169 rows: ID, name as in 06 §3, target round, target status, targeted surfaces; IDs are never reused, removed ones are `retired`) and a doc-comment tag on each proving Rust test, `/// capability: C.08 core round-trip` (TS tests: `it("[cap J.01 web round-trip] …")`, collected from the reader's e2e tests since E1f, which their own suite runs); `cargo xtask capabilities` runs the tagged tests and regenerates [`docs/capabilities/README.md`](../capabilities/README.md). The full lane's `cargo xtask capabilities --check` fails when the page differs from what the passing tests prove, and `cargo xtask check docs` (every PR, no test run) fails when the manifest and 06 §3 disagree or the page differs from what the manifest and the tags generate. Core `write` and `round-trip` can be claimed only by tests in the round-trip suite (`laminapdf-save/tests/roundtrip_suite.rs`), whose outputs `cargo xtask roundtrip` also checks with qpdf, pdf.js and PDFium.
- **Done means:** a round is done when every row it targets reaches its target status in every column it lists.

## 4. Users and use cases

| User | Typical jobs | Rounds that serve them |
| --- | --- | --- |
| Office workers | Merge, reorder, rotate, comment, fill and sign | E2, E4–E5, E8, E10 |
| Reviewers and editors | Comment threads, status, compare versions, export comments | E5, E14, E18 |
| Legal, HR, public sector | Redact, sanitise, encrypt, certify, accessible output | E10–E12, E15 |
| Designers and print shops | Preflight, colour, bleed, imposition, PDF/X | E16 |
| Developers | The same operations as an API in TS and Rust; batch processing | every round, E14 |

## 5. Requirements that hold for every round

1. **Every edit is an `Op`** with an inverse; undo/redo works across all of them, scoped to local changes.
2. **The save planner decides how to save** (ADR 0007). The UI shows the document's `SaveConstraint`:
   - `Free`: incremental by default, full rewrite on "Save as optimised".
   - `AppendOnly` (signed): only incremental saves; ops that DocMDP/FieldMDP would flag are blocked or require confirmation that signatures will be invalidated.
   - `RequiresRewrite` (applied redactions, decryption, sanitising): full rewrite, every old revision dropped. Order: redact → full rewrite → sign → append-only saves.
3. **Appearance streams are always generated** for anything lamina creates or changes (annotations, fields, stamps), so other viewers show the same thing ([04 §2.4](../research/pdf/04-interactive-security.md)).
4. **Correctness traps are tested**, not documented away: redaction that only covers content, crop that only hides content, incremental saves that keep deleted content, flattening without appearances, edits that break PDF/A or PDF/UA ([06 §10](../research/pdf/06-feature-inventory.md#10-implications-for-lamina)). The UI warns when an edit breaks a claimed conformance level.
5. **Same features on web and desktop** through `Platform` capability flags. Differences are listed per round.
6. **Privacy:** server features are off by default, opt-in per document, and say what leaves the device (ADR 0011).
7. **Library parity:** each op is exposed in `lamina` and `@laminapdf/sdk` in the same PR, with docs and an example.

## 6. Design summary

The editing architecture (lazy COS overlay, typed model, op log, save planner, overlays for annotations and fields, reload of touched pages after content edits) is in [architecture.md](architecture.md) and the [report](../research/architecture/app-and-package-architecture.md). This plan adds three things:

- **Interaction modes** (select, hand, text-select, annotate tools, form-fill, form-design, content-edit, redact, measure) as one state machine in `@laminapdf/ui`, with each tool a small module over `@laminapdf/viewer` layers.
- **A content-stream layer** in the crate `laminapdf-content` ([05 §8.5](../research/pdf/05-creating-pdfs-from-code.md#85-proposed-architecture-for-discussion)), grown in three steps:
  1. **Read** ([library B9](pdf-library.md#b9-text-extraction), ADR 0023): a read-only interpreter used for text extraction, created before the readers' text layer.
  2. **Append** (E2): a minimal write API that never parses existing operators. It wraps a page's existing content in `q … Q` by adding new streams to the page's `/Contents` array, appends new streams (for example `q <cm> /Fm1 Do Q`), and registers Form XObjects under unused resource names. A token scan (B9's lexer) checks that existing streams balance `q`/`Q` and adds closing `Q`s when they don't. Resize (E2), flattening (E5) and adding content (E6) use it.
  3. **Edit** (E7, ADR 0022): IR with object identity and an encoder, for editing and removing existing content (E7, E12).
- **New ADRs** (numbers proposed; next free after 0019): 0020 signatures and crypto backends, 0021 PDF JavaScript policy, 0022 content-stream editing model (editing existing content). The library plan proposes 0023 (content-stream reading). ADR 0012 (collaboration) and 0013 (heavy jobs) come from the architecture plan.

### Optional Cloudflare server features

| Feature | Products | ADR | Round |
| --- | --- | --- | --- |
| Shared review (annotations, field values, page order) | Durable Object per document, R2 for immutable base PDFs, D1 index | 0012 | E18 |
| OCR, Office ↔ PDF, PDF → Word/Excel | Workflows + Containers; blobs in R2 with lifecycle expiry | 0013 | E13 |
| HTML → PDF | Browser Run, then lamina post-processing (tags, PDF/A) | 0013 | E13 |
| Batch jobs (optimise, convert, stamp many files) | Workflows + Queues, Worker running `laminapdf-wasm` for small files, Containers for large | 0013 | E14, E16 |
| Timestamp authority proxy (TSAs rarely allow CORS) | Worker, no document bytes (hash only) | 0020 | E10 |
| Accounts and user login (hosted service, decided 2026-10-28) | Auth on D1 or a hosted vendor (`auth` spike) | 0011 | first round that needs it ([H1](../todos/done/H1-auth-spike.md) spike, [H2](../todos/ready/H2-accounts-and-login.md)) |
| Cloud storage and sync of the user's documents (opt-in per document) | R2 for blobs, D1 index, per-user access | 0011 | first round that needs it ([H3](../todos/ready/H3-cloud-document-storage.md), [H4](../todos/ready/H4-document-sync.md)) |

## 7. Phases and rounds

Phase 1 (core viewer: open, render, zoom, search, text selection, thumbnails, download) is delivered by the reader rounds [C1–C7](web-app.md#6-rounds) and [D1–D7](desktop-app.md#6-rounds). Editor rounds start at E1 once the web reader has launched (C7c); they don't wait for the desktop beta (D7c). The desktop rounds go on alongside. An editor round's desktop part is its own todo that depends on the desktop todo it needs, such as D3b for file watching or D4b for native menus. The web and shared work therefore never waits on the desktop track ([roadmap: decisions made](roadmap.md#decisions-made), 2026-11-10).

Editor rounds are larger than reader rounds. Each starts with a short **feature-plan PR** (scope, op list, tests, any ADR) and then lands as a stack of implementation PRs, each mergeable on its own ([git workflow §5](../guidelines/git-workflow.md#5-pull-requests); [architecture §5](architecture.md#5-rounds): "each feature group gets its own plan and pull requests").

**Todos.** Each feature-plan PR and implementation PR is one todo file on the [todo board](../todos/README.md) (`ready/` → `ongoing/` → `done/`), with explicit dependencies. Rounds that introduce an ADR (E7, E8, E10, E13, E18) start with an ADR todo (`a`), then the feature plan (`b`); the others start with the feature plan (`a`). E19, a round of fixes that adds no feature, starts with its measurements (`a`) instead: its plan is its entry below, and its decision todo (E19f) writes an ADR only if the redraw changes. The hosted-service foundation (accounts, cloud storage, sync) is todos H1–H4. Links below point at `ready/` and are updated as todos move.

### Phase 2: page organisation, navigation and metadata

#### E1. Editing foundation

- **Ships:** edit session, dirty state, undo/redo UI and history panel, Save / Save as / Download copy, `SaveConstraint` banner, capability matrix page in the app. First user-visible write ops from group J: title, author, subject, keywords (J.01), creation/modification dates (J.02), producer and creator (J.03), remove selected metadata (J.10). Every metadata op writes the Info dictionary and the XMP packet together ([04 §5](../research/pdf/04-interactive-security.md#5-metadata): `dc:`, `pdf:` and `xmp:` properties, plus `xmp:MetadataDate` and `xmpMM:InstanceID` on save); a file without XMP gets a new packet. Files that claim PDF/A (`pdfaid:` schema) keep their identification schema and the edit is checked against the claim, with a warning before saving if it would break it (§5 requirement 4). For PDF 2.0 files XMP is authoritative and Info keeps only what 2.0 still allows. The general XMP editor (custom and extension schemas, J.04) stays in E3.
- **Crates:** `laminapdf-ops`, `laminapdf-save`, `laminapdf-model` (XMP packet parse and update for the Info-mapped properties, sharing the writer from library B5).
- **Save:** `Free` → incremental by default. Files with approval signatures or locks are `AppendOnly`, and metadata edits on them are saved as incremental updates. On certified files (DocMDP P1–P3) a metadata edit is a conflict, since no certification level allows it, and saves only through the override that removes the signatures, after a confirmation ([E1 plan §7](editor/e1-editing-foundation.md#7-saving-and-the-save-constraint)).
- **Web vs desktop:** desktop saves in place and watches for external changes; web saves in place only where the File System Access API exists, otherwise downloads a copy.
- **Plan:** [E1 editing foundation](editor/e1-editing-foundation.md).
- **Todos:** [E1a](../todos/done/E1a-editing-foundation-feature-plan.md) feature plan · [E1b](../todos/done/E1b-xmp-packet-model.md) XMP packet parse and update for Info-mapped properties · [E1c](../todos/done/E1c-metadata-ops.md) Metadata ops: Info and XMP in sync (J.01–J.03, J.10) · [E1d](../todos/done/E1d-edit-session-undo-ui.md) Edit session, interaction modes, undo/redo UI and history panel · [E1e](../todos/done/E1e-save-and-constraint-banner.md) Save, Save as, Download copy and the SaveConstraint banner · [E1f](../todos/done/E1f-metadata-ui-capability-page.md) Metadata editor UI and in-app capability-matrix page · [E1g](../todos/done/E1g-redraw-after-edit.md) Redraw after an edit · [E1h](../todos/done/E1h-desktop-edit-session.md) Desktop edit session, Edit menu and close guard · [E1i](../todos/done/E1i-desktop-save-in-place.md) Desktop save in place and outside changes · [E1j](../todos/done/E1j-desktop-properties.md) Desktop Properties dialog and metadata edits.

#### E2. Page organisation

- **Ships (group C):** insert blank pages, insert pages from other PDFs, delete and duplicate, reorder (drag in thumbnails), extract selected pages, merge documents, split by count/ranges/bookmarks, rotate, crop display area (with a warning that cropped content remains), resize page, margins and page boxes, portrait ↔ landscape, reverse order, page labels, replace pages. From H: export pages/ranges.
- **Crates:** `laminapdf-content` append API (introduced here, see §6): resizing that scales content wraps the existing streams in `q <scale cm> … Q` without parsing them; `laminapdf-ops` page ops (view-level mapping of `LaminaPdfId`s, no re-parse); merge remaps outlines, named destinations, AcroForm fields and the structure tree ([05 §3.1](../research/pdf/05-creating-pdfs-from-code.md#31-merge-and-split)).
- **Save:** `Free` → incremental. On certified files every page change is a DocMDP violation at every level (P1, P2 and P3), and on usage-rights files too; it is allowed, after a warning, only with the override that invalidates the signatures. Approval-signed files save page changes as incremental updates, except changes to a signed signature's widget or a locked field's ([E2 plan §6](editor/e2-page-organisation.md#6-saving-and-the-save-constraint)).
- **Web vs desktop:** identical through capability flags; several files opened together from the OS (desktop, or the installed web app) can be merged, and split parts go to a folder where the platform can write one, else to a zip ([E2 plan §7](editor/e2-page-organisation.md#7-differences-between-the-shells)). Page labels ship here; headers, footers and page numbers stamped as content (the rest of C.14) are E6.
- **Plan:** [E2 page organisation](editor/e2-page-organisation.md).
- **Todos:** [E2a](../todos/done/E2a-page-organisation-feature-plan.md) feature plan · [E2j](../todos/done/E2j-page-tree-and-tree-writers.md) Page-tree editing, tree writers, page-label remapping and the page reference index · [E2r](../todos/done/E2r-planner-page-checks.md) The save planner's field-level checks for page ops · [E2b](../todos/done/E2b-page-structure-ops.md) Page-structure ops: insert blank, delete, reorder, rotate, reverse · [E2k](../todos/done/E2k-duplicate-pages.md) Duplicate pages, with their annotations, form fields and tags · [E2p](../todos/done/E2p-source-documents-and-copier.md) Source documents, the blob store and the object copier · [E2c](../todos/done/E2c-cross-document-pages.md) Insert pages from other PDFs, replace pages, extract and export ranges · [E2d](../todos/done/E2d-merge-and-split.md) Merge documents and split by count, ranges and bookmarks · [E2o](../todos/done/E2o-structure-tree-merge.md) Merge structure trees, for merged and imported pages · [E2e](../todos/done/E2e-content-append-api.md) `laminapdf-content` append API · [E2f](../todos/done/E2f-page-geometry.md) Crop pages and set their boxes · [E2s](../todos/done/E2s-resize-and-orientation.md) Resize pages and change their orientation · [E2q](../todos/done/E2q-page-labels-op.md) The `SetPageLabels` op · [E2l](../todos/done/E2l-viewer-across-page-edits.md) The viewer and edit session across edits that change the page list · [E2h](../todos/done/E2h-page-organiser-ui.md) Page organiser UI: the Organise mode, thumbnails drag-and-drop and multi-select · [E2m](../todos/done/E2m-document-dialogs.md) Insert from a file, replace, extract, export, merge and split in the interface · [E2g](../todos/done/E2g-page-labels.md) The page-setup dialogs: page labels, crop, resize, boxes and orientation · [E2i](../todos/done/E2i-signed-gating-and-close.md) DocMDP gating tests on signed fixtures and E2 round close · [E2n](../todos/done/E2n-desktop-organise.md) Desktop: the Organise mode, page setup and labels over the engine · [E2u](../todos/done/E2u-desktop-sources-and-folders.md) Desktop: pages from other files, merging files opened together, writing parts to a folder. · [E2t](../todos/done/E2t-signed-file-choices.md) Signed files in the web reader: Save a copy, Details and Remove signature…

#### E3. Navigation, attachments, inspection and extraction

- **Ships:** group I: create/edit nested bookmarks, internal page links, external hyperlinks, named destinations, clickable table of contents (generated from bookmarks; from a tagged file's headings with E15b), initial view and page display mode, article threads (read; edit later). Group J: general XMP editing (J.04: raw packet and custom/extension schemas; the Info-mapped properties are already kept in sync since E1), attach/extract/delete embedded files, portfolios (read), inspect version and conformance claims, identify fonts and colour profiles, object inspector (internal objects, streams, references). Group A: add hyperlinks to text. Group B: extract original embedded images. Group H: images → PDF, pages → PNG/JPEG/TIFF, render pages to images, extract text and images, extract hyperlinks and bookmarks, extract attachments. Group M: associated files (`/AF`, PDF 2.0 / PDF/A-3).
- **Crates:** `laminapdf-model` (outline, names, embedded files, XMP extension schemas), `laminapdf-build` (images → PDF), `laminapdf-render` (export), `laminapdf-text` (extraction from library B9).
- **Save:** `Free`; approval signatures only: every op as an incremental update. Under a certification only links are allowed, and only at P3; attachments, bookmarks, the initial view and XMP are refused at every level ([E3 plan §6](editor/e3-navigation-attachments-inspection.md#6-saving-and-the-save-constraint)).
- **Web vs desktop:** object inspector ships on both; desktop exports many pages to a folder, web zips them.
- **Todos:** [E3a](../todos/done/E3a-navigation-attachments-inspection-feature-plan.md) feature plan ([E3 plan](editor/e3-navigation-attachments-inspection.md)) · [E3b](../todos/done/E3b-bookmarks-and-destinations.md) Bookmark editor and named destinations · [E3c](../todos/done/E3c-links.md) Internal links, external hyperlinks and links on text · [E3d](../todos/done/E3d-initial-view-and-threads.md) Initial view, page display mode and article threads (read) · [E3e](../todos/done/E3e-xmp-editor.md) General XMP editor (custom and extension schemas) · [E3f](../todos/done/E3f-attachments-and-associated-files.md) Attachments panel, associated files (`/AF`) and portfolios (read) · [E3g](../todos/done/E3g-inspectors.md) Version, conformance, fonts, colour profiles and object inspector · [E3h](../todos/done/E3h-images-to-pdf-and-page-export.md) Images → PDF and page export to PNG/JPEG/TIFF · [E3m](../todos/done/E3m-web-image-export.md) Images → PDF and page export in TypeScript and the web reader · [E3i](../todos/done/E3i-extraction.md) Extract images, links and bookmarks · [E3j](../todos/done/E3j-export-dialog.md) The export dialog · [E3l](../todos/done/E3l-contents-page.md) The contents page · [E3k](../todos/ongoing/E3k-desktop-navigation-and-export.md) Desktop: navigation, attachments, inspection and export.

### Phase 3: annotations

#### E4. Markup and drawing annotations

- **Ships (group D):** highlight/underline/strike-through, sticky notes and text comments, text-correction (caret) annotations, freehand ink, shapes/lines/arrows, callouts and text boxes, appearance-stream generation (cross-cutting). Group B "arrows, paths, freehand drawing" as annotations.
- **Plan:** [E4 markup and drawing annotations](editor/e4-markup-and-drawing-annotations.md).
- **Crates:** `laminapdf-model` annotations (`AnnotId`, with `/NM` as a hint); the appearance generator in `laminapdf-build`, which the ops reach through a trait; an annotation layer in the viewer that draws only while a mark is being made, with PDFium drawing every committed annotation from the revision E1g keeps ([E4 plan §5](editor/e4-markup-and-drawing-annotations.md#5-the-viewer-while-drawing)).
- **Save:** incremental. Signed files: annotations are allowed under DocMDP P3, approval signatures and FieldMDP locks; P1 and P2 forbid them, and Comment mode shows the banner when it opens.
- **Web vs desktop:** identical; pen/stylus pressure for ink where the platform reports it.
- **Todos:** [E4a](../todos/done/E4a-markup-and-drawing-annotations-feature-plan.md) feature plan · [E4b](../todos/done/E4b-annotation-model-and-overlay.md) Annotation model, the annotation ops' core and the appearance trait · [E4c](../todos/done/E4c-appearances-markup-notes-caret.md) Text markup, notes and caret with their appearances · [E4d](../todos/done/E4d-appearances-ink-and-shapes.md) Ink, shapes, lines and arrows with their appearances · [E4e](../todos/done/E4e-freetext-callouts.md) FreeText text boxes and callouts with `/DA` and rich text · [E4i](../todos/done/E4i-viewer-annotation-layer.md) The viewer's annotation layer · [E4f](../todos/done/E4f-annotation-tools-ui.md) Comment mode: tools and the annotation inspector · [E4l](../todos/done/E4l-text-box-read-and-edit-copy.md) A text box read back, and a text-capable edit copy · [E4j](../todos/done/E4j-text-box-tools.md) Text boxes and callouts in the interface · [E4k](../todos/done/E4k-touch-and-stylus-annotating.md) Annotating on phones and tablets · [E4g](../todos/done/E4g-appearance-parity-suite.md) Cross-viewer appearance parity suite · [E4h](../todos/ongoing/E4h-desktop-annotations.md) Desktop: markup and drawing annotations, and the round's close.

#### E5. Review, stamps and interchange

- **Ships (group D):** custom stamps (image and dynamic text), attach files as annotations, replies, status and review state (`/IRT`, `/StateModel`), filter and search comments, import/export XFDF and FDF (and Markdown), flatten annotations into content, delete or summarise annotations (comment summary as a new PDF). Audio annotations: `read` (listed and playable) only.
- **Plan:** [E5 review, stamps and interchange](editor/e5-review-stamps-interchange.md).
- **Crates:** as E4, plus `laminapdf-interchange` (XFDF, FDF and Markdown; shared with E8g); flattening uses the `laminapdf-content` append API from E2 (each appearance becomes a Form XObject drawn with an appended `q <cm> /FmN Do Q` stream; the annotation is then removed); the summary draws pages beside their comments as Form XObjects copied by E2p's object copier.
- **Save:** annotation ops as E4. Flattening is a content change: incremental on `Free` and under approval signatures, a violation under any certification.
- **Web vs desktop:** identical. Shared review across users is E18.
- **Todos:** [E5a](../todos/done/E5a-review-stamps-interchange-feature-plan.md) feature plan · [E5b](../todos/done/E5b-comment-threads-and-review.md) Comment threads, replies and review state · [E5c](../todos/done/E5c-stamps-and-attachments.md) Stamps, file-attachment annotations and audio comments read · [E5d](../todos/done/E5d-xfdf-fdf.md) XFDF, FDF and Markdown: import and export comments · [E5e](../todos/done/E5e-flatten-and-summary.md) Flatten annotations into page content · [E5f](../todos/done/E5f-comment-summary.md) The comment summary · [E5g](../todos/done/E5g-comments-panel.md) The Comments panel · [E5h](../todos/done/E5h-stamps-and-attachments-ui.md) Stamps and file attachments in the interface · [E5i](../todos/done/E5i-interchange-flatten-summary-ui.md) Import, export, flatten and summary in the interface · [E5j](../todos/ready/E5j-desktop-review.md) Desktop: review, stamps and interchange, and the round's close.

### Phase 4: content editing

#### E6. Adding content to pages

- **Ships:** group A: add text anywhere, insert special characters and symbols. Group B: insert images, resize/rotate/crop/reposition **new** images and shapes, opacity, draw lines/rectangles/circles/polygons as page content, add logos/icons/stamps as content, background images and watermarks. Group C: headers/footers and page numbers (Bates numbering as an option).
- **Plan:** [E6 adding content to pages](editor/e6-adding-content.md).
- **Crates:** `laminapdf-content` append API from E2 (new content as Form XObjects drawn by appended streams), `laminapdf-build` surfaces reused on existing pages, `laminapdf-text` for new text.
- **Save:** incremental on `Free`; on signed files these are content changes and invalidate signatures (gated).
- **Rendering:** touched pages reload in PDFium after an incremental update (the "two parsers" path in [architecture §6](architecture.md#6-risks)); measure and budget reload time.
- **Web vs desktop:** desktop can use system fonts (font discovery at the edge, passed into the core as bytes); web uses bundled or user-supplied fonts.
- **Todos:** [E6a](../todos/done/E6a-adding-content-feature-plan.md) feature plan · [E6b](../todos/done/E6b-place-images-and-shapes.md) Place images, shapes, logos and stamps as page content · [E6c](../todos/done/E6c-add-text.md) Add text and special characters as page content · [E6d](../todos/done/E6d-watermarks-headers-footers.md) Watermarks, backgrounds, headers/footers, page numbers and Bates numbering · [E6e](../todos/done/E6e-content-tools-ui.md) Content insert tools and object handles · [E6f](../todos/done/E6f-reload-budget.md) Touched-page reload time: measure and budget · [E6g](../todos/done/E6g-page-marks-dialog.md) The Page marks dialog and Manage page marks · [E6h](../todos/done/E6h-desktop-system-fonts.md) Fonts on the computer in the desktop font picker · [E6i](../todos/done/E6i-bundled-fonts.md) Newsreader, a monospace and Noto Sans Symbols 2 as bundled fonts · [E6j](../todos/done/E6j-desktop-content-tools.md) Edit mode's content tools on the desktop · [E6k](../todos/done/E6k-desktop-page-marks.md) The Page marks dialog on the desktop · [E6l](../todos/done/E6l-restore-nine-symbols.md) The nine symbols from two small Noto subsets.

#### E7. Editing existing content

- **Plan:** [E7 editing existing content](editor/e7-editing-existing-content.md).
- **Ships:** group A: edit existing text, delete or replace text, change font family/size/colour/style, bold/italic/underline/super/subscript, alignment and line spacing, move/resize/rotate text blocks, search and replace across the document. Group B: delete/replace existing images, resize/rotate/crop/reposition existing objects, edit vector paths/fills/strokes, change stacking order, clipping paths and masks, transformations.
- **Crates:** ADR 0022 (content-stream editing model) and the `laminapdf-content` IR with object identity and encoder, built on B9's interpreter; text-run detection via MCIDs where tagged, heuristics otherwise; re-layout with the original subset when it has the glyphs, a new subset otherwise ([03 §11.2 "Editing"](../research/pdf/03-text-and-fonts.md#112-concrete-requirements)). This is the hardest round ([06 §7](../research/pdf/06-feature-inventory.md#7-difficulty-map)); "edit in place" is best-effort and the UI says so.
- **Save:** incremental on `Free`; structure tree and MCIDs updated so tagging survives; PDF/A/UA claims re-checked on save.
- **Web vs desktop:** identical; desktop font substitution can use system fonts.
- **Todos:** [E7a](../todos/done/E7a-adr-0022-content-editing.md) ADR 0022: content-stream editing model for existing content · [E7b](../todos/done/E7b-editing-existing-content-feature-plan.md) feature plan · [E7c](../todos/done/E7c-content-ir.md) Content IR with object identity and encoder · [E7d](../todos/done/E7d-select-transform-existing.md) Select, move, resize, rotate, delete and replace existing objects; stacking order · [E7e](../todos/done/E7e-text-runs-and-inline-edit.md) Text-run detection and in-place text editing with the existing subset · [E7f](../todos/done/E7f-font-handling-and-styling.md) Font handling: re-subset, substitution, font/size/colour/style, alignment and spacing · [E7g](../todos/done/E7g-search-and-replace.md) Search and replace across the document · [E7h](../todos/done/E7h-vector-clipping-masks.md) Vector path editing, fills, strokes, clipping paths and masks · [E7i](../todos/done/E7i-structure-and-conformance-maintenance.md) Struct-tree and MCID maintenance; PDF/A and PDF/UA re-checks on save · [E7j](../todos/ongoing/E7j-edit-corpus.md) Edit-corpus tests and E7 round close · [E7k](../todos/done/E7k-select-transform-ui.md) Select and transform existing objects in the reader · [E7l](../todos/done/E7l-inline-text-editor.md) Edit existing text inline in the reader.

#### E19. Editor responsiveness

- **Ships:** no new feature. Edit mode answers the pointer within a frame and shows an edit as fast as the bare viewer does, on the web and the desktop, and gates in CI keep it there.
- **Why now:** an audit of Edit mode's code (December 2026) found four causes of lag, none of them measured yet. First, after each edit Edit mode reads the added objects of every page it has read, then every one of those pages' full object lists, and both engines rank those reads above the tiles of the page in view. Second, every pointer move rebuilds the overlay of every mounted page and forces a layout. Third, each edit renders the reader's root at least three times and rebuilds the font list. Fourth, every edit writes all the unsaved work again and reopens PDFium, which E1g and E6f measured only for small edits on a fresh file.
- **Measured on main (E19a, 2026-12-08):** in the built reader, Chromium on an Apple M1 Pro, one rectangle drawn in Edit mode. The reads after an edit grow with the pages Edit mode has read: 3 added-object and 2 object-list reads on a freshly opened 30-page file, 31 and 30 once its pages were scrolled through, besides 14 link reads and 6–7 renders. The overlay held 16.7 ms frames with no long task while an added rectangle was dragged, a text block was scaled by its corner and Edit text's hover swept a page, so the second cause doesn't show on a fast machine; the nightly's runners will say more. React commits 12–15 times per edit (16 in WebKit) and renders the reader's root 5–6 times. The redraw: the page is drawn 243 ms after the pointer's release (the median of the first five edits on the 100-page file), 224 ms for the twentieth, 253 ms after a 2 MB picture and 322 ms after 50 pages were scrolled; every read is answered by 840–960 ms, which includes Edit mode's 800 ms wait before it reads what the file drew. The reader's e2e suite holds the counts as ceilings (`apps/web/e2e/edit-mode-costs.e2e.test.ts`); the times are in the viewer harness's report and history (frame times in the report only).
- **Crates:** `@laminapdf/content`, `@laminapdf/comment`, `@laminapdf/viewer`, `@laminapdf/sdk`, `@laminapdf/ui`, `laminapdf` (a page's content IR kept per revision), `laminapdf-desktop-engine` (the queue's order), both apps.
- **The redraw when the unsaved work is large (E19f, 2026-12-09):** measured on an Apple M1 Pro in Chromium on main after E19b and E19e merged (E19a's 243 ms for the first five edits came before them); the nightly's `viewer-perf` job records the same figures on CI from the first night after #1066. Each redraw has two parts: the model writes a copy of the changes since the file was opened, and PDFium opens the file joined with it. The page is drawn after both, so Edit mode's figure also holds the render.

  | Case | Page drawn after the release | The copy | Its size | PDFium's open |
  | --- | --- | --- | --- | --- |
  | First edit, 1 MB file | — | 4 ms | 13 KB | under 1 ms |
  | First edit, 10 MB file | — | 40 ms | 13 KB | under 1 ms |
  | First edit, 100 MB file | — | 413 ms | 13 KB | under 1 ms |
  | A rectangle, the first five edits (median) | 54 ms | — | — | — |
  | The twentieth edit | 49 ms | 1.5 ms | 262 KB | under 1 ms |
  | After a 2 MB picture | 97 ms | 9 ms | 2 MB | under 1 ms |
  | After a 20 MB picture | 205 ms | 83 ms | 20 MB | about 1 ms |
  | A file that opened repaired (128 KB, rewritten whole) | 297 ms | 2 ms | 128 KB | under 1 ms |
  | History's "Opened file" after twenty edits | 473 ms | — | — | — |

  What they say: PDFium's open is never the cost, since it reads about 5 KB and parses a page only to draw it. The first edit's copy grows with the file, not with the edit: that is the hash of the file as last saved, which only the first edit takes (#913), save-only work that [E19h](../todos/ongoing/E19h-redraw-copy.md) removes. A placed picture is copied again by every later redraw, which only writing the new edit removes ([ADR 0033](../decisions/0033-redraw-revisions.md)). Going back twenty steps at once is the slowest case, and the repaired file is slow even at 128 KB, yet neither copy nor open explains either: their time is in what follows the reopen, which this table doesn't take apart yet.
- **A copy only for drawing (E19h, 2026-12-11):** each redraw now writes its copy with `drawCopy` (`draw_copy` on the desktop), which gives PDFium the same objects as a save copy with signatures overridden. It skips the planner's signature scan and warnings, the removal of broken signatures (PDFium draws a signature field from its appearance), the save-time stamp, and the hash of the whole file that a save puts in `/ID[1]`. The drawing copy's `/ID[1]` hashes the revision alone; `/ID[0]` stays, so an encrypted file's key is found. Measured with the same harness on the same Apple M1 Pro in Chromium (median of three):

  | Case | The copy before | After |
  | --- | --- | --- |
  | First edit, 1 MB file | 4.2 ms | 0.2 ms |
  | First edit, 10 MB file | 40.9 ms | 0.3 ms |
  | First edit, 100 MB file | 412 ms | 0.9 ms |
  | The twentieth edit | 1.4 ms | 1.4 ms |
  | After a 2 MB picture | 8.7 ms | 8.7 ms |
  | After a 20 MB picture | 79.6 ms | 78.0 ms |
  | A file that opened repaired | 2.3 ms | 2.0 ms |

  The first edit no longer grows with the file. The later cases had no save-only work left to skip: the hash was already kept after the first copy (#913), and the planner's pass costs well under a millisecond on these unsigned files. Their copy is the edits themselves, which [E19j](../todos/ready/E19j-redraw-revisions.md) shortens.
- **Save:** unchanged. [ADR 0033](../decisions/0033-redraw-revisions.md) (E19f, the owner's decision in #1067) changes the copy PDFium reads after an edit, never what a save writes.
- **Web vs desktop:** the same shared code; each engine's queue gets the same order: visible tiles before Edit mode's reads.
- **Todos:** [E19a](../todos/done/E19a-edit-mode-measurements.md) Edit mode's speed, measured and gated · [E19b](../todos/done/E19b-touched-page-reads.md) One read of the touched pages after an edit · [E19c](../todos/done/E19c-reads-after-tiles.md) The edited page draws before the editor's reads · [E19d](../todos/done/E19d-overlay-frames.md) The overlay: one update a frame, only what changed · [E19e](../todos/done/E19e-edit-renders.md) One render of what an edit changed · [E19f](../todos/done/E19f-redraw-decision.md) Decide how an edit reaches the screen once the unsaved work is large · [E19g](../todos/done/E19g-desktop-responsiveness.md) Desktop: the engine's queue, its reads, its root's renders and one redraw per move through the history · [E19h](../todos/ongoing/E19h-redraw-copy.md) A redraw copy that skips what only a save needs · [E19i](../todos/ready/E19i-repaired-file-base.md) Rewrite a repaired file once, not on every edit · [E19j](../todos/ready/E19j-redraw-revisions.md) Redraw revisions: each redraw appends only what changed ([ADR 0033](../decisions/0033-redraw-revisions.md)).

### Phase 5: forms and signatures

#### E8. Form filling and data

- **Plan:** [E8 form filling and data](editor/e8-form-filling.md).
- **Ships (group E):** fill text fields (single/multi-line), checkboxes and radio buttons, dropdowns and list boxes, push buttons (non-JS actions), date/formatted input, required and read-only, tab order (follow `/Tabs`), reset form, import/export form data (FDF, XFDF, JSON), populate fields programmatically (library), flatten forms. Input validation, automatic calculations and conditional behaviour: declarative cases (Hide actions, `/CO` order) first; JavaScript-driven ones: Acrobat helper calls run natively, everything else reported ([ADR 0021](../decisions/0021-pdf-javascript-policy.md)). Submit to external endpoints: off by default, confirm per submit. XFA: detect and report.
- **Crates:** `laminapdf-model` AcroForm field tree; appearance generation for field values ([04 §3.5](../research/pdf/04-interactive-security.md)); widgets as DOM overlays in `@laminapdf/viewer`.
- **Save:** incremental. Signed files: field filling allowed when DocMDP P2/P3 permit, blocked for locked fields.
- **Web vs desktop:** identical.
- **Todos:** [E8a](../todos/done/E8a-adr-0021-javascript-policy.md) ADR 0021: PDF JavaScript policy · [E8b](../todos/done/E8b-form-filling-feature-plan.md) feature plan · [E8c](../todos/done/E8c-acroform-field-model.md) The form view, `SetFieldValue`, tab order and field-level locks · [E8d](../todos/done/E8d-field-appearances.md) Value appearances for every field type · [E8e](../todos/done/E8e-field-widgets-ui.md) Fill & Sign: the form layer, tab order, required and read-only · [E8f](../todos/done/E8f-declarative-behaviour.md) Native formatting, validation and calculation (ADR 0021) · [E8g](../todos/done/E8g-form-data-and-flatten.md) Form data (FDF, XFDF, JSON), programmatic fill and reset · [E8p](../todos/done/E8p-flatten-form.md) Flatten forms · [E8h](../todos/done/E8h-xfa-detection-and-notice.md) XFA: detection, `RemoveXfa` and the reader's notice · [E8i](../todos/done/E8i-form-actions-and-submit.md) Push buttons, form actions and submit · [E8j](../todos/done/E8j-validation-and-calculation-ui.md) Formatted input, validation messages and calculated fields in the reader · [E8k](../todos/done/E8k-form-data-ui.md) The Form data menu · [E8l](../todos/ready/E8l-phone-form-filling.md) Phone: fill a form field by field · [E8m](../todos/ready/E8m-desktop-forms.md) Desktop: form filling and data · [E8n](../todos/done/E8n-flat-form-tools.md) Flat forms: the Text, Check and Date tools · [E8o](../todos/done/E8o-live-form-differential.md) The live form differential.

#### E9. Form authoring

- **Plan:** [E9 form authoring](editor/e9-form-authoring.md).
- **Ships (group E):** create, move, resize and configure all field types, signature fields, validation and format settings, calculation order, tab order editor, accessible field labels (`/TU`, overlaps L), automatic field detection on flat forms (heuristic, optional).
- **Crates:** as E8, plus form-design mode in `@laminapdf/ui` and field suggestions in `laminapdf-extract`.
- **Save:** incremental on `Free`. Authoring is class `Document`, except a new invisible signature field, which is class `Signature`: on a certified file every other change is a DocMDP violation (P2 and P3 allow the new invisible signature field), saved only after the user confirms invalidating the named signatures; with approval signatures it saves as an incremental update unless it touches a locked or signed field ([E9 plan §5](editor/e9-form-authoring.md#5-saving-and-the-save-constraint)).
- **Web vs desktop:** identical.
- **Todos:** [E9a](../todos/done/E9a-form-authoring-feature-plan.md) feature plan · [E9k](../todos/done/E9k-authoring-save-checks.md) The save planner's checks of authoring ops · [E9b](../todos/done/E9b-field-creation-ops.md) Create and delete form fields · [E9e](../todos/done/E9e-field-configuration-ops.md) Change, rename and move fields · [E9f](../todos/done/E9f-signature-fields.md) Signature fields, with locks and seed values · [E9g](../todos/done/E9g-behaviour-and-order-ops.md) Behaviours, calculation and tab order · [E9c](../todos/done/E9c-form-design-mode.md) Form design mode: field tools, move and resize, the inspector · [E9h](../todos/done/E9h-behaviour-and-tab-order-ui.md) Behaviour settings, tab order and labels · [E9d](../todos/done/E9d-automatic-field-detection.md) Suggest fields on flat forms · [E9i](../todos/done/E9i-field-detection-review-ui.md) Review suggested fields on flat forms · [E9j](../todos/ready/E9j-desktop-form-design.md) Desktop: form design, and the round's close.

#### E10. Signatures

- **Plan:** [E10 signatures](editor/e10-signatures.md).
- **Ships (group F):** handwritten signature image, draw/type e-signature (visual, non-cryptographic, clearly labelled), certificate-based digital signatures (PAdES B-B, B-T), verify signatures (integrity, chain, revocation where reachable), certify (DocMDP), trusted timestamps, inspect signer identity and certificates, lock fields after signing, allowed changes after certification, signature status and modification warnings (revision diff analysis), signing via external services (two-phase: prepare → external sign → inject).
- **Crates:** ADR 0020; signature module over `laminapdf-save` (ByteRange placeholder, incremental append), RustCrypto + `cms`; validation diff between revisions.
- **Save:** signing makes the document `AppendOnly`; signing always runs after any pending rewrite (redact → rewrite → sign).
- **Web vs desktop:** web signs with WebCrypto keys or an imported PKCS#12 kept on the device; desktop adds OS keychains and PKCS#11 smart cards/tokens. Timestamping on web goes through the optional TSA proxy (sends a hash only).
- **Todos:** [E10a](../todos/done/E10a-adr-0020-signatures.md) ADR 0020: signatures, crypto backends and key storage per platform · [E10b](../todos/done/E10b-signatures-feature-plan.md) feature plan · [E10c](../todos/done/E10c-visual-signatures.md) Visual signatures: image, drawn and typed (non-cryptographic) · [E10d](../todos/done/E10d-pades-signing-core.md) PAdES B-B signing core with two-phase external signing · [E10e](../todos/ready/E10e-timestamps-and-tsa-proxy.md) Trusted timestamps (B-T, document timestamps) and the optional TSA proxy Worker · [E10f](../todos/done/E10f-certification-and-locking.md) Certification (DocMDP), field locking (FieldMDP) and allowed changes · [E10g](../todos/done/E10g-signature-validation.md) Signature validation: integrity, chain, revocation, signer inspection · [E10h](../todos/done/E10h-revision-diff-and-attacks.md) Revision diff analysis, modification warnings and attack-catalogue tests · [E10i](../todos/ready/E10i-platform-signers.md) Platform key storage: OS keychains and PKCS#11 (desktop), WebCrypto and PKCS#12 (web) · [E10j](../todos/ready/E10j-signature-ui.md) Signing flow and signature panel UI.

### Phase 6: advanced workflows

#### E11. Security and sanitisation

- **Ships (group G):** document-open password, encrypt (AES-256 `/V 5 /R 6` for writing; reading every standard revision already works since [library B2](pdf-library.md#b2-document-model)), permission passwords, restrict print/copy/edit, remove security with authorisation, remove hidden metadata and comments, sanitise embedded content, remove attachments and scripts, inspect encryption, certificate-based (public-key) security (read first, write later), remove hidden layers and information.
- **Crates:** `laminapdf-save` encrypt on write (over the B2 crypt filters in `laminapdf-syntax`); public-key handler read; sanitiser as a set of ops with a report.
- **Save:** `RequiresRewrite`. On signed files, warn that signatures will be invalidated.
- **Web vs desktop:** identical; keys never leave the device.
- **Todos:** [E11a](../todos/done/E11a-security-and-sanitisation-feature-plan.md) feature plan · [E11b](../todos/done/E11b-encrypt-on-write.md) AES-256 encryption on write, passwords and permissions; inspect encryption · [E11c](../todos/done/E11c-remove-security.md) Remove security with authorisation and change passwords · [E11d](../todos/done/E11d-sanitiser.md) Sanitiser ops with a report · [E11e](../todos/ready/E11e-public-key-security.md) Public-key (certificate) security: read, write behind a flag · [E11f](../todos/done/E11f-protect-dialog-and-inspector.md) Protect dialog and encryption inspector · [E11g](../todos/done/E11g-sanitise-dialog-and-report.md) Sanitise dialog and report · [E11h](../todos/done/E11h-strip-hidden-content.md) Strip hidden layers and off-page content · [E11i](../todos/done/E11i-sanitiser-follow-ups.md) Sanitiser follow-ups · [E11j](../todos/done/E11j-off-page-annotations-and-shared-form-text.md) Annotations off the page and hidden text in shared forms · [E11k](../todos/done/E11k-encryption-follow-ups.md) Encryption follow-ups: protected pages as forms, and the viewer's summary · [E11l](../todos/done/E11l-wipe-held-passwords.md) Wipe the passwords held with documents and merge inputs. The round's plan: [E11 security and sanitisation](editor/e11-security-and-sanitisation.md).

#### E12. Redaction

- **Ships (group G):** permanent redaction (mark with Redact annotations, review, apply), search sensitive content to redact (text, regex, patterns such as emails and card numbers, plus OCR text from E13 when present).
- **Crates:** `laminapdf-content` removes glyphs, image pixels and vector paths under redaction areas; removes matching text from annotations, form values, metadata, bookmarks and the structure tree.
- **Save:** `RequiresRewrite`, no prior revisions kept. Tests prove that redacted text cannot be extracted with pdf.js, PDFium, pypdf and pdftotext, and that no previous revision survives.
- **Web vs desktop:** identical.
- **Todos:** [E12a](../todos/done/E12a-redaction-feature-plan.md) feature plan · [E12b](../todos/done/E12b-mark-and-review.md) Mark and review: Redact annotations and preview · [E12c](../todos/done/E12c-apply-content-removal.md) Remove text under the marks · [E12p](../todos/done/E12p-glyph-ink-boxes.md) Per-glyph ink boxes for outline fonts · [E12q](../todos/ready/E12q-strip-covered-placeholder.md) Covered text leaves the placeholder when stripped · [E12r](../todos/done/E12r-redact-fuzz.md) The redact fuzz target and the extraction differential · [E12g](../todos/done/E12g-draw-graph-and-copy-on-write.md) Copy on write along the draw path, and pruning · [E12h](../todos/ready/E12h-paths-shadings-patterns.md) Cut paths, remove shadings and patterns · [E12k](../todos/ready/E12k-image-pixels.md) Blank image pixels · [E12d](../todos/ready/E12d-scrub-annotations-fields-actions.md) Scrub annotations, fields, actions and scripts · [E12l](../todos/ready/E12l-scrub-metadata-attachments.md) Scrub metadata, attachments and catalog layers · [E12m](../todos/ready/E12m-fonts-and-tags.md) Font residue and the structure tree · [E12i](../todos/ready/E12i-verify-and-report.md) Verify redactions and the report · [E12n](../todos/ready/E12n-save-scan-and-rewrite.md) Save-time scan, rewrite without history, fresh `/ID[0]` · [E12o](../todos/ready/E12o-ungate-and-sdk.md) Make `ApplyRedactions` public · [E12j](../todos/ready/E12j-apply-dialog-and-report.md) Apply dialog and verification report · [E12e](../todos/ready/E12e-sensitive-search.md) Search sensitive content to redact · [E12f](../todos/ready/E12f-leak-tests.md) Redaction leak tests across pdf.js, PDFium, pypdf and pdftotext; round close. The round's plan: [E12 redaction](editor/e12-redaction.md).

#### E13. OCR and conversion

- **Ships:** group H: scanned → searchable PDF (invisible text layer), Word/Excel/PowerPoint → PDF, HTML/webpages → PDF, PDF → Word, PDF tables → Excel. Group A: convert outlined or scanned text via OCR.
- **Crates:** OCR text layer emission in `laminapdf-build` (text render mode 3, from hOCR/ALTO); converters are external engines.
- **Server:** ADR 0013. OCR and Office conversion in Containers via Workflows; HTML → PDF via Browser Run; lamina post-processes output (tags, PDF/A). Engine licences checked in the ADR (no AGPL in shipped artefacts).
- **Web vs desktop:** web offers client-side OCR for small documents (WASM OCR engine, if its licence and size fit) and opt-in server OCR; desktop runs OCR locally with an optional engine download. Office conversion is server-only on web and optional local on desktop.
- **Todos:** [E13a](../todos/ready/E13a-adr-0013-heavy-jobs.md) ADR 0013: heavy jobs on Workflows + Containers; OCR and conversion engines and licences · [E13b](../todos/ready/E13b-ocr-and-conversion-feature-plan.md) feature plan · [E13c](../todos/ready/E13c-ocr-text-layer.md) Invisible OCR text layer from hOCR/ALTO · [E13d](../todos/ready/E13d-local-ocr.md) Client-side OCR on web and local OCR on desktop · [E13e](../todos/ready/E13e-server-jobs-infrastructure.md) Opt-in server jobs: Workflows + Containers with R2 lifecycle (OCR and Office conversion) · [E13f](../todos/ready/E13f-office-and-html-to-pdf.md) Office → PDF and HTML → PDF (Browser Run) with lamina post-processing · [E13g](../todos/ready/E13g-pdf-to-word-excel.md) PDF → Word and PDF tables → Excel (server).

#### E14. Compare, revisions and batch

- **Ships (group M):** inspect incremental updates and revisions (open any prior revision read-only), compare versions visually (pixel diff) and structurally (text, objects, annotations). Batch processing (06 §9 phase 6): apply a saved sequence of ops to many files.
- **Crates:** `laminapdf-save` revision index, `laminapdf-render` for visual diff, `laminapdf-text` for text diff.
- **Server:** optional batch via Workflows (ADR 0013).
- **Web vs desktop:** desktop batches folders locally; web batches selected files locally and offers opt-in server batch.
- **Todos:** [E14a](../todos/ready/E14a-compare-revisions-batch-feature-plan.md) feature plan · [E14b](../todos/ready/E14b-revision-browser.md) Revision index and revision browser · [E14c](../todos/ready/E14c-compare.md) Visual and structural compare · [E14d](../todos/ready/E14d-batch-runner.md) Batch runner over saved op sequences (local) · [E14e](../todos/ready/E14e-server-batch.md) Optional server batch via Workflows.

#### E15. Accessibility

- **Ships (group L):** add structure tags (headings, paragraphs, lists, tables), logical reading order, alt text for images, document language, mark decorative artifacts, accessible form labels, accessible link descriptions, check missing fonts / Unicode mappings, run accessibility validation (Matterhorn machine checks), fix tagging and structure issues, PDF/UA-compliant output. Group I: define reading order and logical structure tags. Group H: convert to PDF/UA.
- **Crates:** structure-tree editing in `laminapdf-model`; checks shared with the library's B8 profiles. veraPDF stays a CI tool, or runs as an external process in an optional Container (GPL, never linked).
- **Save:** incremental on `Free`; tagging a signed file invalidates signatures unless done as allowed incremental changes.
- **Web vs desktop:** identical; tag tree panel and reading-order overlay on both.
- **Todos:** [E15a](../todos/ready/E15a-accessibility-feature-plan.md) feature plan · [E15b](../todos/ready/E15b-structure-tree-editing.md) Structure-tree editing model, tag tree panel and reading-order overlay · [E15c](../todos/ready/E15c-tagging-tools.md) Tagging tools: headings, lists, tables, artifacts, alt text, language, form and link labels · [E15d](../todos/ready/E15d-accessibility-checks.md) Matterhorn machine checks, missing fonts/Unicode checks and fix-ups · [E15e](../todos/ready/E15e-pdfua-output.md) PDF/UA output and veraPDF agreement in CI; round close.

#### E16. Optimisation and print production

- **Ships (group K):** compress, downsample and recompress images, embed or subset fonts, remove unused objects, deduplicate resources, linearise, flatten transparency, convert colour spaces, ICC profiles and output intents, bleed/trim/crop boxes, print-ready preflight, validate PDF/A or PDF/X, imposition and booklet, spot colours and overprint preview. Group C: booklet / N-up layouts. Group H: convert to PDF/A and PDF/X.
- **Crates:** `laminapdf-save` (object streams, linearisation, garbage collection), image codecs, colour management module; preflight rules as data.
- **Save:** `RequiresRewrite` for optimisation; signed files warned.
- **Server:** optional batch optimisation (ADR 0013).
- **Web vs desktop:** desktop recommended for large print files (memory); web enforces size limits from `Limits`.
- **Todos:** [E16a](../todos/ready/E16a-optimisation-print-feature-plan.md) feature plan · [E16b](../todos/ready/E16b-structural-optimiser.md) Optimiser: unused objects, dedupe, object streams, linearisation · [E16c](../todos/ready/E16c-images-and-fonts.md) Downsample and recompress images; embed or subset fonts · [E16d](../todos/ready/E16d-colour.md) Colour conversion, ICC and output intents, spot colours and overprint preview, page boxes for print · [E16e](../todos/ready/E16e-preflight-and-conversion.md) Preflight rules as data; PDF/A and PDF/X conversion and validation; transparency flattening · [E16f](../todos/ready/E16f-imposition.md) Imposition, booklet and N-up · [E16g](../todos/ready/E16g-server-batch-optimise.md) Optional server batch optimisation.

#### E17. Advanced interactions

- **Ships (group M):** add/edit JavaScript actions (authoring only; never run, per ADR 0021), interactive buttons, event-triggered actions, manage/show/hide layers (OCGs; visibility toggles also in the reader), embed audio and video (Screen/Rendition and RichMedia, playback on desktop first), rich-media annotations, 3D models (`read`: detect and show a poster; interactive 3D out of scope for now), measurement tools and scales, geospatial coordinates (`read`, measure on maps), document open actions. Group D: audio annotations playback.
- **Crates:** `laminapdf-model` actions, OCGs, measurement dictionaries.
- **Save:** incremental on `Free`.
- **Web vs desktop:** media playback depends on codecs per platform; JavaScript never runs ([ADR 0021](../decisions/0021-pdf-javascript-policy.md)).
- **Todos:** [E17a](../todos/ready/E17a-advanced-interactions-feature-plan.md) feature plan · [E17b](../todos/ready/E17b-action-editor.md) Action editor: JavaScript authoring, buttons, event-triggered and open actions · [E17c](../todos/ready/E17c-layers.md) Layers panel: show/hide and edit optional content groups · [E17d](../todos/ready/E17d-media.md) Media: Screen/Rendition, RichMedia and audio annotation playback · [E17e](../todos/ready/E17e-measurement.md) Measurement tools and scales; geospatial read · [E17f](../todos/ready/E17f-3d-detection.md) 3D detection with poster fallback; round close.

#### E18. Collaboration (hosted service)

- **Ships:** shared review of annotations, form values and page order; presence; comment notifications (optional email). Content edits and redactions take a lease or run as a server job that mints a new base revision.
- **Server:** ADR 0012: one Durable Object per document (SQLite storage, WebSocket hibernation), LWW per (record, property), deletes win, fractional indices for page order; base PDFs immutable and content-addressed in R2; PDF bytes never cross the socket; accounts and sharing on D1 (`auth` spike).
- **Web vs desktop:** identical; desktop works offline and syncs on reconnect.
- **Todos:** [E18a](../todos/ready/E18a-adr-0012-collaboration.md) ADR 0012: collaboration — Durable Object per document, LWW records, leases · [E18b](../todos/ready/E18b-collaboration-feature-plan.md) feature plan · [E18c](../todos/ready/E18c-layer-document-schema.md) Layer-document schema and record ↔ op mapping · [E18d](../todos/ready/E18d-durable-object-server.md) Collaboration server: Durable Object per document, R2 base revisions, D1 index · [E18e](../todos/ready/E18e-client-sync-and-presence.md) Client sync, presence and offline sync on desktop · [E18f](../todos/ready/E18f-sharing-and-notifications.md) Sharing, roles and comment notifications · [E18g](../todos/ready/E18g-leases-and-base-revisions.md) Leases for content edits and redactions; server jobs minting new base revisions · [E18h](../todos/ready/E18h-load-test.md) Load test: 50 concurrent reviewers on one document; round close.

### Feature-group coverage

| Group | Rounds |
| --- | --- |
| A Text and typography | B9/C5 (extract, read), E3 (links), E6 (add), E7 (edit), E13 (OCR) |
| B Images and vector graphics | E3 (extract), E4 (as annotations), E6 (add), E7 (edit existing) |
| C Page organisation and geometry | E2, E6 (headers/footers), E16 (booklet/N-up) |
| D Comments and annotations | C6 (display), E4, E5, E17 (audio) |
| E Interactive forms | C6 (display), E8, E9 |
| F Signatures and approval | E10 |
| G Security and privacy | B2 (decrypt), C4 (open encrypted), E11, E12 |
| H Conversion and extraction | C5–C6 (render, text), E2, E3, E13, E15, E16 |
| I Navigation and structure | C6 (read), E2 (labels), E3, E15 (reading order) |
| J Metadata and attachments | C6 (properties), E1, E3 |
| K Printing and optimisation | C6/D4 (print), E16 |
| L Accessibility | C5/C7 (read tagged), E15 |
| M Advanced interactions | E3 (associated files), E14 (revisions, compare), E17 |

## 8. Risks

| Risk | Mitigation |
| --- | --- |
| Editing existing text is open-ended (06 §7 rank 7) | Ship E6 (add content) first; best-effort labelling; corpus of real edits; never break files we can't edit (fall back to read-only) |
| Re-render latency after content edits (two parsers) | Overlay rendering for annotations/fields; incremental reload of touched pages measured from E6; since E19f ([ADR 0033](../decisions/0033-redraw-revisions.md)), each redraw appends only what changed ([E19j](../todos/ready/E19j-redraw-revisions.md)), skips save-only work ([E19h](../todos/ongoing/E19h-redraw-copy.md)) and rewrites a repaired file once ([E19i](../todos/ready/E19i-repaired-file-base.md)); hayro long-term |
| Redaction leaks | Dedicated E12 with extraction tests across four tools and revision checks |
| Signature validation attacks (shadow, incremental) | Revision diff analysis in E10; tests from published attack catalogues; external review before release |
| Scope (~180 ops) | Capability matrix as the single source of truth; rounds deliver user-visible value in order |
| Engine licences for OCR/conversion | ADR 0013 checks each engine; external process boundary for copyleft tools |
| JavaScript in forms | ADR 0021 before E8; declarative cases first |

## 9. Open questions

1. JavaScript: never execute, or run a restricted sandbox (for example a WASM JS engine with only the Acrobat form-helper API) for formatting and calculation? *Answered by [ADR 0021](../decisions/0021-pdf-javascript-policy.md): never execute; the form helpers are recognised as data and run natively, and a sandbox comes back only by amendment, on E8f's evidence.*
2. Which OCR engine (licence, size, quality) for client-side and Container use?
3. Is batch processing a desktop/CLI feature only, or also a hosted service?
4. Do we build a layout-aware "reflow edit" mode for paragraphs, or keep line-level editing only? *Answered 2026-11-13: line-level for E7; paragraph reflow is a later round ([E7 plan §10](editor/e7-editing-existing-content.md#10-decisions-on-the-open-questions)).*
5. Qualified electronic signatures (eIDAS QES) via remote signing services: in scope, and which providers? *Answered 2026-11-25 by [ADR 0020 §11](../decisions/0020-signatures-and-crypto-backends.md#11-qualified-signatures-eidas-qes): lamina builds the PAdES container and takes the provider's signature through the external signer; eID cards and QSCD tokens work through PKCS#11 on desktop; no remote-signing client and no named providers are planned.*
6. Does collaboration (E18) need accounts, or can it start with capability links?

## 10. To-dos

Each round's todos (one per PR, with dependencies) are linked from [§7](#7-phases-and-rounds) and on the [todo board](../todos/README.md); this checklist is the summary.

### Cross-cutting
Todos: [X2](../todos/done/X2-capability-matrix.md) (capability matrix; E1a and E1f depend on it)
- [x] Assign stable IDs `<group>.<nn>` to all operations in 06 §3 and create `docs/capabilities/manifest.toml`
- [x] Implement test tagging and `cargo xtask capabilities`; generate `docs/capabilities/README.md`
- [x] CI gate: no status claimed without a passing tagged test
- [x] Show the capability matrix in the app (E1) and docs site (the generated page is [`docs/capabilities/`](../capabilities/README.md)): the web reader's page at `/capabilities`, which the docs site's Choosing a PDF library page links to ([E1f](../todos/done/E1f-metadata-ui-capability-page.md))

### E1. Editing foundation
- [x] Feature-plan PR for E1 ([E1a](../todos/done/E1a-editing-foundation-feature-plan.md), [plan](editor/e1-editing-foundation.md))
- [x] Interaction-mode state machine in `@laminapdf/ui` ([E1d](../todos/done/E1d-edit-session-undo-ui.md))
- [x] Undo/redo commands, shortcuts and history panel ([E1d](../todos/done/E1d-edit-session-undo-ui.md))
- [x] Save, Save as and Download copy through the `Platform` adapter (web: [E1e](../todos/done/E1e-save-and-constraint-banner.md); desktop: [E1i](../todos/done/E1i-desktop-save-in-place.md))
- [ ] `SaveConstraint` banner and explanations
- [x] Metadata editing ops (J.01–J.03, J.10) writing Info and XMP in sync, with round-trip tests in core, `@laminapdf/sdk`, web, desktop (core and `@laminapdf/sdk`: [E1c](../todos/done/E1c-metadata-ops.md); web: [E1f](../todos/done/E1f-metadata-ui-capability-page.md); desktop: [E1j](../todos/done/E1j-desktop-properties.md))
- [x] XMP packet parse/update for Info-mapped properties; create a packet when missing ([E1b](../todos/done/E1b-xmp-packet-model.md))
- [x] Redraw after an edit: the document worker reloads PDFium from the incremental update, and the viewer redraws only the touched pages at their new sizes, with the cost measured ([E1g](../todos/done/E1g-redraw-after-edit.md), [plan §6](editor/e1-editing-foundation.md#6-redrawing-after-an-edit))
- [x] PDF/A-aware metadata edits: keep `pdfaid:`, warn before a save that breaks the claim; tests that veraPDF still passes on edited PDF/A fixtures ([E1c](../todos/done/E1c-metadata-ops.md))

### E2. Page organisation
- [x] Feature-plan PR for E2 ([E2a](../todos/done/E2a-page-organisation-feature-plan.md))
- [ ] Page ops (insert, delete, duplicate, reorder, rotate, reverse, replace) as view-level `LaminaPdfId` mapping ([E2b](../todos/done/E2b-page-structure-ops.md), done for the web; desktop: [E2n](../todos/done/E2n-desktop-organise.md), and [E2u](../todos/done/E2u-desktop-sources-and-folders.md) for replace)
- [x] Merge with outline, destination, AcroForm and struct-tree remapping
- [x] Split by count, ranges and bookmarks; extract and export pages
- [x] `laminapdf-content` append API: wrap existing content in `q … Q`, append streams, register Form XObjects, balance `q`/`Q` by token scan
- [x] Crop, resize (content scaled via the append API), page boxes, orientation; crop warning ([E2g](../todos/done/E2g-page-labels.md), done for the web and the desktop: [E2n](../todos/done/E2n-desktop-organise.md))
- [x] Page labels editor ([E2g](../todos/done/E2g-page-labels.md), done for the web and the desktop: [E2n](../todos/done/E2n-desktop-organise.md))
- [x] Thumbnail drag-and-drop and multi-select UI ([E2h](../todos/done/E2h-page-organiser-ui.md), done for the web and the desktop: [E2n](../todos/done/E2n-desktop-organise.md))
- [x] DocMDP gating tests on signed fixtures ([E2i](../todos/done/E2i-signed-gating-and-close.md): every op on every signed fixture, the cross-op labels test, and the round's web and shared columns closed)

### E3. Navigation, attachments, inspection and extraction
- [x] Feature-plan PR for E3
- [ ] Bookmark editor (nested, drag), links and named destinations, TOC generator
- [ ] Initial view and page display settings
- [ ] General XMP editor (custom and extension schemas); attachments panel (add, extract, delete); `/AF` support
- [ ] Object inspector (objects, streams, references, revisions)
- [ ] Fonts and colour profiles report; version and conformance claims
- [ ] Images → PDF; page export to PNG/JPEG/TIFF; text, image, link and attachment extraction

### E4. Markup and drawing annotations
- [x] Feature-plan PR for E4
- [ ] Annotation model with `/NM` IDs and overlay rendering
- [ ] Appearance-stream generator for every subtype shipped
- [ ] Tools: highlight, underline, strike-through, note, caret, ink, shapes, lines, arrows, callouts, text boxes
- [ ] Properties panel (colour, opacity, border, line endings)
- [x] Round-trip tests: appearance identical in pdf.js and PDFium ([E4g](../todos/done/E4g-appearance-parity-suite.md): pdf.js and hayro within 0.9 % of PDFium, nightly)

### E5. Review, stamps and interchange
- [x] Feature-plan PR for E5
- [ ] Comment panel with replies, status, filter and search
- [ ] Custom stamps (image, dynamic text) and file-attachment annotations
- [ ] XFDF and FDF import/export with tests against Acrobat-produced fixtures
- [ ] Flatten annotations via the E2 append API; comment summary export

### E6. Adding content to pages
- [x] Feature-plan PR for E6
- [x] Add text, images, shapes and stamps as page content via Form XObjects (the library and SDK: images and shapes [E6b](../todos/done/E6b-place-images-and-shapes.md), text [E6c](../todos/done/E6c-add-text.md); the web reader: [E6e](../todos/done/E6e-content-tools-ui.md); the desktop reader: [E6j](../todos/done/E6j-desktop-content-tools.md))
- [x] Watermarks and backgrounds; headers, footers, page numbers, Bates numbering (the library and SDK: [E6d](../todos/done/E6d-watermarks-headers-footers.md); the web reader's dialog: [E6g](../todos/done/E6g-page-marks-dialog.md); the desktop's: [E6k](../todos/done/E6k-desktop-page-marks.md))
- [x] Measure and budget touched-page reload time in web and desktop (measured and gated against CI baselines, advisory until recorded: [E6 plan §6a](editor/e6-adding-content.md#6a-reload-after-a-content-edit-measured-and-gated), [E6f](../todos/done/E6f-reload-budget.md))

### E7. Editing existing content
- [x] Write ADR 0022 (content-stream editing model for existing content)
- [x] Feature-plan PR for E7
- [x] Content IR with object identity, hit testing and the span-preserving encoder ([E7c](../todos/done/E7c-content-ir.md))
- [x] Select and transform existing objects (the library and SDK: [E7d](../todos/done/E7d-select-transform-existing.md); the reader: [E7k](../todos/done/E7k-select-transform-ui.md))
- [ ] Text-run detection (MCID first, heuristics second) and in-place text editing (the library and SDK: [E7e](../todos/done/E7e-text-runs-and-inline-edit.md); the reader: [E7l](../todos/done/E7l-inline-text-editor.md))
- [ ] Font handling: reuse subset when possible, re-subset or substitute otherwise
- [ ] Search and replace across the document
- [x] Stacking order, clipping, vector path editing (library, SDK and reader: [E7d](../todos/done/E7d-select-transform-existing.md), [E7h](../todos/done/E7h-vector-clipping-masks.md))
- [ ] Struct-tree and MCID maintenance; PDF/A/UA claim checks on save
- [ ] Edit-corpus tests: output renders identically except edited regions (harness and nightly job landed with E7j; 79 files still to classify)

### E8. Form filling and data
- [x] Write ADR 0021 (PDF JavaScript policy) ([E8a](../todos/done/E8a-adr-0021-javascript-policy.md))
- [x] Feature-plan PR for E8 ([E8b](../todos/done/E8b-form-filling-feature-plan.md))
- [x] The form view, `SetFieldValue`, tab order and field-level locks in the library ([E8c](../todos/done/E8c-acroform-field-model.md))
- [ ] Field widgets as DOM overlays; tab order; required/read-only
- [x] Value appearance generation for every field type ([E8d](../todos/done/E8d-field-appearances.md))
- [ ] Declarative validation, calculation order and Hide actions
- [ ] FDF, XFDF and JSON import/export; reset; flatten
- [x] XFA detection and user-facing report ([E8h](../todos/done/E8h-xfa-detection-and-notice.md))
- [x] Push buttons, form actions and confirmed submit ([E8i](../todos/done/E8i-form-actions-and-submit.md))

### E9. Form authoring
- [x] Feature-plan PR for E9 ([E9a](../todos/done/E9a-form-authoring-feature-plan.md))
- [x] The save planner's checks of authoring ops ([E9k](../todos/done/E9k-authoring-save-checks.md))
- [ ] Form-design mode: create, move, resize, configure every field type
- [ ] Signature fields; accessible labels; tab-order editor (web: [E9f](../todos/done/E9f-signature-fields.md), [E9h](../todos/done/E9h-behaviour-and-tab-order-ui.md); desktop: [E9j](../todos/ready/E9j-desktop-form-design.md))
- [x] Optional automatic field detection on flat forms (the rules: [E9d](../todos/done/E9d-automatic-field-detection.md); the review screen: [E9i](../todos/done/E9i-field-detection-review-ui.md))

### E10. Signatures
- [x] Write ADR 0020 (signatures and crypto backends, key storage per platform)
- [x] Feature-plan PR for E10
- [x] Visual signatures (image, drawn, typed) clearly labelled as non-cryptographic
- [ ] PAdES B-B/B-T signing with two-phase external signing API
- [x] Certification (DocMDP), field locking (FieldMDP)
- [ ] Validation: integrity, chain, revocation, revision diff analysis, status UI
- [ ] Desktop keychain and PKCS#11; web WebCrypto and PKCS#12
- [ ] Optional TSA proxy Worker (hash only)
- [x] Attack-catalogue tests (incremental saving, shadow attacks)

### E11. Security and sanitisation
- [x] Feature-plan PR for E11
- [x] AES-256 encryption on write (decryption exists since library B2)
- [x] The Protect dialog and encryption inspector (E11f)
- [x] Remove security with authorisation (E11c: the op, the check and the SDK; the remove dialog moved to E11f: decided by the owner, [#899](https://github.com/laudebugs/laminapdf/issues/899); E11c stays done)
- [x] Sanitiser ops with a report: metadata, comments, attachments, scripts and embedded content (E11d)
- [x] Hidden layers, off-page content and hidden text (E11h, split from E11d)
- [x] The Sanitise dialog and report panel (E11g)
- [x] Annotations off the page, and hidden text every drawing of a shared form hides (E11j)
- [x] A page of a protected PDF placed from its source, and the web reader's comment summary of a file that needs a password (E11k)
- [x] The passwords held with documents and merge inputs wiped on drop (E11l)
- [ ] Public-key security: read; write behind a flag

### E12. Redaction
- [x] Feature-plan PR for E12 ([plan](editor/e12-redaction.md))
- [x] Mark and review Redact annotations (E12b)
- [x] Remove text under the marks from the page content, behind its `cfg` (E12c)
- [x] Copy forms along the draw path and prune what nothing draws, behind the same `cfg` (E12g)
- [ ] Paths and shadings (E12h) and image pixels (E12k) under areas; scrub annotations, fields and actions (E12d), metadata and attachments (E12l), fonts and the struct tree (E12m)
- [ ] Verify, rewrite with no earlier revision, check (E12i), save and rewrite (E12n), make `ApplyRedactions` public (E12o); the apply dialog and report (E12j)
- [ ] Pattern search for sensitive content (E12e)
- [ ] Leak tests with pdf.js, PDFium, pypdf, pdftotext; revision-drop tests (E12f)

### E13. OCR and conversion
- [ ] Write ADR 0013 (Workflows + Containers, engines and licences)
- [ ] Feature-plan PR for E13
- [ ] Invisible OCR text layer from hOCR/ALTO in `laminapdf-build`
- [ ] Client-side OCR prototype (web) and local OCR (desktop)
- [ ] Container images for OCR and Office conversion; Workflow with R2 lifecycle expiry
- [ ] HTML → PDF via Browser Run with lamina post-processing
- [ ] PDF → Word and tables → Excel (server), with quality fixtures

### E14. Compare, revisions and batch
- [ ] Feature-plan PR for E14
- [ ] Revision browser (open any prior revision read-only)
- [ ] Visual diff and structural diff views
- [ ] Batch runner over saved op sequences (desktop folders, web file sets, optional Workflows)

### E15. Accessibility
- [ ] Feature-plan PR for E15
- [ ] Tag tree panel and reading-order overlay
- [ ] Tagging tools: headings, paragraphs, lists, tables, artifacts, alt text, language
- [ ] Machine-checkable Matterhorn checks with fix-ups
- [ ] PDF/UA export; veraPDF agreement tests in CI

### E16. Optimisation and print production
- [ ] Feature-plan PR for E16
- [ ] Optimiser: images, fonts, unused objects, dedupe, object streams, linearisation
- [ ] Colour conversion, output intents, overprint preview, spot colours
- [ ] Preflight rules as data; PDF/A and PDF/X conversion and validation
- [ ] Imposition, booklet and N-up

### E17. Advanced interactions
- [ ] Feature-plan PR for E17
- [ ] Action editor (links, buttons, events, open actions; JavaScript per ADR 0021)
- [ ] Layers panel (show/hide, edit OCGs)
- [ ] Media playback (Screen/Rendition, RichMedia) and audio annotations
- [ ] Measurement tools and scales; geospatial read
- [ ] 3D detection with poster fallback

### E18. Collaboration
- [ ] Write ADR 0012 (Durable Object per document, LWW records, leases)
- [x] Run the `auth` spike ([H1](../todos/done/H1-auth-spike.md)) and record the result in ADR 0011 (before the first round that needs accounts, which may be earlier than E18)
- [ ] Feature-plan PR for E18
- [ ] Layer-document schema for annotations, field values and page order
- [ ] Durable Object with SQLite storage and WebSocket hibernation; R2 base revisions; D1 index
- [ ] Presence, sharing links, offline sync on desktop
- [ ] Load test: 50 concurrent reviewers on one document

### E19. Editor responsiveness
- [x] Measure Edit mode's drags, edits and follow-up reads; record the web's reload baselines ([E19a](../todos/done/E19a-edit-mode-measurements.md))
- [x] An edit reads its touched pages once ([E19b](../todos/done/E19b-touched-page-reads.md)): one added-object and one object-list read per rectangle drawn on the 30-page file, fresh or after a scroll through it, against 3 and 2 fresh and 31 and 30 scrolled before
- [x] The edited page draws before the editor's reads; a page's objects are read once per revision ([E19c](../todos/done/E19c-reads-after-tiles.md)): an edit's page is drawn 70 ms after the pointer's release in Chromium, 86 ms in Firefox and 83 ms in WebKit, against 226, 259 and 247 ms before (the built reader on an Apple M1 Pro, the median of the first five edits on the 100-page file); after 50 pages were scrolled it is unchanged, near 290 ms
- [x] The overlay draws once a frame and changes only what moved ([E19d](../todos/done/E19d-overlay-frames.md)): a frame writes each node once however many moves it brings, and the layout reads inside pointer moves fell from 0.6–2.1 a frame to 0 (one at a drag's start) in Chromium, Firefox and WebKit; frame times on an Apple M1 Pro are unchanged
- [x] An edit renders only the components that show what changed ([E19e](../todos/done/E19e-edit-renders.md)): per rectangle drawn on the 30-page file, the reader's root draws twice for a session's first edit and not at all for a later one (6 and 5 before), the top bar 3 and 2 times (6 and 5), the rail never; React commits 12 and 9 times (14 and 12; 13 in WebKit on a fresh file)
- [x] Decide how an edit is redrawn when the unsaved work is large ([E19f](../todos/done/E19f-redraw-decision.md))
- [x] The desktop's part: its engine's queue, its reads, its root's renders and one redraw per move through the history ([E19g](../todos/done/E19g-desktop-responsiveness.md))
- [x] A redraw copy that skips what only a save needs ([E19h](../todos/ongoing/E19h-redraw-copy.md))
- [ ] Rewrite a repaired file once, not on every edit ([E19i](../todos/ready/E19i-repaired-file-base.md))
- [ ] Each redraw appends only what changed since the last one ([E19j](../todos/ready/E19j-redraw-revisions.md))

### Hosted service: accounts, cloud storage and sync
Todos: [H1](../todos/done/H1-auth-spike.md), [H2](../todos/ready/H2-accounts-and-login.md), [H3](../todos/ready/H3-cloud-document-storage.md), [H4](../todos/ready/H4-document-sync.md)
- [x] `auth` spike: login stack recorded in ADR 0011 ([H1](../todos/done/H1-auth-spike.md))
- [ ] Opt-in accounts and sign-in on web and desktop ([H2](../todos/ready/H2-accounts-and-login.md))
- [ ] Opt-in cloud storage of documents: R2 blobs, D1 index, per-user access ([H3](../todos/ready/H3-cloud-document-storage.md))
- [ ] Sync of cloud documents across devices ([H4](../todos/ready/H4-document-sync.md))
