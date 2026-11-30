// Verifying the signature values `Document.signatureChecks` lists, with WebCrypto: the WebAssembly
// modules carry no curve and no RSA code (ADR 0020 §7, ADR 0016), and WebCrypto answers
// asynchronously, which a WebAssembly call cannot wait for.
import type { SignatureCheck } from "./types.js";

const HASHES = { sha1: "SHA-1", sha256: "SHA-256", sha384: "SHA-384", sha512: "SHA-512" } as const;
/** `namedCurve` OIDs (content octets) with the byte length of one coordinate. */
const CURVES = [
  { name: "P-256", oid: [0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07], size: 32 },
  { name: "P-384", oid: [0x2b, 0x81, 0x04, 0x00, 0x22], size: 48 },
] as const;

function contains(haystack: Uint8Array, needle: readonly number[]): boolean {
  for (let at = 0; at + needle.length <= haystack.length; at++) {
    if (needle.every((byte, i) => haystack[at + i] === byte)) return true;
  }
  return false;
}

/** One DER INTEGER at `at` of `der` as `size` unsigned bytes, and where it ends; `undefined` if it doesn't fit. */
function integer(der: Uint8Array, at: number, size: number): { value: Uint8Array; end: number } | undefined {
  if (der[at] !== 0x02) return undefined;
  const length = der[at + 1];
  if (length === undefined || length === 0 || length >= 0x80) return undefined;
  let digits = der.subarray(at + 2, at + 2 + length);
  if (digits.length !== length) return undefined;
  while (digits.length > 1 && digits[0] === 0) digits = digits.subarray(1);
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
      const curve = CURVES.find((c) => contains(check.spki, c.oid));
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
      const key = await subtle.importKey("spki", check.spki, { name: "RSA-PSS", hash }, false, ["verify"]);
      return subtle.verify({ name: "RSA-PSS", saltLength: check.saltLength ?? 0 }, key, check.signature, check.message);
    }
    case "ed25519": {
      const key = await subtle.importKey("spki", check.spki, "Ed25519", false, ["verify"]);
      return subtle.verify("Ed25519", key, check.signature, check.message);
    }
    default:
      return null;
  }
}

/**
 * Verifies the signature values {@link Document.signatureChecks} lists with WebCrypto, in order:
 * `true` for one that verified, `false` for one that did not, `null` for one this runtime
 * cannot check (a curve or algorithm WebCrypto lacks, a key it refuses). Hand the answers to
 * {@link Document.validateSignatures}; a `null` makes that signature unsupported, never valid.
 * Nothing leaves the device.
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
): Promise<(boolean | null)[]> {
  const answers: (boolean | null)[] = [];
  const seen = new Map<string, Promise<boolean | null>>();
  for (const check of checks) {
    // A chain's links repeat across signatures: each distinct check is verified once.
    const key = [
      check.scheme,
      check.saltLength,
      check.digest,
      ...[check.spki, check.signature, check.message].map(hex),
    ].join("|");
    let pending = seen.get(key);
    if (pending === undefined) {
      pending = verifyOne(subtle, check).catch(() => null);
      seen.set(key, pending);
    }
    answers.push(await pending);
  }
  return answers;
}

function hex(bytes: Uint8Array): string {
  let out = "";
  for (const byte of bytes) out += byte.toString(16).padStart(2, "0");
  return out;
}
