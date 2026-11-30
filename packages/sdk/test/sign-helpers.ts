// What the signing and validation tests share: a throwaway ECDSA identity made with WebCrypto (the
// library never sees the key) and the steps that sign a blank page with it.
import { Document } from "@laminapdf/sdk";
import { read } from "./helpers.js";

export const WHEN = "D:20261130120000Z";

// ---- a self-signed certificate, built by hand (the library holds none of this) ----

/** DER of `content` under `tag`. */
export function der(tag: number, ...content: Uint8Array[]): Uint8Array<ArrayBuffer> {
  const length = content.reduce((n, c) => n + c.length, 0);
  const header =
    length < 0x80 ? [tag, length] : length < 0x100 ? [tag, 0x81, length] : [tag, 0x82, length >> 8, length & 0xff];
  return Uint8Array.from([...header, ...content.flatMap((c) => [...c])]);
}

const text = (s: string) => new TextEncoder().encode(s);
const OID_SHA256_ECDSA = der(0x06, Uint8Array.from([0x2a, 0x86, 0x48, 0xce, 0x3d, 0x04, 0x03, 0x02]));
const OID_COMMON_NAME = der(0x06, Uint8Array.from([0x55, 0x04, 0x03]));

function name(common: string): Uint8Array {
  return der(0x30, der(0x31, der(0x30, OID_COMMON_NAME, der(0x0c, text(common)))));
}

/** An ECDSA signature as WebCrypto returns it (`r ‖ s`) in DER. */
export function ecdsaDer(raw: Uint8Array): Uint8Array {
  const integer = (bytes: Uint8Array) => {
    let at = 0;
    while (at < bytes.length - 1 && bytes[at] === 0) at += 1;
    const body = bytes.slice(at);
    return der(0x02, (body[0] ?? 0) & 0x80 ? Uint8Array.from([0, ...body]) : body);
  };
  return der(0x30, integer(raw.slice(0, 32)), integer(raw.slice(32)));
}

export interface Identity {
  readonly key: CryptoKey;
  readonly certificate: Uint8Array;
}

export async function identity(): Promise<Identity> {
  const pair = await crypto.subtle.generateKey({ name: "ECDSA", namedCurve: "P-256" }, false, ["sign"]);
  const spki = new Uint8Array(await crypto.subtle.exportKey("spki", pair.publicKey));
  const algorithm = der(0x30, OID_SHA256_ECDSA);
  const validity = der(0x30, der(0x18, text("20200101000000Z")), der(0x18, text("20500101000000Z")));
  const tbs = der(
    0x30,
    der(0xa0, der(0x02, Uint8Array.from([2]))),
    der(0x02, Uint8Array.from([1])),
    algorithm,
    name("Lamina test signer"),
    validity,
    name("Lamina test signer"),
    spki,
  );
  const raw = new Uint8Array(await crypto.subtle.sign({ name: "ECDSA", hash: "SHA-256" }, pair.privateKey, tbs));
  const certificate = der(0x30, tbs, algorithm, der(0x03, Uint8Array.from([0]), ecdsaDer(raw)));
  return { key: pair.privateKey, certificate };
}

export function blank(): Document {
  return Document.open(read("fixtures/forms/blank-page.pdf"));
}

export function signOp(doc: Document, params: Record<string, unknown> = {}) {
  return {
    op: "sign" as const,
    args: {
      target: {
        kind: "newField" as const,
        page: doc.pages[0]?.id ?? "",
        rect: { x0: 0, y0: 0, x1: 0, y1: 0 },
        name: "Signature1",
      },
      params: { claimedTime: WHEN, reason: "I approve", ...params },
    },
  };
}

/** Signs what `prepareSignature` returned with `key`, as a browser does. */
export async function sign(key: CryptoKey, toBeSigned: Uint8Array<ArrayBuffer>): Promise<Uint8Array<ArrayBuffer>> {
  return new Uint8Array(await crypto.subtle.sign({ name: "ECDSA", hash: "SHA-256" }, key, toBeSigned));
}
