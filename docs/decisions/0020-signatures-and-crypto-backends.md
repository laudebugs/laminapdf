# 0020 — Signatures, crypto backends and key storage per platform

- Status: Accepted (owner sign-off 2026-11-25, including §5 revocation and §11 QES)
- Date: 2026-11-25

## Context

[ADR 0007](0007-save-planner.md) fixed how a signed document is saved: signing is two-phase, runs after any rewrite, and every later save appends. It left open who builds the signature, which algorithms and PAdES levels lamina writes, where private keys live on each platform, and how lamina decides whether a signed file is still trustworthy. Round E10 ([full-editor §E10](../plans/full-editor.md#e10-signatures)) needs those answers before any code.

Three facts shape the answer. First, a signature is a CMS `SignedData` over the file's `/ByteRange`, and PAdES (ETSI EN 319 142-1) adds attributes, timestamps and a Document Security Store on top ([research ch. 04 §8](../research/pdf/04-interactive-security.md#8-digital-signatures-128)). Second, the file's bytes never leave the user's machine ([ADR 0011](0011-cloudflare-topology-and-privacy.md)), yet timestamp authorities (TSAs) and revocation servers sit on the network, and most of them send no CORS headers. Third, validation is the harder half: the published attacks (universal signature forgery, incremental saving, signature wrapping, shadow and certification attacks) all pass a validator that checks only the CMS ([ch. 04 §8.8](../research/pdf/04-interactive-security.md#88-attacks-on-signatures-ruhr-universität-bochum-pdf-insecurity-research)).

We surveyed three implementations. pyHanko (Python, MIT) gives the model for the signer interface, placeholder sizing, DSS writing and the revision-diff validator (`DiffPolicy`). Apache PDFBox (Java) signs through a callback that receives the byte stream, which fits two-phase external signing but leaves validation to other libraries. The EU DSS library (Java, LGPL) is the reference validator for ETSI EN 319 102-1, and we use it as an oracle for results, never as a dependency. None is usable from Rust or WebAssembly, so lamina builds its own on RustCrypto and borrows the structure of pyHanko.

## Decision

lamina builds and validates signatures in one core crate on RustCrypto. Private keys stay in OS stores, cards and WebCrypto, and every network fetch stays at the edge.

### 1. One new core crate, `laminapdf-sign`, and edge adapters

`laminapdf-sign` is a **core** crate (bytes in, bytes out; no network, no clock, no filesystem, no OS keystore; builds for `wasm32`). It owns:

- **Build**: the signature dictionary and widget, the `/Contents` placeholder, `/ByteRange`, the digest, and the CMS `SignedData` (CAdES attributes).
- **Validate**: structural checks, CMS verification, chain building against supplied anchors, the revision diff, and the result model of §8.
- **Time and revocation encoding**: building an RFC 3161 `TimeStampReq`, parsing and verifying a `TimeStampResp`, parsing OCSP and CRL responses, and writing the DSS and document timestamps. Fetching is never here.

It depends on `laminapdf-cos`, `-model` and `-save`; the façade re-exports it behind a `sign` feature. Everything that touches the world sits in edge code: key stores and PKCS#11 in `laminapdf-desktop-os`, WebCrypto and file-based PKCS#12 in `@laminapdf/sdk`, and HTTP for TSAs, OCSP and CRLs in the edge that hosts the call (desktop engine, the web app's fetch, the CLI). [E10i](../todos/ready/E10i-platform-signers.md) places each adapter exactly.

### 2. Formats and levels

- **Default output:** `/SubFilter /ETSI.CAdES.detached`, SHA-256, signing-certificate-v2 and message-digest attributes, `/M` as the claimed time. That combination is PAdES **B-B**.
- **B-T** when a TSA is configured: an RFC 3161 token on the signature value as an unsigned attribute. A **document timestamp** (`/Type /DocTimeStamp`, `ETSI.RFC3161`) is a separate operation.
- **B-LT and B-LTA** (the DSS and a covering document timestamp) are not built in E10. The DSS writer and the OCSP and CRL parsers land with the validator (E10g) because validation needs them; the signing flow for B-LT follows as its own todo when the owner asks for it. The data model reserves the fields so no format change is needed.
- `adbe.pkcs7.detached` is read, validated and, on request, written, for viewers that lack PAdES support. `adbe.x509.rsa_sha1` and `adbe.pkcs7.sha1` are read and reported as deprecated; lamina never writes them.
- **Algorithms:** digests SHA-256 (default), SHA-384, SHA-512; SHA-1 is validated only, and reported as weak. Signatures: RSA PKCS#1 v1.5 and RSA-PSS, ECDSA P-256 and P-384, and Ed25519 (ISO/TS 32002). The validator accepts the same set, plus SHA-1, and reports anything else as `unsupported algorithm`, never as valid.

### 3. Signing is two-phase; `Signer` wraps it for local keys

```rust
pub trait Signer {
    fn certificates(&self) -> &[Certificate];          // signer first, then the chain it holds
    fn algorithm(&self) -> SignatureAlgorithm;
    /// Signs `to_be_signed`, the DER of the signed attributes. Local keys answer at once; others may take a user prompt.
    fn sign(&self, to_be_signed: &[u8]) -> Result<Vec<u8>, SignError>;
}
```

The planner's two-phase flow ([ADR 0007 §4](0007-save-planner.md#4-canonical-order)) is the primary API, so a signer that cannot answer in one call still works:

1. `prepare(doc, params) -> PreparedSignature` assembles the revision in memory, computes the digest over the base and that revision, and returns the DER to be signed.
2. An external signer (a smart card, WebCrypto, a server) turns that DER into a signature value.
3. `finish(prepared, signature, timestamp_token?) -> Revision` builds the CMS, injects it into `/Contents` and returns the bytes to append.

`Signer` is the synchronous convenience over those steps (local keys, PKCS#12, test keys). Async signers (WebCrypto, OS keychains, PKCS#11 with a PIN dialog, remote services) call the three steps themselves in the edge, where an executor exists. Only the signed attributes and a hash cross a boundary, and the document never does. That keeps external and remote signing (`F.11`, signing workflows through external services) possible without a new design.

### 4. Placeholder sizing

`/Contents` is a fixed-length hex string, so the CMS must fit. `prepare` sizes it from what it knows (the certificate chain the signer holds, the algorithm, the attributes, and 6 KiB for a timestamp token when a TSA is set), rounds up to 1 KiB, and `finish` fails with `SignError::PlaceholderTooSmall { needed }` rather than truncating. The timestamp token's size is known only at `finish`. Because `prepare` has not written anything yet, the caller retries with the reported size and pays one more digest, not a second save. Unused bytes are zero-padded; the validator reads the CMS by its own DER length, so padding never counts.

### 5. TSA proxy and revocation fetching

Core builds the request (SHA-256 or stronger hash, nonce, `certReq` true) and checks the response: its status, that the imprint equals our hash, the nonce, the TSA certificate's `id-kp-timeStamping` extended key usage, and the signature. The **transport** is the edge's job.

Browsers cannot call most TSAs (no CORS), so the web reader reaches them through an optional **TSA proxy Worker**. Its contract:

- `POST /tsa` with `{ "tsa": "<allow-listed id>", "request": "<base64 DER TimeStampReq>" }`. The request holds a hash and a nonce, so the Worker never sees a document.
- It forwards the DER to the TSA's URL, found in a static allow-list inside the Worker (no URL from the client), and returns the DER response unchanged with `content-type: application/timestamp-reply`.
- It logs nothing from the body: no hash, no nonce, no TSA response. Logs hold the allow-list id, the status code and the latency, in line with ADR 0011's rule that no request carries document content.
- Limits: request bodies over 4 KiB are refused; each client gets a rate limit, which [E10e](../todos/ready/E10e-timestamps-and-tsa-proxy.md) sets and records; TSAs on the list must publish their policy and terms, and the list ships in the repository so a change is a reviewed PR.
- The desktop app and the CLI call the TSA directly and never use the Worker.

Revocation material (OCSP, CRL, issuer certificates found through AIA) is fetched at the edge: a direct call on desktop and the CLI, and a second Worker route on the web.

The web route (`/revocation`) cannot use an allow-list, because the URLs come from each certificate and no list of certificate authorities stays complete. The route takes only URLs read from a certificate in the file, and applies the SSRF defences ADR 0011 requires: `http` and `https` only, no private or link-local addresses, no redirects off the original host, and limits on body size and time. It has the same rate limit as the TSA route.

The web reader does not fetch revocation by default, because every fetch tells a third party which certificate the user checked. A "Check revocation" button on each signature makes the fetch on request, and the result reads "revocation not checked" until then. Revocation data already inside the file (B-LT) is always used. Desktop and CLI fetch by default.

### 6. Key storage per platform

| Platform | Keys | Notes |
| --- | --- | --- |
| Desktop (macOS) | Keychain through Security.framework, including Secure Enclave keys (ECDSA P-256) | The OS prompts; lamina never sees the private key |
| Desktop (Windows) | Certificate store and CNG, including smart cards through the OS | The OS prompts; lamina never sees the private key |
| Desktop (Linux) | PKCS#11 modules (smart cards, HSMs, tokens) that the user points at; PKCS#12 files | No single OS store, so PKCS#11 is the path |
| Desktop (all) | PKCS#11 as a second route; PKCS#12 import for a one-off file | PIN entry happens in lamina's UI, held in memory for the call |
| Web | WebCrypto non-extractable keys the user generates (kept in IndexedDB, under the browser profile owner's control); PKCS#12 imported in the page and used from memory for that session | A self-signed or imported certificate; no OS store exists |
| External | Any service or device that answers the prepare step of §3 | `F.11`, signing through external services |

PKCS#12 parsing uses RustCrypto's `pkcs12` and `pkcs8` crates and supports modern PBES2 only; the legacy RC2 and 3DES containers are refused with a message that says how to re-export. A private key never goes into a log, an error, a crash report ([ADR 0026](0026-error-and-diagnostic-contract.md)) or telemetry, and `Zeroize` wraps every in-memory copy.

### 7. Crypto crates

lamina writes no primitives. The core uses the RustCrypto family, each `MIT OR Apache-2.0` (or `Apache-2.0 OR MIT`) except `ed25519-dalek` (`BSD-3-Clause`, on `deny.toml`'s allow list): `sha2`, `rsa`, `p256`, `p384`, `ecdsa`, `ed25519-dalek`, `x509-cert`, `der`, `cms`, `pkcs8`, `pkcs12`, `spki`, `const-oid`. WebCrypto serves only the browser edge, for keys it holds. Two caveats are recorded here and checked again in [E10d](../todos/done/E10d-pades-signing-core.md) with `cargo deny` before the first line of use:

- `rsa` carries RUSTSEC-2023-0071 (the Marvin timing side channel on private-key operations). The attack needs an observer who can time many private-key operations. A signing app on the user's own machine gives no such observer, so lamina allows RSA signing from a PKCS#12 key held in memory. RSA keys in OS stores and cards never enter lamina's memory. Keys the web reader generates use ECDSA. [E10d](../todos/done/E10d-pades-signing-core.md) adds the advisory to `deny.toml` with a reason and a review date, and drops it when upstream fixes the crate.
- The RustCrypto crates have no joint audit; the `dalek` curves had one (Quarkslab, 2019). We accept this because they are the maintained, licence-compatible, `no_std`-capable option. The alternatives cost more: `ring` and `aws-lc-rs` have no CMS, and OpenSSL is a C dependency that breaks ADR 0001's portability rules.

### 8. Validation result model

`validate` never returns a boolean. Each signature gets:

```rust
pub struct SignatureReport {
    pub field: LaminaPdfId,
    pub kind: SignatureKind,            // Approval | Certification | DocTimestamp | UsageRights
    pub integrity: Integrity,           // Intact | Broken | Malformed(reason)
    pub cryptography: Verdict,          // the CMS verifies, and with which algorithms
    pub trust: Trust,                   // Trusted(anchor source) | Untrusted | Unknown | Expired | Revoked | NotChecked
    pub coverage: Coverage,             // WholeFile | EarlierRevision { uncovered_bytes }
    pub modifications: ModificationLevel, // NotChecked | None | PermittedLtv | FormFill | Annotations | Other(findings)
    pub time: SigningTime,              // trusted (token) or claimed (/M)
    pub signer: SignerInfo,             // subject, issuer, serial, key usage, chain
}
```

`validate` fails hard on each item of the checklist in [ch. 04 §8.8](../research/pdf/04-interactive-security.md#88-attacks-on-signatures-ruhr-universität-bochum-pdf-insecurity-research) and never skips one: a missing, empty or non-hex `/Contents`, a `/ByteRange` that is not `[0 b c d]` with `b` the exact offset of this signature's `<`, a gap that is exactly the hex string, and `c+d` at a genuine revision end. The revision diff classifies every object that changed after the signed revision. It permits changes to the DSS, document timestamps, new signatures, and the values of unlocked fields with their appearances, all within DocMDP and FieldMDP. Everything else is `Other`, including any redefined object reachable from rendering. Validation never runs JavaScript or optional-content actions. [E10h](../todos/done/E10h-revision-diff-and-attacks.md) ships a regression corpus of the published attack files.

### 9. Trust stores

Trust is a list of anchors from named **sources**, and every `Trusted` result names its source, so a user can see why.

- **Desktop:** the operating system's store, read at the edge and passed in, plus the EU Trusted Lists (EUTL) snapshot lamina bundles, plus anchors the user adds.
- **Web and CLI without a store:** the EUTL snapshot lamina bundles at release (refreshed by a task; E10g measures its size), plus anchors the user adds.
- **Not bundled:** the Adobe Approved Trust List (AATL). Its use requires an agreement with Adobe, and we do not redistribute it. A user who has the list can import it. `Trusted` therefore means "a source lamina names vouches for this chain"; lamina does not claim Acrobat's green tick.
- **Self-signed and imported certificates** validate as `Intact` and cryptographically valid with trust `Untrusted`, shown as such.

### 10. Where the pieces meet the save planner

Signing makes the document `AppendOnly` ([ADR 0007](0007-save-planner.md)). The signature field is created or reused by the form-authoring ops (E9) and filled by `prepare`/`finish`; certification (DocMDP `/P`) and field locking (FieldMDP, `/Lock`) are set in the same revision and enforced by the planner's `violations` afterwards. Signing runs after any pending rewrite in the same save, and never before one.

### 11. Qualified signatures (eIDAS QES)

lamina does not claim to produce qualified electronic signatures. A QES needs a qualified signature creation device, which means a certificate and key held by a Qualified Trust Service Provider. The owner decided on 2026-11-25: lamina builds the PAdES container and takes the provider's signature through the external signer of §3 (option A), and a desktop user with an eID card or QSCD token signs through PKCS#11 (option B, E10i). Separately, the validator may label a signature "qualified" from the bundled EU trusted list. lamina plans no remote-signing client and no named provider partnership; a user who wants one starts a new decision. [full-editor §9 Q5](../plans/full-editor.md#9-open-questions) records the answer.

## Consequences

- Signing and validation build for the browser, the desktop and the CLI from one core.
- A key that cannot leave a card or a Secure Enclave still signs, because the digest and the CMS are built apart from the key.
- lamina carries a crate (`laminapdf-sign`) and an edge surface that need security review, a fuzz target for the CMS and signature-dictionary parsers (added in E10g), and a bundled trust list that someone must refresh each release.
- A TSA proxy Worker is one more deployed surface. It holds no state, no secrets and no document bytes, and the web reader works without it, only without a trusted timestamp.
- `rsa`'s timing advisory limits where RSA keys can be used until the upstream fix.
- Validation can say "this signature is intact, but the file changed afterwards", with the changes classified. Acrobat and pyHanko do this; most viewers do not.

## Alternatives considered

- **Port pyHanko or call it through a sidecar.** Python in a sidecar breaks the browser and the single-binary desktop, and a port would carry its asn1crypto assumptions. We reuse its structure instead.
- **OpenSSL or a platform CMS API (CryptoAPI, Security.framework) for CMS.** Those are C or OS-specific, unavailable in WebAssembly, and would give three behaviours. Only key operations are delegated to the OS, never the CMS.
- **`ring` or `aws-lc-rs` for primitives.** Fast and audited, but no CMS, X.509 chain building or PKCS#12, so they would sit beside RustCrypto and add a second family without removing the first.
- **Sign everything with WebCrypto on the web and the OS on desktop, no Rust crypto.** This leaves validation without a portable implementation, and validation is where lamina differs from other viewers.
- **Send the document to a hosted signing service.** This breaks ADR 0011's privacy promise. The external signer of §3 sends only a hash to a service the user chooses, on their own responsibility.
- **Bundle the AATL.** Not redistributable, as §9 explains.

## Amendments

**Amendment (2026-11-30, [E10d](../todos/done/E10d-pades-signing-core.md)): decided by the owner ([#885](https://github.com/laudebugs/laminapdf/issues/885)).** The first signing code made three choices, which the owner confirmed: the DER writer below, signing in every module, and the stricter class for a visible new field.

The CMS `SignedData` is written with the crate's own DER writer and read back with a bounded reader (`laminapdf-sign/src/asn1.rs`), not with `cms`, `x509-cert` and `der`. A detached signature by one signer is a fixed shape of about twenty elements. The `cms` crate's stable line is built on `der` 0.7 and `x509-cert` 0.2, and its `der` 0.8 line is a release candidate.

Linking them would put certificate parsing in every WebAssembly module, for a signer's issuer, serial number and key algorithm. The reader takes no indefinite lengths and no recursion, and a fuzz target covers it. E10g, which needs whole certificates, chooses `x509-cert` 0.3 then.

The software signer is the feature `software-signer`, off in the WebAssembly modules. It uses `p256`, `p384` and `signature` (RustCrypto, `MIT OR Apache-2.0`) and reads ECDSA keys from PKCS#8. It has no RSA key yet, so `rsa` is not a dependency and RUSTSEC-2023-0071 is not in `deny.toml`. An RSA certificate signs through the two-phase API, though no test signs with an RSA key yet. E10i adds RSA with the advisory entry, its reason and review date.

The `Sign` op and the signature dictionary with its placeholders live in `laminapdf-ops`, not `laminapdf-sign`: that crate sits above `laminapdf-save`, which sits above ops, and the dictionary must be written into the overlay. `laminapdf-sign` holds the digest, the CMS and the flow.

**Amendment (2026-11-30, [E10g](../todos/done/E10g-signature-validation.md)): validation. Decided by the owner ([#889](https://github.com/laudebugs/laminapdf/issues/889)).** The code ships three choices, which the owner confirmed, like those of [#885](https://github.com/laudebugs/laminapdf/issues/885).

**Browser verification by record and replay.** Checking a signature value is the one public-key operation validation makes, so it is a trait the caller supplies (`SignatureVerifier`). Digests, DER and CMS reading, chain building, structure rules and time stay in `laminapdf-sign`. Native callers use `SoftwareVerifier` (feature `software-verifier`, off by default: `p256`, `p384`, `rsa` 0.10, `ed25519-dalek`). The WebAssembly modules carry none of it.

WebCrypto answers asynchronously and a WebAssembly call cannot wait. So `signatureChecks` lists every distinct check, the page verifies them (`verifySignatureChecks`), and `validateSignatures` runs again with the answers. The checks asked depend on the file and the options only, never on an answer. Each answer carries the fingerprint of its check, and a list that is not exactly the one asked is refused, never matched by position.

The answers are the caller's own word, from its own trust domain: a page that lies about them can make any signature valid. A check the page could not make is "unsupported", never "valid". Ed25519 is left unchecked in the browser, since WebCrypto is not strict, and RSA-PSS is reported unsupported until a signed file tests it.

**Hand-written readers.** The DER reader of `asn1.rs` grew the X.509, CMS, timestamp token, OCSP and CRL readers validation needs, bounded as before, instead of `x509-cert` as the E10d amendment foresaw. Validation needs a dozen fields of a certificate, and `signature_parse` fuzzes the readers. `sha1`, for the weak digest §2 says the validator reads, is a plain dependency and links into the WebAssembly modules (a few KB).

**Placement.** Validation ships in the extract and text modules only, like the other reading calls. Revocation data is the caller's, fetched at the edge, or the file's `/DSS`, and counts only when its signature verifies. The DSS writer, a revocation fetcher and the trusted-list snapshot are not part of this change. `Platform` gains `trustStore` (ADR 0010): whether the operating system's certificate store can be read. It is `false` on the web and, for now, on the desktop.

**Amendment (2026-11-30, [E10h](../todos/done/E10h-revision-diff-and-attacks.md)): the revision classifier. Decided by the owner ([#894](https://github.com/laudebugs/laminapdf/issues/894), [#895](https://github.com/laudebugs/laminapdf/issues/895)).** `ModificationLevel` is now `NotChecked | None | PermittedLtv | FormFill | Annotations | Other(findings)`, and each finding names an object, a reason, a class and, for a published attack, its family. Two choices were the owner's. A changed `/Info`, XMP stream, catalog `/Version` or `/Metadata` is permitted, as `PermittedLtv` with reason `metadataChanged` ([#894](https://github.com/laudebugs/laminapdf/issues/894)), built in E10l (amendment below). The render comparison for appearance swaps a level allows is built in E10j and E14b, as an SDK helper ([#895](https://github.com/laudebugs/laminapdf/issues/895)).

**How it decides.** The signed bytes (the prefix a signature's `/ByteRange` ends at) and the file are read as two documents and walked from their trailers. Each object is reached in a context: the catalog, `/DSS`, a form field, a page, an annotation list, an appearance, a `/Parent` or `/P` ancestor, or anything else. A context names the keys that may change and what that change is; an object reached in several is judged in each and the worst verdict stands, so an appearance stream that a page's content also uses may not change.

Both documents are walked, so freed content and objects a signed object pointed at that now exist are both found. The one excuse is for pages: a page in both revisions is judged as a page wherever else it is reached (destinations and outlines name pages). A content object shaped like an annotation or a field is judged as content too. A `/Parent` is excused only as its child's role says; an orphan one may not change. A field lock covers the fields below a name it lists, so a lock on `a.b` holds a change to `a`.

The classifier fails closed. A repaired file, a section chain that skips the signed revision, an object body its revision's section does not list (the one a rebuilding viewer takes as the last), a file over the work limit and anything unreadable are `Other`, an earlier revision that cannot be read as the file it was (an incremental trailer with no `/Root`) too. Work is counted as it is done (objects, entries, bytes, prefixes read; never time), with a limit for the file and one for each signature, so a file costs the same everywhere and the verifier's checks never depend on it. Each earlier revision is read once (the first 128 are kept), for its size over 4,096, its sections and its objects over 16; more than 256 revisions after a signature are `LimitReached`.

The tables are `laminapdf-save`'s: `DocMdpPermission::allows`, `allows_ltv`, `FieldLock`, and the permissions the planner reads (a certification's, and the `/P` of an approval signature's field `/Lock`; the strictest holds). A revision that adds `/DSS` data and document timestamps is `PermittedLtv` at every level, `/P 1` included; with any other change it is judged by the other changes. `/Extensions` and `/SigFlags` are validation-class too. An added signature counts only when its byte range ends past the signed revision, and one that draws on the page is named. A pattern on a change of an allowed class is a hint, not a verdict: a banner needs `Other` or a forbidden class. Catalog `/Version` and `/Metadata` count with `/Info` (decided by the owner, #894).

E10e's planner step calls `allows_ltv` and reuses the revision judge to tell a revision of validation data alone: there is no `is_ltv_only`.

Known limits: the analysis reads objects, not pixels, so a form-field appearance the level allows is `FormFill` even when it covers signed text, as in pyHanko, until the SDK's render comparison of E10j and E14b (decided by the owner, [#895](https://github.com/laudebugs/laminapdf/issues/895)); a field's `/F`, `/DA` and `/Q` are not form filling here; an unsigned signature field with an appearance, and annotations under no certification, are named where pyHanko is silent or stricter. The corpus (`crates/laminapdf-sign/tests/attacks.rs`) records each difference beside pyHanko's answer, and `fixtures/signed/check_attacks.py` pins both.

**Amendment (2026-12-02, [E10l](../todos/done/E10l-metadata-after-signature.md)): metadata after a signature. Decided by the owner ([#894](https://github.com/laudebugs/laminapdf/issues/894)).** A revision that changes only the document information (`/Info`), the XMP stream the catalog's `/Metadata` names, or the catalog's `/Version` is `PermittedLtv` with the reason `metadataChanged`, at every level, `/P 1` included, as in pyHanko, which writes the document information with each archival update. With any other change it is judged by the other change. The save planner still refuses to write metadata under a certification (E10f): the validator accepts what other tools write, lamina does not write it.

The allowance is narrow, and fails closed (`revdiff/metadata.rs`). Only the document information dictionary and the XMP stream are metadata. An object they name is judged as anything else a viewer follows (pyHanko reads it so too). So is either of them when anything else reaches or names it: a page, a font, a field, a content stream, or the form's calculation order (`/CO`), which the walk does not follow.

A moved or rewritten `/Info` must name a dictionary. A `/Metadata` must name a stream held in the file whose bytes are as written or deflated once, after an optional identity crypt filter (pyHanko writes one on the XMP of an encrypted file whose metadata is in the clear). One that names anything else, or anything reached otherwise, is `catalogChanged`, and so is a direct `/Metadata`. A trailer `/Info` moved or dropped, which no object's change shows, is `metadataChanged`.

A `/Version` may be raised to a version that exists (1.0 to 1.7, 2.0), never below the header's or the signed `/Version`. One lowered, removed, written as a string or a reference, or naming no version is `catalogChanged`.

Known limits. Metadata is permitted even where it changes what is shown or extracted: a script reads `this.info` or `this.metadata`, a Factur-X reader takes the attachment's name from the XMP (`fx:DocumentFileName`), and a PDF/A validator reads the `pdfaid` claims. The owner decided this ([#894](https://github.com/laudebugs/laminapdf/issues/894)), and pyHanko does the same. Lamina compares XMP as bytes and never decodes or runs it, so unlike pyHanko it does not refuse ill-formed XML, entities or a root other than `x:xmpmeta`.
