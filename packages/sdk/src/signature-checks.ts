// Verifying the signature values `Document.signatureChecks` lists, with WebCrypto: the WebAssembly
// modules carry no curve and no RSA code (ADR 0020 §7, ADR 0016), and WebCrypto answers
// asynchronously, which a WebAssembly call cannot wait for.
import type { SignatureAnswer, SignatureCheck } from "./types.js";

const HASHES = { sha1: "SHA-1", sha256: "SHA-256", sha384: "SHA-384", sha512: "SHA-512" } as const;
/** `namedCurve` OIDs (content octets) with the byte length of one coordinate. */
const CURVES = [
  { name: "P-256", oid: [0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07], size: 32 },
  { name: "P-384", oid: [0x2b, 0x81, 0x04, 0x00, 0x22], size: 48 },
] as const;
const EC_PUBLIC_KEY = [0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01];

/** One DER element at `at`: its tag, content and end; `undefined` when it doesn't fit `der`. */
function element(der: Uint8Array, at: number): { tag: number; content: Uint8Array; end: number } | undefined {
  const tag = der[at];
  const first = der[at + 1];
  if (tag === undefined || first === undefined) return undefined;
  let length = first;
  let start = at + 2;
  if (first >= 0x80) {
    const count = first & 0x7f;
    if (count === 0 || count > 3) return undefined;
    length = 0;
    for (let i = 0; i < count; i++) length = length * 256 + (der[at + 2 + i] ?? 0);
    start = at + 2 + count;
  }
  const end = start + length;
  return end > der.length ? undefined : { tag, content: der.subarray(start, end), end };
}

/** The curve of an `id-ecPublicKey` `SubjectPublicKeyInfo`, read from its algorithm parameters. */
function curveOf(spki: Uint8Array): (typeof CURVES)[number] | undefined {
  const outer = element(spki, 0);
  const algorithm = outer?.tag === 0x30 ? element(outer.content, 0) : undefined;
  if (algorithm?.tag !== 0x30) return undefined;
  const kind = element(algorithm.content, 0);
  const curve = kind ? element(algorithm.content, kind.end) : undefined;
  const same = (a: Uint8Array | undefined, b: readonly number[]) =>
    a !== undefined && a.length === b.length && b.every((byte, i) => a[i] === byte);
  if (kind?.tag !== 0x06 || !same(kind.content, EC_PUBLIC_KEY) || curve?.tag !== 0x06) return undefined;
  return CURVES.find((c) => same(curve.content, c.oid));
}

/**
 * One DER INTEGER at `at` of `der` as `size` unsigned bytes, and where it ends. Strict like the
 * native reader: positive, minimal (a leading zero only where the next byte has its high bit set)
 * and not zero; anything else is `undefined`, so a malleable encoding is no signature.
 */
function integer(der: Uint8Array, at: number, size: number): { value: Uint8Array; end: number } | undefined {
  if (der[at] !== 0x02) return undefined;
  const length = der[at + 1];
  if (length === undefined || length === 0 || length >= 0x80) return undefined;
  const raw = der.subarray(at + 2, at + 2 + length);
  const first = raw[0];
  if (raw.length !== length || first === undefined || first >= 0x80) return undefined;
  if (first === 0 && (raw.length === 1 || (raw[1] ?? 0) < 0x80)) return undefined;
  const digits = first === 0 ? raw.subarray(1) : raw;
  if (digits.length > size) return undefined;
  const value = new Uint8Array(size);
  value.set(digits, size - digits.length);
  return { value, end: at + 2 + length };
}

/**
 * An ECDSA signature as DER (`SEQUENCE { r, s }`) in the fixed-width `r ‖ s` WebCrypto takes;
 * `undefined` for anything that is not exactly that.
 */
function ecdsaRaw(der: Uint8Array, size: number): Uint8Array<ArrayBuffer> | undefined {
  if (der[0] !== 0x30 || der[1] === undefined || der[1] >= 0x80 || der.length !== 2 + der[1]) return undefined;
  const r = integer(der, 2, size);
  const s = r && integer(der, r.end, size);
  if (!(r && s) || s.end !== der.length) return undefined;
  const out = new Uint8Array(size * 2);
  out.set(r.value, 0);
  out.set(s.value, size);
  return out;
}

async function verifyOne(subtle: SubtleCrypto, check: SignatureCheck): Promise<boolean | null> {
  const hash = HASHES[check.digest];
  switch (check.scheme) {
    case "ecdsa": {
      const curve = curveOf(check.spki);
      if (curve === undefined) return null;
      const key = await subtle.importKey("spki", check.spki, { name: "ECDSA", namedCurve: curve.name }, false, [
        "verify",
      ]);
      const raw = ecdsaRaw(check.signature, curve.size);
      // A value that is not a DER ECDSA signature of this curve is not a valid one.
      return raw === undefined ? false : subtle.verify({ name: "ECDSA", hash }, key, raw, check.message);
    }
    case "rsaPkcs1v15": {
      const key = await subtle.importKey("spki", check.spki, { name: "RSASSA-PKCS1-v1_5", hash }, false, ["verify"]);
      return subtle.verify("RSASSA-PKCS1-v1_5", key, check.signature, check.message);
    }
    case "rsaPss": {
      // The salt length comes from the signature's own parameters: without it, nothing is verified.
      if (check.saltLength === undefined) return null;
      const key = await subtle.importKey("spki", check.spki, { name: "RSA-PSS", hash }, false, ["verify"]);
      return subtle.verify({ name: "RSA-PSS", saltLength: check.saltLength }, key, check.signature, check.message);
    }
    case "ed25519":
      // WebCrypto's Ed25519 is not the strict verification the native verifier does (it accepts
      // some non-canonical signatures), so a browser leaves it unchecked rather than disagree.
      return null;
    default:
      return null;
  }
}

/**
 * Verifies the signature values {@link Document.signatureChecks} lists with WebCrypto, in order:
 * each answer holds the check's `fingerprint` and `verified`: `true` for a value that verified,
 * `false` for one that did not, `null` for one this runtime cannot check (a curve or algorithm
 * WebCrypto lacks, a key it refuses; Ed25519 is always left unchecked here). Hand the answers to
 * {@link Document.validateSignatures}, which refuses any list that is not exactly the one for its
 * checks; a `null` makes that signature unsupported, never valid. Nothing leaves the device. The
 * answers are your own word: a page that lies about them can make any signature valid.
 *
 * @example
 * ```ts
 * const options = { now: Math.floor(Date.now() / 1000), anchors };
 * const answers = await verifySignatureChecks(doc.signatureChecks(options));
 * const reports = doc.validateSignatures(options, answers);
 * ```
 *
 * @param checks - from {@link Document.signatureChecks}.
 * @param subtle - the WebCrypto to use; omitted, `globalThis.crypto.subtle`.
 *
 * @since 0.7.0
 */
export async function verifySignatureChecks(
  checks: readonly SignatureCheck[],
  subtle: SubtleCrypto = globalThis.crypto.subtle,
): Promise<SignatureAnswer[]> {
  const answers: SignatureAnswer[] = [];
  for (const check of checks) {
    const verified = await verifyOne(subtle, check).catch(() => null);
    answers.push({ fingerprint: check.fingerprint, verified });
  }
  return answers;
}
