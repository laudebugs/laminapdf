// Type tests (ADR 0026, L1b): checked by `tsc --noEmit` over test/ (the package's typecheck);
// at run time they only assert that they ran. `code` narrows; a switch over every ErrorCode with
// a `never` default compiles, and stops compiling when codes.json gains a code until the case is
// handled here (the partial switch below shows the error that produces).
import {
  type ErrorCode,
  type ErrorKind,
  isLaminaPdfError,
  LaminaPdfError,
  type LaminaPdfWarning,
  type WarningCode,
} from "@laminapdf/sdk";
import { ERROR_CODES, KINDS } from "@laminapdf/sdk/explain";
import { describe, expect, expectTypeOf, it } from "vitest";

/** Every error code by hand, grouped by kind: a new code in codes.json fails here first. */
function kindOf(code: ErrorCode): ErrorKind {
  switch (code) {
    case "not-pdf":
    case "missing-root":
    case "reference-cycle":
    case "strict":
    case "type":
    case "invalid-structure":
    case "unexpected-eof":
    case "syntax":
    case "decompress":
    case "invalid-op-log":
    case "malformed-xmp":
    case "invalid-xmp-packet":
    case "invalid-font":
    case "missing-glyph":
    case "invalid-image":
    case "invalid-icc-profile":
    case "render-failed":
    case "interchange-unknown-format":
    case "interchange-malformed":
      return "input";
    case "source":
    case "sink":
    case "fetch-failed":
    case "source-changed":
    case "render-backend-unavailable":
    case "input-unreadable":
    case "output-unwritable":
    case "sign-signer-failed":
      return "io";
    case "encrypted-base":
    case "unsupported-security-handler":
    case "unsupported-filter":
    case "direct-page":
    case "direct-outline-item":
    case "annotation-not-editable":
    case "link-not-tagged":
    case "content-not-editable":
    case "appearance-unavailable":
    case "appearance-needs-text":
    case "unsupported-version":
    case "subset-failed":
    case "unsupported-layout-option":
    case "font-not-shapable":
    case "unsupported-image":
    case "images-unavailable":
    case "sign-key-unsupported":
      return "unsupported";
    case "limit-exceeded":
    case "sanitise-limit":
    case "attachment-too-large":
    case "encoding-full":
    case "image-too-large":
    case "source-budget-exceeded":
    case "out-of-memory":
    case "render-too-large":
    case "interchange-too-large":
    case "sign-placeholder-too-small":
      return "limit";
    case "password-required":
    case "wrong-password":
    case "would-invalidate-signatures":
    case "path-outside-roots":
    case "interchange-dtd":
    case "encryption-incomplete":
    case "owner-password-required":
    case "submit-pdf-refused":
    case "submit-url-refused":
      return "security";
    case "unknown-page":
    case "no-pages-left":
    case "invalid-op":
    case "annotation-glyph-missing":
    case "annotation-font-invalid":
    case "invalid-label-ranges":
    case "unknown-source":
    case "unknown-outline-item":
    case "outline-not-a-sibling":
    case "outline-move-into-itself":
    case "unknown-named-destination":
    case "named-destination-exists":
    case "empty-destination-name":
    case "link-uri-refused":
    case "view-not-finite":
    case "xmp-claim-read-only":
    case "invalid-xmp-property":
    case "unknown-annotation":
    case "redaction-mark-missing":
    case "not-a-link":
    case "flatten-widget":
    case "sink-not-empty":
    case "collection-index":
    case "unknown-axis":
    case "font-not-embeddable":
    case "glyph-out-of-range":
    case "unknown-font":
    case "invalid-axis-value":
    case "wrong-document":
    case "invalid-feature":
    case "invalid-text-range":
    case "invalid-spans":
    case "font-mismatch":
    case "image-data-length":
    case "color-components":
    case "invalid-color":
    case "invalid-geometry":
    case "text-overflow":
    case "page-index-out-of-range":
    case "unknown-destination":
    case "invalid-page-labels":
    case "tag-element-not-open":
    case "tag-element-unclosed":
    case "profile-version-conflict":
    case "missing-title":
    case "missing-lang":
    case "missing-alt-text":
    case "untagged-content":
    case "heading-level-skipped":
    case "unnumbered-heading-misused":
    case "invalid-structure-nesting":
    case "link-without-structure":
    case "link-without-contents":
    case "font-not-embedded":
    case "glyph-without-unicode":
    case "device-color-without-output-intent":
    case "embedded-file-forbidden":
    case "embedded-file-without-mime-type":
    case "flow-content-too-large":
    case "invalid-argument":
    case "unknown-option":
    case "worker-version-mismatch":
    case "invalid-command-line":
    case "invalid-page-range":
    case "binary-output-to-terminal":
    case "unknown-code":
    case "model-result-unexpected":
    case "model-needs-host":
    case "revision-index-out-of-range":
    case "invalid-document":
    case "template-data-missing":
    case "template-data-type":
    case "template-too-large":
    case "open-action-not-destination":
    case "unknown-blob":
    case "no-bookmarks":
    case "unknown-attachment":
    case "stamp-image-invalid":
    case "content-id-in-use":
    case "unknown-content-object":
    case "unknown-page-mark":
    case "content-object-invalid":
    case "content-needs-alt-text":
    case "content-glyph-missing":
    case "content-font-invalid":
    case "content-font-not-embeddable":
    case "sound-unavailable":
    case "unknown-field":
    case "field-is-signature":
    case "sign-field-signed":
    case "sign-certify-not-first":
    case "field-value-invalid":
    case "encryption-no-password":
    case "encryption-no-entropy":
    case "secret-missing":
    case "field-name-taken":
    case "field-name-invalid":
    case "pdfa-field-actions":
    case "tab-order-needs-structure":
    case "tab-order-invalid":
      return "usage";
    case "data-pending":
    case "repaired-base":
    case "nested-transaction":
    case "no-transaction":
    case "saved-not-rebased":
    case "no-pending-save":
    case "annotation-locked":
    case "content-object-stale":
    case "encryption-pdfa-conflict":
    case "not-encrypted":
    case "not-rebased":
    case "requires-rewrite":
    case "job-finished":
    case "document-changed":
    case "builder-finished":
    case "already-initialized":
    case "not-initialized":
    case "text-module-not-loaded":
    case "extract-module-not-loaded":
    case "disposed":
    case "instance-reset":
    case "edit-diverged":
    case "protection-pending":
    case "overwrite-refused":
    case "sign-document-changed":
      return "state";
    case "signature-malformed":
    case "edit-forbidden":
      return "security";
    case "signature-algorithm-unsupported":
    case "redaction-incomplete":
      return "unsupported";
    case "cancelled":
      return "cancelled";
    case "unset-object":
    case "worker-crashed":
    case "worker-failed":
    case "wasm-trap":
    case "model-failed":
    case "flow-layout-unstable":
    case "export-failed":
    case "sanitise-incomplete":
      return "internal";
    default: {
      const unhandled: never = code;
      return unhandled;
    }
  }
}

