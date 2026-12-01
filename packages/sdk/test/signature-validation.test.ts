// Validating signatures (E10g): `signatureChecks` lists what to verify, `verifySignatureChecks`
// verifies it with WebCrypto, and `validateSignatures` returns one report per signature. The files
// are the pyHanko-signed fixtures (RSA, so WebCrypto's RSASSA-PKCS1-v1_5 does the work). A test's
// title starts with the capability it proves (capabilities F.04 and F.07, column pdf).
import {
  Document,
  init,
  isLaminaPdfError,
  type RevisionChange,
  type SignatureCheck,
  type SignatureModifications,
  type SignatureReport,
  verifySignatureChecks,
} from "@laminapdf/sdk";
import { beforeAll, describe, expect, it } from "vitest";
import { read, thrown } from "./helpers.js";
import { blank, der, ecdsaDer, identity, sign, signOp } from "./sign-helpers.js";

beforeAll(() => init({ extract: true }));

/** 2026-12-01T00:00:00Z: inside the fixtures' certificates' validity. */
const NOW = 1_796_083_200;

function open(name: string, edit?: (bytes: Uint8Array) => void): Document {
  const bytes = Uint8Array.from(read(`fixtures/signed/${name}`));
  edit?.(bytes);
  return Document.open(bytes);
}

async function validate(
  doc: Document,
  options: Parameters<Document["validateSignatures"]>[0],
): Promise<SignatureReport[]> {
  const answers = await verifySignatureChecks(doc.signatureChecks(options));
  return doc.validateSignatures(options, answers);
}

function code(run: () => unknown): string {
  const e = thrown(run);
  return isLaminaPdfError(e) ? e.code : "other";
}

/** `base` with one more revision that redefines each of `objects` (number, body), linked to it through `/Prev`. */
function appendRevision(base: Uint8Array, objects: readonly (readonly [number, string])[]): Uint8Array {
  const text = new TextDecoder("latin1").decode(base);
  const trailer = text.slice(text.lastIndexOf("trailer"));
  const prev = Number(/startxref\s+(\d+)/.exec(trailer)?.[1]);
  const keep = ["Root", "Info", "ID"]
    .map((key) => new RegExp(`/${key}\\s+(\\[[^\\]]*\\]|\\d+ 0 R)`).exec(trailer))
    .flatMap((m) => (m ? [m[0]] : []));
  let out = `${text}\n`;
  const rows: string[] = [];
  for (const [num, body] of objects) {
    rows.push(`${num} 1\n${String(out.length).padStart(10, "0")} 00000 n \n`);
    out += `${num} 0 obj\n${body}\nendobj\n`;
  }
  const section = out.length;
  const size = Math.max(...objects.map(([n]) => n)) + 1;
  out += `xref\n0 1\n0000000000 65535 f \n${rows.join("")}trailer\n<< /Size ${size} ${keep.join(" ")} /Prev ${prev} >>\nstartxref\n${section}\n%%EOF\n`;
  return Uint8Array.from(out, (c) => c.charCodeAt(0));
}

