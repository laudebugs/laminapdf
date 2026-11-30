// Signing a document in two phases (E10d): the `sign` op through apply, `prepareSignature` for the
// bytes a key signs, and `finishSignature` for the file. The key is a WebCrypto P-256 key made in
// the test, never exported: the library sees the bytes to sign and the answer, nothing else. A
// test's title starts with the capability it proves (its tag: capabilities F.03 and F.11, column
// pdf), which `cargo xtask capabilities` counts.
import { Document, init, isLaminaPdfError } from "@laminapdf/sdk";
import { beforeAll, describe, expect, it } from "vitest";
import { read, thrown } from "./helpers.js";
import { blank, identity, sign, signOp, WHEN } from "./sign-helpers.js";

beforeAll(() => init({ extract: true }));

function code(run: () => unknown): string {
  const e = thrown(run);
  return isLaminaPdfError(e) ? e.code : "other";
}

describe("two-phase signing", () => {
  it("[cap F.03 pdf write] [cap F.11 pdf write] signs with a key outside the library and writes a file that reopens signed", async () => {
    const { key, certificate } = await identity();
    using doc = blank();
    const original = doc.save();
    using fresh = Document.open(original);
    fresh.apply([signOp(fresh)]);
    const prepared = fresh.prepareSignature([certificate]);
    expect(prepared.digestAlgorithm).toBe("sha256");
    expect(prepared.algorithm).toBe("ecdsaP256");
    expect(prepared.toBeSigned[0]).toBe(0x31);
    expect(prepared.capacity).toBeGreaterThan(1000);
    const signed = fresh.finishSignature(await sign(key, prepared.toBeSigned));
    // The signature is appended: the original bytes stay as they were.
    expect(Array.from(signed.subarray(0, original.length))).toEqual(Array.from(original));
    using reopened = Document.open(signed);
    expect(reopened.formFields().fields.find((f) => f.name === "Signature1")?.signed).toBe(true);
    // Signing is a barrier: nothing is left to undo, and the file is the document's saved file.
    expect(fresh.hasUnsavedChanges).toBe(false);
  });

  it("[cap F.11 pdf write] asks for a bigger placeholder when the signature does not fit, then fits", async () => {
    const { key, certificate } = await identity();
    using doc = blank();
    doc.apply([signOp(doc, { reserve: 64 })]);
    const small = doc.prepareSignature([certificate]);
    expect(small.capacity).toBe(64);
    const error = thrown(() => doc.finishSignature(new Uint8Array(64).fill(1)));
    expect(isLaminaPdfError(error, "sign-placeholder-too-small")).toBe(true);
    if (!isLaminaPdfError(error, "sign-placeholder-too-small")) return;
    const needed = Number((error.data as { needed: number }).needed);
    expect(needed % 1024).toBe(0);
    // Prepare again with the size the error reports: a new request for the same field replaces
    // the pending one, and the retry costs one more digest, not a second save.
    const field = doc.formFields().fields.find((f) => f.name === "Signature1")?.id ?? "";
    doc.apply([
      { op: "sign", args: { target: { kind: "field", field }, params: { claimedTime: WHEN, reserve: needed } } },
    ]);
    const prepared = doc.prepareSignature([certificate]);
    expect(prepared.capacity).toBe(needed);
    expect(doc.finishSignature(await sign(key, prepared.toBeSigned)).length).toBeGreaterThan(needed);
  });

  it("[cap F.11 pdf write] refuses a certificate that is not a key it signs with, a value of the wrong shape and a finish with nothing prepared", async () => {
    const { certificate } = await identity();
    using doc = blank();
    expect(code(() => doc.prepareSignature([certificate]))).toBe("invalid-op");
    doc.apply([signOp(doc)]);
    expect(code(() => doc.prepareSignature([new Uint8Array([1, 2, 3])]))).toBe("sign-key-unsupported");
    doc.prepareSignature([certificate]);
    expect(code(() => doc.finishSignature(new Uint8Array([1, 2, 3])))).toBe("sign-signer-failed");
    expect(code(() => doc.finishSignature(new Uint8Array(64)))).toBe("invalid-argument");
  });

  it("[cap F.11 pdf write] refuses to finish a signature after the document was edited, and leaves it as it was", async () => {
    const { key, certificate } = await identity();
    using doc = blank();
    doc.apply([signOp(doc)]);
    const prepared = doc.prepareSignature([certificate]);
    const value = await sign(key, prepared.toBeSigned);
    doc.setMetadata({ title: "Late" });
    expect(code(() => doc.finishSignature(value))).toBe("sign-document-changed");
    // Nothing was written and the request waits: prepare again on the edited document.
    const again = doc.prepareSignature([certificate]);
    expect(doc.finishSignature(await sign(key, again.toBeSigned)).length).toBeGreaterThan(0);
  });

  it("[cap F.03 pdf write] refuses to sign into a signed field, and a certified file's signature at P1", async () => {
    const { key, certificate } = await identity();
    using doc = blank();
    doc.apply([signOp(doc)]);
    const prepared = doc.prepareSignature([certificate]);
    doc.finishSignature(await sign(key, prepared.toBeSigned));
    const field = doc.formFields().fields.find((f) => f.name === "Signature1")?.id ?? "";
    expect(
      code(() =>
        doc.apply([{ op: "sign", args: { target: { kind: "field", field }, params: { claimedTime: WHEN } } }]),
      ),
    ).toBe("sign-field-signed");
    using p1 = Document.open(read("fixtures/signed/certified-p1.pdf"));
    p1.apply([signOp(p1)]);
    expect(code(() => p1.prepareSignature([certificate]))).toBe("would-invalidate-signatures");
  });
});