/** A switch that misses codes: its `never` default must not compile. */
function partial(code: ErrorCode): string {
  switch (code) {
    case "wrong-password":
      return "ask again";
    default: {
      // @ts-expect-error: every other code is unhandled, so `code` is not `never`.
      const unhandled: never = code;
      return unhandled;
    }
  }
}

describe("LaminaPdfError types", () => {
  it("switches exhaustively over ErrorCode", () => {
    expect([kindOf("wrong-password"), partial("wrong-password")]).toEqual(["security", "ask again"]);
    // The hand-written grouping agrees with the generated kinds.
    expect(ERROR_CODES.filter((c) => kindOf(c) !== KINDS[c])).toEqual([]);
  });

  it("narrows code with isLaminaPdfError(e, code)", () => {
    const e: unknown = new LaminaPdfError({
      code: "wrong-password",
      kind: "security",
      message: "wrong password",
      docsUrl: "https://example.org/wrong-password.md",
    });
    if (isLaminaPdfError(e, "wrong-password")) {
      expectTypeOf(e.code).toEqualTypeOf<"wrong-password">();
      expectTypeOf(e.toJSON().code).toEqualTypeOf<"wrong-password">();
    }
    if (isLaminaPdfError(e)) expectTypeOf(e.code).toEqualTypeOf<ErrorCode>();
    expect(isLaminaPdfError(e, "wrong-password")).toBe(true);
  });

  it("refuses a code that is not listed", () => {
    // @ts-expect-error: "no-such-code" is not an ErrorCode.
    expect(isLaminaPdfError(new Error("x"), "no-such-code")).toBe(false);
  });

  it("types warnings by WarningCode", () => {
    expectTypeOf<LaminaPdfWarning["code"]>().toEqualTypeOf<WarningCode>();
    expectTypeOf<LaminaPdfError["code"]>().toEqualTypeOf<ErrorCode>();
    // @ts-expect-error: a warning code is not an error code.
    const notAnError: ErrorCode = "xref-repaired";
    expect(notAnError).toBe("xref-repaired");
  });
});