describe("signature validation", () => {
  it("[cap F.04 pdf read] reports a pyHanko signature intact, valid and untrusted with no anchors", async () => {
    using doc = open("approval.pdf");
    const [report] = await validate(doc, { now: NOW });
    expect(report?.integrity.status).toBe("intact");
    expect(report?.cryptography.status).toBe("valid");
    expect(report?.valid).toBe(true);
    // Trust is never assumed: an empty store is "untrusted", not valid-and-trusted.
    expect(report?.trust.status).toBe("untrusted");
    expect(report?.coverage.status).toBe("wholeFile");
    // Nothing follows the signed bytes: that is checked, not assumed.
    expect(report?.modifications.status).toBe("none");
    expect(report?.kind).toBe("approval");
    expect(report?.format).toBe("pades");
    expect(report?.fieldName).toBe("Sig1");
    expect(report?.time.status).toBe("claimed");
    expect(report?.code).toBeUndefined();
  });

  it("[cap F.07 pdf read] shows the signer and the chain, and the chain's top as an anchor makes it trusted", async () => {
    using doc = open("approval.pdf");
    const [report] = await validate(doc, { now: NOW });
    const chain = report?.signer?.chain ?? [];
    expect(report?.signer?.certificate.subject).toBe("CN=lamina test signer");
    expect(chain.map((c) => c.subject)).toEqual(["CN=lamina test signer", "CN=lamina test CA"]);
    expect(chain[1]?.ca).toBe(true);
    expect(report?.signer?.certificate.fingerprint).toMatch(/^[0-9a-f]{64}$/);
    const root = chain[1];
    expect(root?.der.length).toBeGreaterThan(100);
    const options = {
      now: NOW,
      anchors: [{ source: "added by the user", certificate: root?.der ?? new Uint8Array() }],
    };
    const [trusted] = await validate(doc, options);
    expect(trusted?.trust).toMatchObject({ status: "trusted", source: "added by the user" });
    // The same signer, judged long after its certificates expired, is expired.
    const [late] = await validate(doc, { ...options, now: 4_000_000_000 });
    expect(late?.trust.status).toBe("expired");
    // The certificate viewer's call.
    const field = report?.field ?? "";
    const answers = await verifySignatureChecks(doc.signatureChecks(options));
    expect(doc.signatureSigner(field, options, answers).certificate.subject).toBe("CN=lamina test signer");
  });

  it("[cap F.04 pdf read] calls a changed byte a digest mismatch, and never valid", async () => {
    using doc = open("approval.pdf", (bytes) => {
      bytes[20] = (bytes[20] ?? 0) ^ 1;
    });
    const [report] = await validate(doc, { now: NOW });
    expect(report?.integrity).toMatchObject({ status: "broken", reason: "digest mismatch" });
    expect(report?.valid).toBe(false);
  });

  it("[cap F.04 pdf read] says what an earlier signature leaves uncovered, and a document timestamp is its own kind", async () => {
    using two = open("two-signatures.pdf");
    const reports = await validate(two, { now: NOW });
    expect(reports.map((r) => [r.fieldName, r.valid, r.coverage.status])).toEqual([
      ["Sig1", true, "earlierRevision"],
      ["Sig2", true, "wholeFile"],
    ]);
    expect(reports[0]?.coverage.uncoveredBytes).toBeGreaterThan(0);
    using stamp = open("timestamp.pdf");
    const [timestamp] = await validate(stamp, { now: NOW });
    expect(timestamp?.kind).toBe("docTimestamp");
    expect(timestamp?.format).toBe("documentTimestamp");
    expect(timestamp?.valid).toBe(true);
  });

  it("[cap F.04 pdf read] validates a signature made with WebCrypto, whose ECDSA value is DER or raw r and s", async () => {
    const { key, certificate } = await identity();
    using doc = blank();
    doc.apply([signOp(doc)]);
    const prepared = doc.prepareSignature([certificate]);
    const signed = doc.finishSignature(await sign(key, prepared.toBeSigned));
    using reopened = Document.open(signed);
    const options = { now: 1_796_083_200, anchors: [{ source: "the test", certificate }] };
    const [report] = await validate(reopened, options);
    expect(report?.valid).toBe(true);
    expect(report?.cryptography.digest).toBe("sha256");
    // Self-signed and named as the anchor: trusted, and by that anchor only.
    expect(report?.trust).toMatchObject({ status: "trusted", source: "the test" });
    const [bare] = await validate(reopened, { now: 1_796_083_200 });
    expect(bare?.trust.status).toBe("untrusted");
  });

  it("[cap F.04 pdf read] never counts a signature the page could not check as valid", () => {
    using doc = open("approval.pdf");
    const options = { now: NOW };
    const unanswered = doc.signatureChecks(options).map((c) => ({ fingerprint: c.fingerprint, verified: null }));
    const [report] = doc.validateSignatures(options, unanswered);
    expect(report?.valid).toBe(false);
    expect(report?.code).toBe("signature-algorithm-unsupported");
  });

  it("[cap F.04 pdf read] refuses answers that are not those of the checks listed, never matching them by position", async () => {
    using doc = open("approval.pdf");
    const options = { now: NOW };
    const answers = await verifySignatureChecks(doc.signatureChecks(options));
    expect(answers.length).toBeGreaterThan(1);
    const refused = (list: Parameters<Document["validateSignatures"]>[1], opts = options) =>
      code(() => doc.validateSignatures(opts, list));
    expect(refused([])).toBe("invalid-argument");
    expect(refused(answers.slice(1))).toBe("invalid-argument");
    expect(refused([...answers].reverse())).toBe("invalid-argument");
    expect(refused([...answers, ...answers.slice(0, 1)])).toBe("invalid-argument");
    // Answers for other options (another anchor list changes the checks) do not fit either.
    const root = (await validate(doc, options))[0]?.signer?.chain[1]?.der ?? new Uint8Array();
    const anchored = { now: NOW, anchors: [{ source: "x", certificate: root }] };
    expect(refused(answers, anchored)).toBe("invalid-argument");
    expect(doc.validateSignatures(options, answers)[0]?.valid).toBe(true);
  });

  it("[cap F.04 pdf read] refuses options and answers that are not what the types say", () => {
    using doc = open("approval.pdf");
    expect(code(() => doc.validateSignatures({ now: Number.NaN }, []))).toBe("invalid-argument");
    expect(code(() => doc.validateSignatures({ now: NOW, anchors: [{ source: "x" } as never] }, []))).toBe(
      "invalid-argument",
    );
    expect(code(() => doc.validateSignatures({ now: NOW }, [{ fingerprint: "00", verified: true }]))).toBe(
      "invalid-argument",
    );
    expect(code(() => doc.signatureSigner("not-a-field", { now: NOW }, []))).toBe("invalid-argument");
  });

  it("[cap F.04 pdf read] verifies only the canonical DER of an ECDSA value, as the native reader does", async () => {
    const pair = await crypto.subtle.generateKey({ name: "ECDSA", namedCurve: "P-256" }, false, ["sign", "verify"]);
    const spki = new Uint8Array(await crypto.subtle.exportKey("spki", pair.publicKey));
    const message = new TextEncoder().encode("signed");
    const raw = new Uint8Array(await crypto.subtle.sign({ name: "ECDSA", hash: "SHA-256" }, pair.privateKey, message));
    const check = (signature: Uint8Array): SignatureCheck => ({
      scheme: "ecdsa",
      digest: "sha256",
      spki: Uint8Array.from(spki),
      message: Uint8Array.from(message),
      signature: Uint8Array.from(signature),
      fingerprint: "00".repeat(32),
    });
    const verdict = async (signature: Uint8Array) => (await verifySignatureChecks([check(signature)]))[0]?.verified;
    expect(await verdict(ecdsaDer(raw))).toBe(true);
    // The same r and s with a redundant leading zero, or as a negative number: not canonical DER.
    const integer = (bytes: Uint8Array) => der(0x02, bytes);
    const trim = (b: Uint8Array) => {
      let at = 0;
      while (at < b.length - 1 && b[at] === 0) at += 1;
      return b.slice(at);
    };
    const [r, s32] = [trim(raw.slice(0, 32)), trim(raw.slice(32))];
    // A positive INTEGER as DER writes it: a leading zero only when the high bit would be set.
    const minimal = (b: Uint8Array) => ((b[0] ?? 0) & 0x80 ? Uint8Array.from([0, ...b]) : b);
    const padded = der(0x30, integer(Uint8Array.from([0, ...minimal(r)])), integer(minimal(s32)));
    expect(await verdict(padded)).toBe(false);
    // r with its high bit set and no leading zero reads as a negative number.
    const negative = der(0x30, integer(Uint8Array.from([0x80 | (r[0] ?? 0), ...r.slice(1)])), integer(minimal(s32)));
    expect(await verdict(negative)).toBe(false);
  });
});