// ---- certification and locks (E10f) ----

/** The files certified at each level: `[file, level]`. */
const CERTIFIED = [
  ["fixtures/signed/certified-p1.pdf", 1],
  ["fixtures/signed/certified-p2.pdf", 2],
  ["fixtures/signed/certified-p3.pdf", 3],
] as const;

function fill(doc: Document, name: string, value: string) {
  const field = doc.formFields().fields.find((f) => f.name === name)?.id ?? "";
  return { op: "setFieldValue" as const, args: { field, value: { type: "text" as const, value } } };
}

describe("certification and locks", () => {
  it("[cap F.05 pdf round-trip] [cap F.08 pdf round-trip] [cap F.09 pdf write] certifies a form with a lock, then allows a fill the level and the lock allow after a save and reopen", async () => {
    const { key, certificate } = await identity();
    using doc = Document.open(read("fixtures/forms/invoice.pdf"));
    doc.apply([signOp(doc, { certify: "formFill", lock: { action: "include", fields: ["number"], permission: 2 } })]);
    const prepared = doc.prepareSignature([certificate]);
    const signed = doc.finishSignature(await sign(key, prepared.toBeSigned));
    using certified = Document.open(signed);
    expect(certified.plan().docMdp).toBe(2);
    // The lock holds `number`; the certification lets `item1` be filled in.
    const locked = certified.wouldViolate(fill(certified, "number", "7"));
    expect(locked.map((v) => v.restriction)).toEqual(["fieldMdp"]);
    expect(certified.wouldViolate(fill(certified, "item1", "Widgets"))).toEqual([]);
    certified.apply([fill(certified, "item1", "Widgets")]);
    const saved = certified.save();
    using again = Document.open(saved);
    expect(again.plan().docMdp).toBe(2);
    expect(again.plan().signatures.map((s) => s.kind)).toEqual(["certification"]);
    expect(again.formFields().fields.find((f) => f.name === "item1")?.value).toEqual({
      type: "text",
      value: "Widgets",
    });
    expect(again.wouldViolate(fill(again, "number", "8")).map((v) => v.restriction)).toEqual(["fieldMdp"]);
  });

  it("[cap F.09 pdf write] gives each level the verdict ISO 32000-2 gives it", () => {
    const sample = (name: string) => JSON.parse(new TextDecoder().decode(read(`fixtures/ops/v1/${name}.json`)));
    // The level each kind of change needs at least: signing 2, a comment 3; the others are never allowed.
    const needs = { "rotate-page": 4, "add-annot-note": 3, "set-metadata": 4 } as const;
    for (const [file, level] of CERTIFIED) {
      using doc = Document.open(read(file));
      for (const [name, least] of Object.entries(needs)) {
        const found = doc.wouldViolate(sample(name));
        expect(found.length === 0, `${file} ${name}`).toBe(level >= least);
        if (level < least) {
          expect(found.every((v) => v.restriction === "docMdp" && v.permission === level)).toBe(true);
        }
      }
      expect(doc.wouldViolate(signOp(doc)).length === 0).toBe(level >= 2);
    }
  });

  it("[cap F.05 pdf write] only the first signature can certify", async () => {
    using approved = Document.open(read("fixtures/signed/approval.pdf"));
    const certify = signOp(approved, { certify: "annotate" });
    expect(approved.wouldViolate(certify).map((v) => v.restriction)).toEqual(["certifyNotFirst"]);
    expect(code(() => approved.apply([certify]))).toBe("sign-certify-not-first");
    using fresh = blank();
    expect(fresh.wouldViolate(certify)).toEqual([]);
    expect(code(() => fresh.apply([signOp(fresh, { certify: "fullyOpen" })]))).toBe("invalid-argument");
  });
});
