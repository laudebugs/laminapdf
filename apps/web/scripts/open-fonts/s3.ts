// R2's S3 API, for the sync's uploads: the few requests it needs (HEAD and PUT of one object),
// signed with AWS Signature Version 4 by hand. A key made for the bucket alone can write to nothing
// else. The buckets Wrangler reaches through bindings have no write path from CI, and one wrangler
// run per file would take hours for thousands of files.
import { createHash, createHmac } from "node:crypto";

/** The keys of an R2 access token: an access key id and its secret. */
export interface S3Credentials {
  readonly accessKeyId: string;
  readonly secretAccessKey: string;
}

/** What a signature is for: the region and the service it names. */
export interface S3Scope {
  readonly region: string;
  readonly service: string;
}

/** R2 names its one region `auto` and speaks the S3 service. */
const R2_SCOPE: S3Scope = { region: "auto", service: "s3" };

/** A request to sign: its method, its address (with no query), its body and any headers to sign besides the ones S3 needs. */
export interface SignedRequest {
  readonly method: string;
  readonly url: URL;
  readonly body: Uint8Array;
  readonly headers?: Readonly<Record<string, string>>;
}

const sha256 = (data: string | Uint8Array): string => createHash("sha256").update(data).digest("hex");
const hmac = (key: string | Uint8Array, data: string): Uint8Array => createHmac("sha256", key).update(data).digest();

/** A path as S3 signs it: each segment encoded once, and the characters `encodeURIComponent` leaves out encoded too. */
function canonicalPath(pathname: string): string {
  return pathname
    .split("/")
    .map((segment) =>
      encodeURIComponent(decodeURIComponent(segment)).replaceAll(
        /[!'()*]/g,
        (c) => `%${c.charCodeAt(0).toString(16).toUpperCase()}`,
      ),
    )
    .join("/");
}

/**
 * The headers to send with `request`, `Authorization` among them: AWS Signature Version 4 for S3,
 * which signs the body's hash as a header too. `now` is the request's time.
 *
 * @throws when the address has a query: the sync never sends one, so the canonical query is empty.
 */
export function sign(
  request: SignedRequest,
  credentials: S3Credentials,
  now: Date,
  scope: S3Scope = R2_SCOPE,
): Record<string, string> {
  const { method, url, body } = request;
  if (url.search !== "") throw new Error(`a signed request has no query: ${url.href}`);
  const stamp = now.toISOString().replaceAll(/[:-]|\.\d{3}/g, "");
  const day = stamp.slice(0, 8);
  const headers: Record<string, string> = {
    ...request.headers,
    host: url.host,
    "x-amz-content-sha256": sha256(body),
    "x-amz-date": stamp,
  };
  const names = Object.keys(headers).sort();
  const canonicalHeaders = names.map((name) => `${name}:${(headers[name] as string).trim()}\n`).join("");
  const signed = names.join(";");
  const canonical = [method, canonicalPath(url.pathname), "", canonicalHeaders, signed, sha256(body)].join("\n");
  const credentialScope = `${day}/${scope.region}/${scope.service}/aws4_request`;
  const toSign = ["AWS4-HMAC-SHA256", stamp, credentialScope, sha256(canonical)].join("\n");
  const key = [day, scope.region, scope.service, "aws4_request"].reduce<string | Uint8Array>(
    (secret, part) => hmac(secret, part),
    `AWS4${credentials.secretAccessKey}`,
  );
  const signature = createHmac("sha256", key).update(toSign).digest("hex");
  headers.authorization = `AWS4-HMAC-SHA256 Credential=${credentials.accessKeyId}/${credentialScope}, SignedHeaders=${signed}, Signature=${signature}`;
  return headers;
}

/** Where objects are kept and found, by key. */
export interface ObjectStore {
  has(key: string): Promise<boolean>;
  put(key: string, bytes: Uint8Array, contentType: string): Promise<void>;
}

/** One R2 bucket over the S3 API. */
export class R2Store implements ObjectStore {
  readonly #base: string;
  readonly #credentials: S3Credentials;
  readonly #fetch: typeof fetch;

  /** @param account the Cloudflare account id, which names R2's S3 endpoint. */
  constructor(account: string, bucket: string, credentials: S3Credentials, fetcher: typeof fetch = fetch) {
    this.#base = `https://${account}.r2.cloudflarestorage.com/${bucket}/`;
    this.#credentials = credentials;
    this.#fetch = fetcher;
  }

  async has(key: string): Promise<boolean> {
    const url = new URL(key, this.#base);
    const headers = sign({ method: "HEAD", url, body: new Uint8Array() }, this.#credentials, new Date());
    const response = await this.#fetch(url, { method: "HEAD", headers });
    if (response.status === 404) return false;
    if (!response.ok) throw new Error(`R2 answered ${response.status} to HEAD ${key}`);
    return true;
  }

  async put(key: string, bytes: Uint8Array, contentType: string): Promise<void> {
    const url = new URL(key, this.#base);
    const headers = sign(
      { method: "PUT", url, body: bytes, headers: { "content-type": contentType } },
      this.#credentials,
      new Date(),
    );
    const response = await this.#fetch(url, { method: "PUT", headers, body: new Uint8Array(bytes) });
    if (!response.ok) throw new Error(`R2 answered ${response.status} to PUT ${key}`);
  }
}