describe("what changed after a signature", () => {
  it("[cap F.10 pdf read] says what followed the first of two signatures, and that nothing followed the newest", async () => {
    using doc = open("two-signatures.pdf");
    const reports = await validate(doc, { now: NOW });
    // pyHanko updated the document information when it made the second signature, which lamina
    // reports with the signature instead of passing over (pyHanko's analysis allows it).
    expect(reports.map((r) => [r.fieldName, r.modifications.status])).toEqual([
      ["Sig1", "other"],
      ["Sig2", "none"],
    ]);
    expect(reports[0]?.modifications.findings?.map((f) => f.reason)).toEqual(["metadataChanged"]);
    const first = reports[0]?.field ?? "";
    // Both records are exported by name.
    const changes: RevisionChange[] = doc.diffRevisions(first);
    const modifications: SignatureModifications | undefined = reports[0]?.modifications;
    expect(modifications?.status).toBe("other");
    expect(changes.map((c) => c.class)).toContain("signature");
    expect(changes.map((c) => c.reason)).toContain("metadataChanged");
    // The change in plain words, never an empty string.
    expect(changes.every((c) => c.description.length > 0)).toBe(true);
    expect(doc.diffRevisions(reports[1]?.field ?? "")).toEqual([]);
  });

  it("[cap F.10 pdf read] reports a catalog rewritten after signing as other, with the finding and its pattern", async () => {
    const base = read("fixtures/signed/approval.pdf");
    const text = new TextDecoder("latin1").decode(base);
    const root = /\/Root (\d+) 0 R/.exec(text.slice(text.lastIndexOf("trailer")))?.[1];
    // The catalog as the signing revision wrote it: the last definition in the file.
    const bodies = [...text.matchAll(new RegExp(`\\n${root} 0 obj\\n([\\s\\S]*?)\\nendobj`, "g"))];
    const body = bodies.at(-1)?.[1] ?? "";
    // The same catalog with an action that runs when the file opens.
    const attacked = appendRevision(base, [
      [Number(root), body.replace(/>>\s*$/, " /OpenAction << /S /JavaScript /JS (app.alert\\(1\\)) >> >>")],
    ]);
    using doc = Document.open(attacked);
    const [report] = await validate(doc, { now: NOW });
    // The cryptography still holds: the signature is over the earlier bytes.
    expect(report?.valid).toBe(true);
    expect(report?.modifications.status).toBe("other");
    expect(report?.modifications.findings?.map((f) => f.reason)).toContain("catalogChanged");
    expect(report?.modifications.findings?.find((f) => f.reason === "catalogChanged")?.pattern).toBe("shadow");
    const changes = doc.diffRevisions(report?.field ?? "");
    expect(changes.map((c) => c.reason)).toContain("catalogChanged");
    // The file as it was signed is its own document, without the rewritten catalog.
    using signed = doc.signatureRevision(report?.field ?? "");
    expect(signed.revisionCount()).toBe(2);
  });

  it("[cap F.10 pdf read] refuses a field that holds no signature", () => {
    using doc = open("approval.pdf");
    expect(code(() => doc.diffRevisions("f99.0"))).toBe("invalid-op");
    expect(code(() => doc.diffRevisions("not a field"))).toBe("invalid-argument");
  });

  it("[cap F.09 pdf round-trip] [cap F.10 pdf read] reports a form filled under a level-2 certification as form filling, after a save and reopen", async () => {
    const { key, certificate } = await identity();
    using doc = Document.open(read("fixtures/forms/invoice.pdf"));
    doc.apply([signOp(doc, { certify: "formFill" })]);
    const prepared = doc.prepareSignature([certificate]);
    using certified = Document.open(doc.finishSignature(await sign(key, prepared.toBeSigned)));
    const [untouched] = await validate(certified, { now: NOW });
    expect(untouched?.modifications.status).toBe("none");
    const field = certified.formFields().fields.find((f) => f.name === "item1")?.id ?? "";
    certified.apply([{ op: "setFieldValue", args: { field, value: { type: "text", value: "Widgets" } } }]);
    using again = Document.open(certified.save());
    const [report] = await validate(again, { now: NOW });
    expect(report?.valid).toBe(true);
    expect(report?.coverage.status).toBe("earlierRevision");
    expect(report?.modifications.status).toBe("formFill");
    expect(again.diffRevisions(report?.field ?? "").map((c) => c.class)).toEqual(expect.arrayContaining(["formFill"]));
    // What the signature covered is the file before the fill.
    using then = again.signatureRevision(report?.field ?? "");
    expect(then.formFields().fields.find((f) => f.name === "item1")?.value).not.toEqual({
      type: "text",
      value: "Widgets",
    });
  });
});
