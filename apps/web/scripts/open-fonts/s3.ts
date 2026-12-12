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

const sha256 = (data: string | Uint8Array): string => createHash("sha256").update(data).digest("hex");
const hmac = (key: string | Uint8Array, data: string): Uint8Array => createHmac("sha256", key).update(data).digest();

/**
 * The headers to send with a request to `url`, `Authorization` among them: SigV4 with the region and
 * service given (R2: `auto` and `s3`). `now` is the request's time. S3 wants the body's hash as a
 * header too; `contentHash: false` leaves it out, for the signature tests AWS publishes.
 */
export function sign(
  method: string,
  url: URL,
  body: Uint8Array,
  credentials: S3Credentials,
  now: Date,
  scope: { readonly region: string; readonly service: string },
  extra: Readonly<Record<string, string>> = {},
  contentHash = true,
): Record<string, string> {
  const stamp = now.toISOString().replaceAll(/[:-]|\.\d{3}/g, "");
  const day = stamp.slice(0, 8);
  const headers: Record<string, string> = {
    ...extra,
    host: url.host,
    ...(contentHash ? { "x-amz-content-sha256": sha256(body) } : {}),
    "x-amz-date": stamp,
  };
  const names = Object.keys(headers).sort();
  const canonicalHeaders = names.map((name) => `${name}:${(headers[name] as string).trim()}\n`).join("");
  const signed = names.join(";");
  const canonical = [method, url.pathname, url.searchParams.toString(), canonicalHeaders, signed, sha256(body)].join(
    "\n",
  );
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
    const headers = sign("HEAD", url, new Uint8Array(), this.#credentials, new Date(), {
      region: "auto",
      service: "s3",
    });
    const response = await this.#fetch(url, { method: "HEAD", headers });
    if (response.status === 404) return false;
    if (!response.ok) throw new Error(`R2 answered ${response.status} to HEAD ${key}`);
    return true;
  }

  async put(key: string, bytes: Uint8Array, contentType: string): Promise<void> {
    const url = new URL(key, this.#base);
    const headers = sign(
      "PUT",
      url,
      bytes,
      this.#credentials,
      new Date(),
      { region: "auto", service: "s3" },
      {
        "content-type": contentType,
      },
    );
    const response = await this.#fetch(url, { method: "PUT", headers, body: new Uint8Array(bytes) });
    if (!response.ok) throw new Error(`R2 answered ${response.status} to PUT ${key}`);
  }
}
