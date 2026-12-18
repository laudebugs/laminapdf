# E11: security and sanitisation

**Status:** Draft

E11 lets a person protect a PDF with passwords and permissions, remove that protection when they hold the right to, and strip hidden information before a file leaves their hands. Reading encrypted files already works. Nothing writes an encrypted file, and no op removes metadata, scripts or attachments. The owner is asked to approve four things: the eight new ops (§2), the save rules (§5), the AES-256-only decision (§10, item 1) and the split of the round into six todos (§7).

The round has one hard rule: a protected or sanitised file must not leak what it claims to hide. PDFex (research 04 §7.7) showed that a file encrypted in part leaks through its plaintext parts, and the sanitising tools people use leave metadata, earlier revisions and attachments behind. So the tests scan the output bytes, and the sanitiser is finished only when `laminapdf reveal` finds nothing in the categories it removed.

- **Round:** [full-editor §E11](../full-editor.md#e11-security-and-sanitisation), phase 6, milestone M9 Advanced
- **Feature-plan todo:** [E11a](../../todos/done/E11a-security-and-sanitisation-feature-plan.md)
- **Follows:** [ADR 0005](../../decisions/0005-document-model.md) (overlay and `LaminaPdfId`s), [0006](../../decisions/0006-op-log-and-undo.md) (ops, barriers, undo), [0007](../../decisions/0007-save-planner.md) (the planner; §4 fixes the order redact, rewrite, sign), [0010](../../decisions/0010-platform-adapter.md) (capability flags), [0011](../../decisions/0011-cloudflare-topology-and-privacy.md) (privacy), [0018](../../decisions/0018-test-strategy.md) (test tiers), [0020](../../decisions/0020-signatures-and-crypto-backends.md) (RustCrypto, key stores), [0021](../../decisions/0021-pdf-javascript-policy.md) (scripts and XFA), [0026](../../decisions/0026-error-and-diagnostic-contract.md) (error codes)
- **Builds on:** [B2b](../../todos/done/B2b-standard-security-decryption.md) (decryption), [T2c](../../todos/done/T2c-reveal-command.md) (`laminapdf reveal`, the category names), [E3f](../../todos/done/E3f-attachments-and-associated-files.md) (attachments), [E5b](../../todos/done/E5b-comment-threads-and-review.md) (comments), [E7c](../../todos/done/E7c-content-ir.md) (the content IR), [E10](e10-signatures.md) (signatures, for E11e and for §5)
- **Design:** [G06 Protect](../../design/paper/sign-protect-redact.md#g06-protect), [G07 Sanitise](../../design/paper/sign-protect-redact.md#g07-sanitise)

## 1. Where things stand

Reading is complete. Writing, removing and sanitising do not exist.

- **Reading.** `laminapdf-syntax`'s `crypt` module reads R2 to R6 (RC4 40 and 128, AESV2, AESV3) through `authenticate` and `decrypt`. `laminapdf-cos` exposes `Document::is_encrypted`, `encryption()`, `permissions()` and `matched_password()`, and `OpenOptions::with_password`. The SDK takes `password` on open and retries an NFKC-normalised form after `wrong-password`. The UI has `PasswordDialog`.
- **No writer.** Core cannot encrypt: it has no encrypt function and no random source, and the workspace `Cargo.toml` lists no `cbc` or RNG crate. `aes`, `sha2` and `md-5` are workspace dependencies already, and the CBC chaining is hand-written in `crypt/aes.rs`.
- **The planner refuses.** An encrypted base adds `RewriteReason::EncryptedBase`, and every mode returns `encrypted-base` unless `SaveOptions::with_remove_encryption(true)` is set, which forces a plaintext full rewrite. Nothing re-encrypts. `Restriction` has no permission variant.
- **Ops.** `Op::requires_rewrite` is `false` for every variant. Metadata, XMP and attachment ops exist (`RemoveMetadata`, `RemoveXmpProperty`, `ReplaceXmpPacket`, `DeleteAttachment`, `DeleteAnnot`). No op touches scripts, actions, layers or encryption. `ModificationClass::Document` already names "encryption" in its doc comment.
- **The sanitiser's yardstick.** `laminapdf reveal` reports seven categories: `history`, `metadata`, `attachments`, `active-content`, `annotations`, `forms` and `hidden-content`. `laminapdf::redaction` and `revisions` hold `hidden_text` and the redaction warnings.
- **Fixtures.** `fixtures/encrypted/` holds R2 to R6 files made by qpdf, with the passwords in `passwords.json`. Hidden-content files exist in pieces (`attachments/`, `layers.pdf`, `links.pdf`, `metadata/`), and nothing combines them.
- **The matrix.** G.01 to G.05, G.08 to G.13 already carry `round = "E11"`, and G.11 targets `read`. This plan adds no rows and changes two targets: G.12 to `read` and G.13 to `write` (§2).

## 2. The operations

Eleven manifest rows, eight new ops. The strip ops are small and independent so the UI can offer them one at a time, and `Sanitise` is the preset that runs them together.

| ID | What it means | Ops and functions | Target | Todos (core and `pdf` · web · desktop) |
| --- | --- | --- | --- | --- |
| G.01 | Document-open password | `SetEncryption` (user password) | round-trip | E11b · E11f · E11f |
| G.02 | Encrypt a PDF | `SetEncryption` | round-trip | E11b · E11f · E11f |
| G.03 | Permission passwords | `SetEncryption` (owner password) | round-trip | E11b · E11f · E11f |
| G.04 | Restrict print, copy, edit | `SetEncryption` (`permissions`) | round-trip | E11b · E11f · E11f |
| G.05 | Remove security with authorisation | `RemoveEncryption` | round-trip | E11c · E11f · E11f (the remove dialog moved from E11c: decided by the owner, [#899](https://github.com/laudebugs/laminapdf/issues/899); E11c stays done) |
| G.08 | Remove hidden metadata and comments | `StripMetadata`, `StripAnnotations` | round-trip | E11d · E11g · E11g |
| G.09 | Sanitise embedded content | `StripActiveContent`, `Sanitise` | round-trip | E11d · E11g · E11g |
| G.10 | Remove attachments and scripts | `StripAttachments`, `StripActiveContent` | round-trip | E11d · E11g · E11g |
| G.11 | Inspect encryption | `encryption_info()` (a read) | read | E11b · E11f · E11f |
| G.12 | Certificate-based security | `SetEncryption` with recipients (the write half, behind `experimental_pubsec`) | read | E11e · E11e · E11e |
| G.13 | Remove hidden layers and information | `StripHiddenContent` | write | E11h (split from E11d, §7) · E11g (after E11h) · E11g (after E11h) |

A row's column flips in the todo that completes it. This plan changes two targets in the manifest, to match what the todos already say: G.13 becomes `write`, as E11d says, and G.12 becomes `read`, since the write half is experimental and ships off by default. The write half is tested all the same, and the README says "experimental".

Every op below is a barrier that requires a rewrite and has class `Document` (ADR 0006 §1). None takes an ambient input: a password is a `Secret` the caller passes, the entropy comes through `SaveOptions` (§2.1), and no op names a page or object, since each acts on the whole file.

| Op | Payload | Todo |
| --- | --- | --- |
| `SetEncryption` | `user`, `owner` (`Secret`s), `permissions`, `encrypt_metadata`, optional `recipients` | E11b, E11e |
| `RemoveEncryption` | none: authorisation is read from the open document's `matched_password()` and `/P` (§2.2) | E11c |
| `StripMetadata`, `StripAnnotations`, `StripAttachments`, `StripActiveContent`, `StripHiddenContent` | none: each acts on the whole file | E11d (`StripHiddenContent`: E11h) |
| `Sanitise` | `categories` (reveal's names); expands to the strip ops it names, so it adds no class of its own | E11d |

### 2.1 Encryption (G.01 to G.04, G.11)

`SetEncryption { user, owner, permissions, encrypt_metadata }` writes the standard security handler at R6: `/V 5`, `/R 6`, crypt filter `/StdCF` with `AESV3`, `/U`, `/UE`, `/O`, `/OE`, `/Perms`, `/EncryptMetadata`. The op is a barrier that requires a rewrite, class `Document`.

- **Passwords are `Secret`s.** A `Secret` is a byte string that zeroises on drop, prints as `<secret>` in `Debug`, and serialises as JSON `null` (a placeholder string such as `"<secret>"` could be someone's password). An op log that holds one cannot replay an encrypted save: the deserialiser reads the `null` back as a missing secret, and applying the op answers `secret-missing`. So the editor treats `SetEncryption` as unpersistable, the recovery copy and crash reports drop it with a notice, and the `fixtures/ops/v1/` sample holds `null`. Passwords stay in the worker (G06). As built in [E11l](../../todos/done/E11l-wipe-held-passwords.md) ([#902](https://github.com/laudebugs/laminapdf/issues/902)): `cos::OpenOptions` (its clones and `reopen_options` included) and `MergeInput::password` now wipe their password on drop. The field became an `Option<Secret>`, a breaking change, so it takes a minor release. Lamina PDF still leaves some copies unwiped: JavaScript strings, the JSON of open options and ops crossing into WebAssembly, and `RenderOpenOptions`. `hayro-syntax` also keeps a password for as long as its render document is open. The password guide tells readers.
- **Entropy is injected.** Core has no ambient randomness. `SaveOptions` takes 32 random bytes (`with_entropy_seed`, `entropySeed` in the SDK) and `SeededEntropy` expands them with SHA-256 in counter mode into the salts, the file key and every IV, so the options stay `Copy` and a fixed seed makes a save byte-reproducible. The SDK draws the seed from `crypto.getRandomValues` on every save, native shells pass `getrandom`'s. A save that encrypts without a seed fails with `encryption-no-entropy`.
- **Empty passwords.** The owner password is the one G06 calls the permissions password. An empty user password opens without a prompt (the reader already does this) and an empty owner password is replaced by a random one the user is told to keep, since R6 needs a distinct owner entry. Neither password set is the error `encryption-no-password`. The save reports a made owner password once (`SaveReport::generated_owner_password`), as a `Secret`.
- **Permissions.** `permissions` maps the dialog's controls to the `/P` bits ([04 §7.4](../../research/pdf/04-interactive-security.md#74-permission-bits-p)):

  | G06 control | Bits (ISO 32000-2 Table 22) |
  | --- | --- |
  | Printing: High quality | 3 and 12 |
  | Printing: Low resolution only | 3 |
  | Printing: Not allowed | none |
  | Copy text and images | 5 |
  | Fill in forms and sign | 9 |
  | Add comments | 6 |
  | Insert, rotate or delete pages | 11 |
  | Edit contents (no control in G06): off whenever a permissions password is set, and E11b records it | 4 |
  | Screen readers | 10, always set |

  Bit 10 is always set, as G06's note says, and a test fails if it isn't: a protected file must stay readable to assistive technology. PDF 2.0 deprecates the bit, and research 04 §7.4 says it did not verify how readers treat it, so E11b checks pdf.js and PDFium against a file with it on and leaves it set.
- **PDFex.** The writer encrypts every string and stream except those the standard exempts (the `/Encrypt` dictionary, `/ID`, a signature's `/Contents`, xref streams, and the metadata stream when `/EncryptMetadata` is false with an `Identity` crypt filter). A writer that cannot encrypt an object returns `encryption-incomplete` and writes nothing, and a test scans the output for a sentinel plaintext. `/Perms` is computed and checked on read-back.
- **Inspecting.** `encryption_info()` returns the handler, revision, version, cipher, key length, what `/EncryptMetadata` says, the permission bits and which password opened the file, built from `cos`'s `Encryption`, `permissions()` and `matched_password()`. The function never returns key material.

### 2.2 Removing and changing security (G.05)

`RemoveEncryption` removes `/Encrypt` and writes a full rewrite (no earlier revision survives). The save planner's existing `with_remove_encryption(true)` becomes this op's implementation. Changing passwords or permissions is `SetEncryption` on an encrypted base, so the dialog's **Change passwords or limits…** needs no third op.

Authorisation is a check the core makes before the op applies, never the UI's:

- the file opened with the **owner** password (`matched_password() == Owner`), or
- it opened with a **user** password that grants every permission bit (`/P` all set), which is the case for a file that is protected only to be opened.

A file whose empty user password opened it silently, with restrictions, is neither. The dialog asks for the owner password, authenticates it against `/O`, and on failure shows G06's "That password doesn't match" message. The error code is `owner-password-required`. Research 04 §7.5 explains why owner-only protection isn't security: someone with the user password can already read, copy and print, and the plan does not pretend otherwise.

As built in E11c: `laminapdf_cos::Document::may_change_security` is the check. For a user password on an R5 or R6 file it also needs a `/Perms` entry that is present and agrees with `/P`, and a save that keeps the encryption carries that verdict through the rebase, so a `/P` edited by hand grants nothing. The check stops such naive edits only: whoever holds an R6 file's user password holds its file key, and can forge a matching `/Perms`, or a new `/O` and `/OE` that unwrap the same key (research 04 §7.5). The plan (`SavePlanner::plan`) refuses as the save does. `Document::authenticate_owner` (`authenticateOwner` in the SDK, which also tries the password's NFKC form) takes the dialog's password: it checks it as the owner password only and must find the same file key, else `wrong-password` (`invalid-structure` for an `/OE` that unwraps another key). The password is not kept, and a failure changes nothing. The check runs when `RemoveEncryption` or `SetEncryption` over an encrypted base applies, and again when any writer drops or replaces the protection, so `SaveOptions::with_remove_encryption` (SDK `removeEncryption: true`) is held to it too. A file that isn't encrypted refuses `RemoveEncryption` with `not-encrypted`. Copying pages out of an encrypted file into any other document (whose own protection isn't examined) is held to the same check, eased only by bit 5, copying (`laminapdf_cos::Document::may_copy_out`, with a matching `/Perms` at R5/R6). That covers extracting, exporting and splitting, merging the file into another, inserting or replacing pages from it (into itself too, through its own bytes as a source), placing one of its pages as a form, and a comment summary's drawn pages, which fall back to a list. Bit 11 (assembly) is about restructuring the file itself and allows none of these. Otherwise `owner-password-required`; `add_source` with the permissions password lifts a held source's limit. Adding it that way also lifts the limit for a page placed as a form (built in [E11k](../../todos/done/E11k-encryption-follow-ups.md), [#903](https://github.com/laudebugs/laminapdf/issues/903)): the placement reads the source held under the blob's ID, as it was opened and authorised, and only a blob with no source behind it opens with the empty password. No op takes a password, since the object's spec is stored in the file and in the op log. An R2–R4 file's empty owner password is not tried on its own; the caller gives it, as for any other copy. Text extraction, Markdown, chunks and the viewer's copy layer are not held to it. Decided by the owner ([#900](https://github.com/laudebugs/laminapdf/issues/900)): only page copies are gated; attachments, text extraction and the target's `/P` are not. The remove dialog itself is built in E11f, which lifts the reader's block on editing encrypted files (decided by the owner, [#899](https://github.com/laudebugs/laminapdf/issues/899); E11c stays done).

### 2.3 Sanitising (G.08, G.09, G.10, G.13)

Five strip ops, each requiring a rewrite, class `Document`, each returning the items it removed. `categories` use `laminapdf reveal`'s names, so the report and the reveal listing speak one language.

| Op | Category | Removes |
| --- | --- | --- |
| `StripMetadata` | `metadata` | `/Info`, XMP, `/PieceInfo`, page and document thumbnails, `/Metadata` streams on objects; keeps nothing the conformance claims need unless the user also runs `RemoveConformanceClaims` (the report says so) |
| `StripAnnotations` | `annotations` | Comments and markup (every annotation except links, widgets and popups) with their replies; the preset leaves it unticked ("kept in this preset", G07) |
| `StripAttachments` | `attachments` | `/EmbeddedFiles`, `/AF`, File Attachment annotations, portfolio collections |
| `StripActiveContent` | `active-content` | `/Names /JavaScript`, `/OpenAction` and `/AA` scripts, Launch, SubmitForm, ImportData, GoToR and URI actions to external targets, and XFA |
| `StripHiddenContent` | `hidden-content` | Content in optional-content groups that are off, content wholly outside the page's CropBox, and the OCG dictionaries left empty |

`Sanitise { categories }` is the dialog's op. It expands to the matching strip ops in the log (so undo takes them together), and `history` adds nothing to the log because the rewrite itself drops earlier revisions, the unreferenced objects and the free list. Because `history` always runs, a sanitised file is always a single revision, as G07 says. Three cases need more than deletion:

- **XFA.** `StripActiveContent` removes `/AcroForm /XFA` whole (the stream or the packet array and every packet it names) and clears `NeedsRendering`, as the E11d todo specifies. The AcroForm fields stay as the static fallback. A dynamic XFA form shows a warning in the dialog first (G07).
- **Formatting scripts.** A field's `/AA` format and keystroke scripts go with the rest, and the report names the fields that lose their formatting (ADR 0021 §3).
- **Hidden content needs the IR.** An OCG-off content run can be dropped only by editing the content stream, so `StripHiddenContent` depends on E7c's content IR. Off-page content is cut at the CropBox. Neither flattens a page to an image: text stays text, which is what the Hacker News research (R8) asked for, and a test extracts text before and after.
- **The report.** `SanitiseReport` is JSON, schema `laminapdf.sanitise/1`, with one section per category, each removed item named by the object number `laminapdf reveal` lists, a "kept" section for unticked categories and a post-removal scan: `reveal` run on the result must list nothing in the removed categories. The scan runs inside the op, and a non-empty result is `sanitise-incomplete`, so a bug in a strip op shows up as a failed save. The report holds object numbers and counts, not document text.

As built in E11d, and how it differs from the bullets above:

- **One op, not an expansion.** `Sanitise { categories }` is one op in the log that runs the strip ops' removals itself, so undo takes them together, as planned. Its class is `Document` and it needs a rewrite, like each strip op.
- **The scan runs inside the op only.** After its removals the op runs `laminapdf-model`'s disclosure scan (the one `laminapdf reveal` reads) and a second scan over every object the full writer would write, from every trailer key, on the categories it ran; anything left fails the op with `sanitise-incomplete`, the transaction rolls back, and nothing is saved. Every walk is charged to a counted work budget; running out fails the op too. The removals walk every dictionary of every object, direct ones included, and decide what is an action from where it sits, resolving `/S` through references. Trailer keys the format doesn't define go with what they reach (listed under `history`). The save does not scan its output again: the full rewrite keeps only what the trailer reaches, so `history` needs no check, and the tests run `reveal` on every saved fixture and scan its bytes, decoded streams included. A save after a metadata strip skips the save-time metadata stamp, which would write Info and XMP back.
- **A file with nothing to remove** still asks the next save for a full rewrite (`Document::rewrite_requested`), so a sanitised file is one revision even when no category found anything.
- **What `StripActiveContent` takes.** The `/JavaScript` name tree, an `/OpenAction` action (a destination array stays), every `/AA`, every `/A` or `/PA` whose chain holds a script, a launch, a submission, an import, a `GoToR` or a `URI` (or a rendition with a `/JS`), and XFA. Internal links and other actions stay.
- **Unapplied Redact annotations stay.** `StripAnnotations` keeps them and the report names them (`redaction-marks-kept`): removing one hides nothing and drops the only sign that a redaction never happened. Decided by the owner ([#907](https://github.com/laudebugs/laminapdf/issues/907)).
- **`StripHiddenContent` and the `hidden-content` category** moved to [E11h](../../todos/done/E11h-strip-hidden-content.md) (§7's watch item): they edit content streams and need glyph widths, which only the `content-edit` build has.

As built in E11h:

- **Behind `content-edit`.** The op exists only in builds with content editing; the category is in every build (so the WebAssembly modules' types stay supersets of the base module's), and a build without content editing lists it as kept and warns `hidden-content-kept` (narrowed to that case). The SDK's `sanitise()` takes the category when the document was opened with the extract or text module loaded, and naming it in the base module is `extract-module-not-loaded`.
- **What goes.** Content in a group the default configuration turns off (`BDC /OC`, a `Do` of an XObject with an off `/OC`, an annotation with an off `/OC`); objects whose box lies wholly outside the CropBox; and low-contrast, tiny and covered text, judged glyph by glyph by `laminapdf-extract`'s flags, the ones `reveal` reports (decided by the owner, [#908](https://github.com/laudebugs/laminapdf/issues/908)). Then the off groups nothing kept names leave `/OCProperties`. A membership's `/VE` and `/P` are evaluated with Kleene logic, bounded; anything undecidable stays and is reported (fail closed).
- **Text stays text and keeps its place.** A glyph that goes becomes a `TJ` gap as wide as its advance, so the words after it stay put; the gap keeps the removed text's width, which matters less here than for redaction (ADR 0022 §8). Covered text is the exception: the owner chose a fixed placeholder advance for redaction ([#966](https://github.com/laudebugs/laminapdf/issues/966)), and since [E12q](../../todos/done/E12q-strip-covered-placeholder.md) covered glyphs get the same one, the line laid out again and the cover replaced by a box over the gap ([#926](https://github.com/laudebugs/laminapdf/issues/926), E12 plan §3.2).
- **Forms are edited in place,** not copied per page: a group's state belongs to the document, so a form drawn on two pages loses the same run on both. Hidden *text* inside a form stayed and was reported, since its flags depend on where the form is drawn (until E11j, below).
- **What stays is listed** in the report's `hiddenKept`: invisible text (OCR layers), clipped text, unapplied redactions, undecidable layers, content that clips or can't be measured, widgets in off groups, hidden text in forms, and off groups something kept still names.
- **The check** re-plans every page and form against the configuration as it was before the removals, and looks for any off group still reached or still off.

As built in [E11i](../../todos/done/E11i-sanitiser-follow-ups.md), the follow-ups:

- **Patterns and glyph procedures** are edited in place as forms are. A Type 3 font without `/Resources` of its own draws with each page's, so a group its procedures name can't be decided and is listed.
- **Clipping text.** A form or glyph procedure keeps a text object that clips because of a rendering mode set before it. A mode a caller sets is seen only as a whole: once any content draws an XObject after a clipping `Tr`, text that sets no mode of its own stays in every form.
- **Replacement text** goes from the structure elements of a form that loses content, or whose drawing goes when nothing else draws it, from the marked content and elements around a drawing of a form that loses content, and from a named property list only the content that went names, in the page's copy of its resources. A list the file still holds, in resources a page tree node shares say, is listed (`alternate-text-kept`).
- **Outside references.** `StripActiveContent` also takes an output intent's `/DestOutputProfileRef` (§14.11.5) and an image's or form's `/OPI` (§14.11.7). A screen viewer fetches neither, but both name something elsewhere. `laminapdf reveal` lists the holders.
- **Metadata disguises.** A stream passes as another kind only with that kind's required keys. A font file (`/Subtype /OpenType`, a positive `/Length1`) and an embedded file need one key by definition, so one that holds a packet past what the sniff reads still passes.
- **Tests of §9.** The `sanitise` fuzz target; the sanitiser fixtures in the round-trip suite, where pdf.js also compares each output that loses nothing a viewer shows with its source; and `golden/forms/pdfa-form-sanitised.pdf`, which veraPDF validates.

### 2.4 Certificate-based security (G.12)

`SetEncryption` takes optional `recipients` (certificates and each one's permissions) and writes `/Adobe.PubSec` with `adbe.pkcs7.s5`, one CMS `EnvelopedData` per recipient group. It is gated by `experimental_pubsec` in `SaveOptions`, off in the UI unless the person turns on Experimental features. Reading needs a private key through E10i's key stores, so E11e depends on E10g and E10i and ships last. The algorithm limits per platform are in the E11e todo and stay there.

As built in [E11j](../../todos/done/E11j-off-page-annotations-and-shared-form-text.md), two rules the owner decided on 2026-12-03:

- **Annotations off the page** ([#923](https://github.com/laudebugs/laminapdf/issues/923)). An annotation whose `/Rect` lies wholly outside the `CropBox` of every page that lists it goes, as one in an off layer does. Widgets and unapplied redactions stay and are listed. A popup with a parent isn't judged by its own window, which viewers often put beside the page: it follows the parent. A `Text` note, and an annotation with `NoZoom` or `NoRotate`, is drawn upright from its upper-left corner (§12.5.3), a note at a size of the viewer's own; where that could reach the page at 100 %, it stays (`near-page-edge`), as does an annotation without an appearance whose points (`/QuadPoints`, say) reach it. A rectangle without area counts only past an edge, so `[0 0 0 0]` stays. `laminapdf-model`'s `Document::off_page_annotations` is the one predicate; the disclosure scan, and so `reveal`, counts with it.
- **Hidden text in shared forms** ([#927](https://github.com/laudebugs/laminapdf/issues/927)). The form is edited where it is, with no copy, and only when every place that draws it hides the text. Once the pages are done, if one of them lists hidden form text, every page is read again and each drawing judged by the same flags. A glyph goes when every drawing flags it low contrast, tiny or covered; one a drawing calls invisible, clipped or off the page counts as differing, as does a low-contrast one in a form composited under a blend. The whole form keeps its text when something else may draw it (any entry outside the `/XObject` resources that names it, such as an annotation appearance, a soft mask or a button icon; a tiling pattern, a glyph procedure or a template page that draws it; or a stream that draws by names no resources of its own resolve), or when a page can't be read. A line that loses only some glyphs must also be written the same for every text state it is drawn in, since the gap a glyph leaves depends on the size and spacing the form inherits. What stays is listed on the pages that hide it (`hidden-text-in-form`).

## 3. Conformance the edits must keep

- **PDF/A forbids encryption.** `SetEncryption` on a file that claims PDF/A is refused with `encryption-pdfa-conflict`; the dialog offers **Remove the PDF/A claim and protect** (`RemoveConformanceClaims` first). PDF/UA is unaffected as long as bit 10 stays set; E11b confirms that against veraPDF.
- **Order in a save.** Strip ops and redaction first, then the rewrite with encryption, then any signature on top (ADR 0007 §4). A signature on an encrypted file keeps `/Contents` unencrypted (E10 plan §3).
- **A rewrite keeps the file's protection.** Since E11b, a rewrite of an encrypted base (for example a sanitise) re-encrypts every object under the file key the open already derived, with the same `/Encrypt` dictionary, and needs no password again, and an incremental save encrypts what it appends. Only `SetEncryption` and `RemoveEncryption` change it. The planner adds `RewriteReason::EncryptedBase` only when the options remove the encryption, and `encrypted-base` is left to the spike-era test writers.
- **`/ID`.** The first element stays on every save, as E10 needs. R6 derives no key from `/ID` (only R2 to R4 do), so a rewrite that changes the encryption keeps the first element too; the second still follows the content, as for any save (decided in E11b).
- **Linearisation is dropped,** as for every rewrite.
- **Timestamps and long-term validation** on an encrypted file follow E10's rules, and E11 adds none.

## 4. Crate and package changes

| Where | Change | Todo |
| --- | --- | --- |
| `laminapdf-syntax` | `crypt::new_handler` (the R6 hash, `/U /UE /O /OE /Perms`), `crypt::encrypt` (AES-256, and AES-128 and RC4 to keep an older base's protection), the `Entropy` trait with `SeededEntropy`, the `/P` builder; `cbc` is not added, the hand-written chaining gains an encrypt direction. `laminapdf-cos` gains `Encryptor`, the object encryptor | E11b |
| `laminapdf-syntax` | `crypt::authenticate_owner` (the owner password only), file keys zeroised when dropped | E11c |
| `laminapdf-cos` | `may_change_security`, `may_copy_out`, `authenticate_owner` | E11c |
| `laminapdf-ops` | `SetEncryption`, `RemoveEncryption`, `Secret`, the `requires_rewrite` arms; the copy-out check on extract, split and merge | E11b, E11c |
| `laminapdf-save` | The planner keeps encryption on an encrypted base, writes it on `SetEncryption`, adds `Restriction::Permissions` for the advisory check, rewrites after a sanitise that found nothing, and skips the metadata stamp after `StripMetadata` (the post-sanitise scan runs in the op, §2.3) | E11b, E11c, E11d |
| `laminapdf-ops`, `laminapdf` | The strip ops, `Sanitise`, `SanitiseReport`, serde samples in `fixtures/ops/v1/` | E11d, E11h (`StripHiddenContent`) |
| `laminapdf`, `@laminapdf/sdk`, `laminapdf-wasm` | The ops, `encryption_info()`, the entropy hand-off, the report type | each todo for its own ops |
| `laminapdf-sign` (E10) | The CMS `EnvelopedData` writer and the `Decryptor` trait | E11e |
| `@laminapdf/ui` | The Protect dialog with its Certificates tab, the remove-protection dialog, the status-bar security item, the encryption inspector, the permission-based tool disabling | E11f, E11e |
| `@laminapdf/ui` | The Sanitise dialog and report panel | E11g |

`laminapdf-syntax` stays a core crate: no network, no clock, no filesystem, and `wasm32`-clean. The new crypto uses crates already in `Cargo.toml` (`aes`, `sha2`, `md-5`); ADR 0020 §7 forbids hand-written primitives, and the CBC chaining that exists already is a mode, not a cipher. If E11b finds the chaining better replaced by the `cbc` crate, it adds that crate with the licence and advisory checks and says so in its PR.

## 5. Saving and the save constraint

All eight new ops require a rewrite. On an unsigned file that is `RequiresRewrite` and nothing more. A signature turns it into a `Conflict`, because a rewrite changes the bytes the signature covers (ADR 0007 §3).

| Constraint | When | What Save does | What the user sees |
| --- | --- | --- | --- |
| `Free` or `RequiresRewrite`, unsigned, unencrypted | The usual case | One full rewrite, encrypted when `SetEncryption` is pending, with no earlier revision | "Encrypting… 62%" (G06); the status bar's security item after |
| Encrypted base, no encryption op | Any rewrite or incremental save | Incremental: new objects encrypted under the existing key. Rewrite: every object re-encrypted under it, same `/Encrypt` dictionary | Nothing, except a file opened without the owner password that forbids the change (below) |
| Encrypted base, `RemoveEncryption` | Authorised (§2.2) | Plaintext full rewrite, `/ID[0]` kept and `/ID[1]` from the new content | G06-remove-security's rewrite note |
| Encrypted base, `SetEncryption` | Change of passwords or limits | Full rewrite under the new handler | G06 pre-filled |
| `AppendOnly`: DocMDP P1, P2 or P3, a FieldMDP lock or `/Lock`, alike | Signed, certified or locked | A pending rewrite-requiring op makes it a `Conflict` | The danger strip naming each signature with **Save a protected copy…** (keeps the signed original) and **Remove signatures and protect** (G06, G07) |
| `Conflict` | Signatures plus these ops | Save is refused. The override invalidates the named signatures after a confirmation (ADR 0007 §3). **Save a copy** writes the new file and leaves the original | G06's and G07's signature notices |
| Usage rights (UR3) | Extended by Adobe Reader rights | A rewrite removes the rights signature, so it follows the signed case | The usage-rights banner, as in E9 |
| Permissions forbid the change | The file opened with a user password whose `/P` forbids the edit | The ops apply; Save writes. The permission bits are advisory (§10, item 2); the interface disables the tools with the reason, and opening with the owner password lifts them | A reason on each disabled tool: "This file's permissions don't allow adding comments. Open it with the permissions password to change that." |

One rule the planner needs from this round: a `SetEncryption` whose `permissions` forbid an action does not stop later ops. It records `Restriction::Permissions` so the UI can warn that the saved file restricts what the next person may do, and it never blocks the person who just set it.

## 6. Differences between the shells

The shells behave the same. Keys and passwords never leave the device, and E11 adds no server feature.

| Area | Flag | Web | Desktop |
| --- | --- | --- | --- |
| Entropy | none: the host passes 32 bytes (`entropySeed`) | `crypto.getRandomValues` in the worker, drawn on every save by the SDK | `getrandom` |
| Passwords | none | Held in the worker only, zeroised after the save; not in the recovery copy, crash report or log | The same, in the engine process |
| Recipient certificates | `certificateStore` (new, E11e) | Imported `.cer` and `.p7b` files only | Also the Keychain, Windows certificate store and NSS (G06) |
| Private keys for opening | `signingKeys` (E10) | WebCrypto non-extractable keys and an opt-in PKCS#12 | The OS key stores and PKCS#11 |
| Phone | none: breakpoints | Protect and Remove become large-detent sheets; the Certificates tab is not offered | Not applicable |

The web reader's network indicator never counts a request for E11, because none is made.

As built in E11f: the web reader's worker and the desktop engine keep an encrypted document's passwords while it is open (its open password and those a protect sets; the web reader's worker also a permissions password given since, so a copy it opens later has the same rights, [E11k](../../todos/done/E11k-encryption-follow-ups.md)), to draw its edits and open the copies it reads from; the page and the webview keep none, so a protect's step isn't made again after a restart (the web reader then loses the edits; the desktop marks the document diverged). The desktop engine keeps the op logs of the protects made since the last save (zeroized when dropped), so undo makes an earlier protect again and redo makes an undone one again. JavaScript strings can't be wiped: a password typed in a dialog is read from its field (uncontrolled, never in React's state) for one call and no reference is kept, and the fields are emptied when the dialog closes. On the desktop the engine keeps a protect's op log in a wiped buffer and reads it through a small struct that takes a password straight into a wiped `Password` and skips the rest, never into a plain string (a password with escapes in its JSON passes through serde_json's scratch buffer first, which isn't wiped), and refuses a log it can't read that way (`invalid-op-log`) before anything applies; but the strings that carry a password over IPC aren't wiped (the webview's call, Tauri's serialisation, and the `String` an `EditCall::Apply` log arrives in, which predates E11f), so a crash dump taken while one is in memory may hold it. The engine keeps at most 64 changes of protection between saves (`limit-exceeded` past that), and both sides refuse a protect mixed with other ops (`invalid-op`): a change of protection is a step of its own. The limits are enforced in the editor, not only in its interface: the worker and the engine refuse an op the file's permissions forbid (`edit-forbidden`, table in `fixtures/security/op-permissions.json`, where a sign into a new field needs bits 4 and 6, not 9, and `removeXfa` needs bit 4) until the permissions password is given, which Enter the permissions password… takes without changing the file. A restarted web worker replays the edits under the limits of the file as reopened, so edits the permissions password allowed are reported lost, as on the desktop. Copying pages out of a file whose limits forbid it asks for its permissions password in the web reader; the desktop's half is [#946](https://github.com/laudebugs/laminapdf/issues/946).

## 7. Todos

Each todo is one reviewable pull request under about 1,500 changed lines, on the [todo template](../../todos/TEMPLATE.md). E11b and E11d each held a dialog and a core change that together would overflow, so this plan moves the dialogs into new E11f and E11g and confirms E11c and E11e as they stand.

| Todo | Scope | Depends on | Size |
| --- | --- | --- | --- |
| [E11b](../../todos/done/E11b-encrypt-on-write.md) | `crypt::encrypt`, `Entropy`, `SetEncryption` (no recipients), the planner's keep-encryption rule, `encryption_info()`, the PDFex checks, the permission-based disabling in Comment mode, the SDK surface. The Protect dialog and inspector panel move to E11f | B2b, E11a | L |
| [E11c](../../todos/done/E11c-remove-security.md) | `RemoveEncryption`, the authorisation check, the SDK surface. The remove-protection and change flows moved to E11f (decided by the owner, [#899](https://github.com/laudebugs/laminapdf/issues/899); E11c stays done), whose status-bar security item they share | E11b | L (estimated S; about 2,700 changed lines with both review rounds) |
| [E11d](../../todos/done/E11d-sanitiser.md) | Four strip ops (`StripHiddenContent` split into E11h), `Sanitise`, `SanitiseReport`, the post-removal scan, the SDK surface. The dialog and panel move to E11g. **New dependency on E11b**, so a sanitise of an encrypted file re-encrypts instead of refusing | E3f, E5b, E7c, E11a, E11b, T2c | L |
| [E11e](../../todos/ready/E11e-public-key-security.md) | Public-key read and the flagged write, the `Decryptor` trait, the Certificates tab | E10g, E10i, E11b, E11f | M |
| [E11f](../../todos/done/E11f-protect-dialog-and-inspector.md) (new) | The Protect dialog (Password tab), its signed-file notice and **Save a protected copy…**, the remove-protection dialog and **Change passwords or limits…** (from E11c, decided by the owner, [#899](https://github.com/laudebugs/laminapdf/issues/899); E11c stays done), lifting the reader's block on editing encrypted files, the status-bar security item, the encryption inspector panel, the document-open password flow's copy, e2e on web and desktop | E11b, E11c | XL |
| [E11g](../../todos/done/E11g-sanitise-dialog-and-report.md) (new) | The Sanitise dialog with presets and counts, the report panel, Export report and Copy as text, e2e on web and desktop; needs a preview API for the counts ([#911](https://github.com/laudebugs/laminapdf/issues/911)) | E11d, E11h | M |
| [E11h](../../todos/done/E11h-strip-hidden-content.md) (split from E11d) | `StripHiddenContent` and the `hidden-content` category of `Sanitise` | E11d, E7c | L |
| [E11k](../../todos/done/E11k-encryption-follow-ups.md) (new) | Follow-ups of E11c and E11f: a page placed from an authorised source, and the viewer's summary and form data import of a file that needs a password | E11c, E11f, E5i | S |

E11c's design has the remove dialog and E11f's has the protect one, and both end up in the same `security/` folder of `@laminapdf/ui`. E11c shipped the core and SDK half only, since the reader can't edit an encrypted file until E11f lifts that block, so E11f builds both dialogs (decided by the owner, [#899](https://github.com/laudebugs/laminapdf/issues/899); E11c stays done). The order that matters is E11b first, then E11c, E11d and E11f in parallel, then E11g, then E11e last because it waits on E10.

**Watch items.** Two checks for the E11b and E11d authors: E11b's size depends on how much of the permission-based tool disabling is already in E4f's session block (if it only needs a bit table, it stays), and E11d's `StripHiddenContent` is the riskiest op because it edits content streams (if it grows past the PR's budget, it splits out as E11h and the other four strip ops ship without it). E11d took that split.

## 8. Fixtures

Lamina PDF's own scripts write every new fixture, licensed like the rest (`MIT OR Apache-2.0`), with provenance in `fixtures/README.md`.

- **Encrypted outputs** (`fixtures/encrypted/written/`, E11b): files the writer produces, kept as goldens with the `Entropy` test source so the bytes are stable: `r6-user.pdf`, `r6-owner-permissions.pdf` (each control of §2.1), `r6-no-metadata-encryption.pdf`. A signed one (`r6-signed.pdf`) waits for E10d, which writes the first signature. The existing qpdf-made files in `fixtures/encrypted/` stay the reader's inputs.
- **Sentinel plaintext:** every source page carries the string `LAMINA-SENTINEL-7f3a` in its content, an annotation, a form value, the Info dictionary and an attachment, so the leak scan has something to find.
- **Hidden-everything** (`fixtures/sanitise/hidden-everything.pdf`, E11d): metadata (Info, XMP, `/PieceInfo`, a thumbnail), a comment thread, an attachment and an `/AF` entry, a document script, an `/OpenAction` script, a Launch action, a dynamic XFA packet, an off OCG with content, off-page content, and three revisions. One category per file beside it (`only-metadata.pdf`, `only-scripts.pdf`, and so on), each with an `.expected.json` listing the object numbers `reveal` finds.

  As built in E11d: `hidden-everything.pdf` has a static XFA part (`xfa-dynamic.pdf` holds the dynamic one) and an off layer with text, but no off-page content; E11d keeps the layer and reports `hidden-content-kept`, so E11d's hidden-content acceptance carries that exception: `reveal --fail-on hidden-content` still finds the layer on `hidden-everything.pdf` until E11h clears it. E11h added off-page content, hidden text, an off layer with an image and a form drawn on two pages with an off-layer run (`only-hidden.pdf`, also folded into `hidden-everything.pdf`), and checks the category: after `Sanitise(all)`, `reveal` finds only the invisible OCR text the sanitise keeps. The §9 fuzz, pdf.js and veraPDF tests are deferred ([#912](https://github.com/laudebugs/laminapdf/issues/912)).
- **`sanitise-clean.pdf`:** nothing hidden, for the "Nothing hidden to remove" state.
- **Signed and encrypted:** the existing `fixtures/signed/signed-encrypted.pdf`, plus `certified-p1.pdf` for the conflict paths.
- **Public-key files** (`fixtures/encrypted/pubsec/`, E11e): written by pyHanko's public-key handler with the test keys E10d adds under `fixtures/signed/keys/`, one for RSA PKCS#1 v1.5, one RSA-OAEP, one ECDH.

## 9. Tests

Each op gets the tests its todo lists ([ADR 0018](../../decisions/0018-test-strategy.md)). "Round-trip" for encryption means qpdf (`--check` and `--show-encryption`), pypdf, pdf.js and PDFium open the saved file with the right password and show the same text and page count as the source, and each refuses the wrong one.

| Op or function | Unit | Golden | Round-trip | Differential | Fuzz | e2e |
| --- | --- | --- | --- | --- | --- | --- |
| `SetEncryption` (E11b) | each `/P` mapping and bit 10, `/Perms` check, `Secret` redaction, the empty-owner rule, the PDFex refusal | `written/*.pdf` with a fixed entropy seed | the four readers above; a leak scan finds no sentinel | qpdf and pypdf decrypt to the same plaintext as lamina's reader | the `/Encrypt` dictionary parser with R6 variants, and `ops_json` | Playwright: protect, save, reopen with each password |
| Keep encryption (E11b) | an incremental save under the existing key, a rewrite under it | a re-saved `r6-user.pdf` | qpdf `--check`, the same text | — | `save_roundtrip` | — |
| `encryption_info` (E11b) | each handler and cipher in `fixtures/encrypted/`, no key bytes in the output | JSON per fixture | — | against `qpdf --show-encryption` | — | the inspector shows the facts |
| `RemoveEncryption` (E11c) | owner, full-rights user, restricted user, wrong password; extract, split and merge from a restricted file | the output has no `/Encrypt` | PDFium and pdf.js open it with no password | — | — | E11f: Playwright: remove, with and without the permissions password |
| Strip ops, one per category: `StripMetadata`, `StripAnnotations`, `StripAttachments`, `StripActiveContent` (E11d), `StripHiddenContent` (E11h) | each on its single-category file and on `hidden-everything.pdf` | the report JSON per file | `reveal` on the output lists nothing in the removed categories; text extraction before and after is equal where the page isn't hidden; qpdf `--check`, pdf.js and PDFium open it | pdf.js renders each page like the source, apart from the hidden layer | `ops_json`; the sanitiser on mutated `hidden-everything.pdf` (no panic, no leaked removed object) | E11g covers the dialog; the ops have no screen of their own |
| `Sanitise` (E11d) | the preset; idempotent (a second run reports nothing); XFA removal keeps the AcroForm fields | `SanitiseReport` | the scan inside the op fails on a deliberately broken strip | — | — | — |
| Sign over these (E11b, E11d) | the `Conflict` row of §5 for each of the eight ops at P1, P2 and P3 | — | the override invalidates the signature; **Save a copy** keeps the original's | — | — | — |
| Interface (E11f, E11g) | Vitest for the dialogs, counts, the permission reasons and the report panel | — | — | — | — | Playwright and WebdriverIO: protect, sanitise, open the report; axe on each screen |
| Public key (E11e) | each recipient algorithm per platform | one `pubsec` file per algorithm | pyHanko and lamina read each other's files | — | CMS `EnvelopedData` parser | WebdriverIO: a temporary Keychain, SoftHSM2 |

Across every op:

- apply then undo leaves the overlay empty and the next save byte-identical (ADR 0006 §3), except that `SetEncryption` and `RemoveEncryption` are barriers;
- the same state and the same entropy seed save to the same bytes on native and `wasm32`;
- a password never appears in an error message, a toast, a log line, a crash report or a serialised op, and a test greps each for the fixture passwords;
- veraPDF still reports nothing new on a sanitised `pdfa-form.pdf`, except that `StripMetadata` removes the claim and says so.

New fuzz targets add `fixtures/regressions/<target>` folders that join `laminapdf-model`'s regression guard list.

## 10. Decisions on the open questions

1. **Do we ever write R4 or AES-128?** No. E11 writes AES-256 R6 only, with no legacy opt-in in the UI or the SDK. The fixtures show qpdf and pypdf reading R6; E11b's round-trip test shows pdf.js and PDFium do too, and the plan rests on that test rather than on a claim about older readers. R4 derives its key with MD5 and ISO 32000-2 deprecates it, so a legacy writer would add a weaker mode and a test matrix. [04 §13](../../research/pdf/04-interactive-security.md#13-implications-for-laminas-design) allowed an explicit opt-in, and this plan declines it. **Decision for the owner if a user needs R4:** a later todo adds an SDK-only option.
2. **Honour `/P` by default?** Yes, in the interface only. The editor disables the tools the permission bits forbid and names the reason, and opening the file with the permissions password (the owner password) lifts it. The core library does not enforce `/P`: an SDK that refused to edit would be a lock the standard says it isn't, and anyone with the user password can already read and copy. The doc and the dialog say these limits are advisory, as G06 does.
3. **Who may remove security?** The check of §2.2, made in the core. The user password counts only when it grants every permission.
4. **Where do passwords live?** In the worker, as `Secret`s, never in an op log that persists (§2.1).
5. **Do rewrites keep protection?** Yes (§3), so sanitising an encrypted file does not silently strip its encryption.
6. **The plan's location:** `docs/plans/editor/`, as E1 to E10 use.
7. **A sanitiser that fails its own scan.** The op fails with `sanitise-incomplete` and rolls back, so nothing reaches a save (§2.3, as built in E11d). A user who is told "15 items removed" has to be right.
8. **Public-key writing.** Behind `experimental_pubsec` until the owner decides, after E11e, whether it ships on. **Decision for the owner, after E11e.**
