import { isLaminaPdfError } from "@laminapdf/sdk";
import { beforeEach, describe, expect, it } from "vitest";
import { HttpRangeByteSource } from "./http-range.js";

/** A 1 MiB file whose byte i is i mod 251, so any slice can be checked, after a PDF header. */
const FILE = Uint8Array.from({ length: 1024 * 1024 }, (_, i) => i % 251);
FILE.set(new TextEncoder().encode("%PDF-1.7\n"));

/** How the test server answers, switched per test. */
interface Behaviour {
  ranges: boolean;
  etag: string;
  /** Answers ranged requests after the probe with a Content-Range one byte off. */
  badRange: boolean;
  delayMs: number;
  /** Leave Content-Length out of full answers, as a chunked or compressed one would. */
  noLength: boolean;
  /** What the server holds, when it isn't {@link FILE}. */
  file?: Uint8Array;
  /** The `Content-Type` it sends, when it sends one. */
  type?: string | undefined;
  /** Refuses (as a browser does a blocked CORS request) every request that has a `Range` header. */
  blocksRanges?: boolean;
  /** Answers every request with this status instead. */
  status?: number;
}

let behaviour: Behaviour;
let requests: { range: string | undefined; bytes: number }[] = [];
/** Every request's options, as the source passed them. */
const inits: RequestInit[] = [];

/** The server's answer to a request with header `range`. */
function answer(range: string | undefined): Response {
  const file = behaviour.file ?? FILE;
  const headers: Record<string, string> = { ETag: behaviour.etag };
  if (behaviour.type !== undefined) headers["Content-Type"] = behaviour.type;
  const m = /^bytes=(\d*)-(\d*)$/.exec(range ?? "");
  if (!behaviour.ranges || m === null) {
    requests.push({ range, bytes: file.length });
    const length: Record<string, string> = behaviour.noLength ? {} : { "Content-Length": `${file.length}` };
    return new Response(file.slice(), { status: 200, headers: { ...headers, ...length } });
  }
  const start = m[1] === "" ? Math.max(0, file.length - Number(m[2])) : Number(m[1]);
  const end = m[1] === "" || m[2] === "" ? file.length - 1 : Math.min(file.length - 1, Number(m[2]));
  const shift = behaviour.badRange && m[1] !== "" ? 1 : 0;
  headers["Content-Range"] = `bytes ${start + shift}-${end}/${file.length}`;
  requests.push({ range, bytes: end - start + 1 });
  return new Response(file.slice(start, end + 1), { status: 206, headers });
}

/** A fetch that answers as a file server would, after `delayMs`, and records every request. */
const server: typeof fetch = (_input, init = {}) => {
  inits.push(init);
  const range = new Headers(init.headers).get("Range") ?? undefined;
  if (behaviour.blocksRanges === true && range !== undefined) return Promise.reject(new TypeError("Failed to fetch"));
  if (behaviour.status !== undefined) return Promise.resolve(new Response("no", { status: behaviour.status }));
  const { signal } = init;
  return new Promise((resolve, reject) => {
    const timer = setTimeout(() => resolve(answer(range)), behaviour.delayMs);
    signal?.addEventListener("abort", () => {
      clearTimeout(timer);
      reject(signal.reason);
    });
  });
};

const url = "https://files.example/file.pdf";

beforeEach(() => {
  behaviour = { ranges: true, etag: '"v1"', badRange: false, delayMs: 0, noLength: false };
  requests = [];
  inits.length = 0;
});

const open = (options: Parameters<typeof HttpRangeByteSource.open>[1] = {}) =>
  HttpRangeByteSource.open(url, { fetch: server, blockSize: 4096, readahead: 0, ...options });

describe("HttpRangeByteSource", () => {
  it("fetches only the blocks a read touches, then answers it synchronously", async () => {
    const source = await open();
    expect(source.size).toBe(FILE.length);
    expect(source.readSync(10_000, 100)).toBeUndefined();
    await source.fill([[10_000, 100]]);
    expect(source.readSync(10_000, 100)).toEqual(FILE.subarray(10_000, 10_100));
    // The probe, the first block (the PDF check reads it), then one block.
    expect(requests.map((r) => r.range)).toEqual(["bytes=-65536", "bytes=0-4095", "bytes=8192-12287"]);
  });

  it("reads across blocks and from the probe's tail", async () => {
    const source = await open();
    expect(await source.read(4000, 200)).toEqual(FILE.subarray(4000, 4200));
    const tail = FILE.length - 100;
    expect(await source.read(tail, 100)).toEqual(FILE.subarray(tail));
  });

  it("sends no credentials and no referrer, and skips the HTTP cache", async () => {
    const source = await open();
    await source.fill([[0, 1]]);
    for (const init of inits) {
      expect(init).toMatchObject({
        credentials: "omit",
        referrerPolicy: "no-referrer",
        mode: "cors",
        cache: "no-store",
      });
    }
  });

  it("fetches the readahead after each range", async () => {
    const source = await open({ readahead: 2 });
    await source.fill([[0, 10]]);
    expect(requests.at(-1)?.range).toBe("bytes=0-12287");
    expect(source.readSync(8192, 4096)).toEqual(FILE.subarray(8192, 12_288));
  });

  it("fetches a block once when two fills ask for it at the same time", async () => {
    behaviour.delayMs = 20;
    const source = await open();
    await Promise.all([source.fill([[0, 10]]), source.fill([[5, 10]])]);
    expect(requests.filter((r) => r.range === "bytes=0-4095")).toHaveLength(1);
  });

  it("evicts the least recently used blocks over its budget, never those just asked for", async () => {
    const source = await open({ cacheBytes: 8192 });
    await source.fill([[0, 1]]);
    await source.fill([[4096, 1]]);
    source.readSync(0, 1);
    await source.fill([[8192, 1]]);
    expect(source.readSync(0, 1)).toBeDefined();
    expect(source.readSync(4096, 1)).toBeUndefined();
    expect(source.readSync(8192, 1)).toBeDefined();
  });

  it("downloads the file whole when the server ignores Range", async () => {
    behaviour.ranges = false;
    const source = await open();
    expect(source.whole).toEqual(FILE);
    expect(source.readSync(123, 4)).toEqual(FILE.subarray(123, 127));
    expect(requests).toHaveLength(1);
  });

  it("refuses a whole download larger than its cap before reading it", async () => {
    behaviour.ranges = false;
    const error = await open({ maxWholeBytes: 1000 }).catch((e: unknown) => e);
    expect(isLaminaPdfError(error, "source-budget-exceeded")).toBe(true);
  });

  it("cuts off a whole download past its cap when the answer doesn't say its length", async () => {
    behaviour.ranges = false;
    behaviour.noLength = true;
    const error = await open({ maxWholeBytes: 1000 }).catch((e: unknown) => e);
    expect(isLaminaPdfError(error, "source-budget-exceeded")).toBe(true);
  });

  it("counts only bytes received, not reads the probe's tail answers", async () => {
    const source = await open();
    // The probe's tail and the first block the PDF check reads.
    expect(source.loaded).toBe(65_536 + 4096);
    await source.fill([[FILE.length - 100, 100]]);
    expect(source.loaded).toBe(65_536 + 4096);
  });

  it("fails on a Content-Range that isn't the range asked for", async () => {
    const source = await open();
    behaviour.badRange = true;
    const error = await source.fill([[8192, 1]]).catch((e: unknown) => e);
    expect(isLaminaPdfError(error, "fetch-failed")).toBe(true);
  });

  it("fails with source-changed when the file changes between reads", async () => {
    const source = await open();
    behaviour.etag = '"v2"';
    const error = await source.fill([[8192, 1]]).catch((e: unknown) => e);
    expect(isLaminaPdfError(error, "source-changed")).toBe(true);
  });

  it("stops a slow fetch when its signal aborts", async () => {
    const source = await open();
    behaviour.delayMs = 5_000;
    const controller = new AbortController();
    const filling = source.fill([[8192, 1]], controller.signal);
    controller.abort(new Error("stop"));
    await expect(filling).rejects.toThrow("stop");
  });

  it("reports the bytes read so far", async () => {
    const seen: number[] = [];
    const source = await open({ onProgress: ({ loaded, total }) => seen.push(loaded / total) });
    await source.fill([[8192, 1]]);
    // Opening reports the probe and the first block the PDF check reads; then the block asked for.
    expect(seen[0]).toBe((65_536 + 4096) / FILE.length);
    expect(seen.at(-1)).toBe((65_536 + 2 * 4096) / FILE.length);
  });
});

describe("the PDF check", () => {
  const text = (value: string) => new TextEncoder().encode(value);
  /** `size` bytes of filler, with `head` at `at`. */
  const filled = (size: number, head = "", at = 0) => {
    const bytes = new Uint8Array(size).fill(0x61);
    bytes.set(text(head), at);
    return bytes;
  };
  const reasonOf = async (opening: Promise<unknown>) => {
    const error = await opening.catch((e: unknown) => e);
    expect(isLaminaPdfError(error, "not-pdf")).toBe(true);
    return (error as { data: { reason: string } }).data.reason;
  };

  /** A server that sends `file` whole, in 64 KiB chunks, and counts the bytes pulled from it. */
  function chunked(file: Uint8Array, type: string): { fetch: typeof fetch; pulled: () => number } {
    let pulled = 0;
    const fetcher: typeof fetch = () => {
      let at = 0;
      const body = new ReadableStream<Uint8Array>({
        pull(controller) {
          if (at >= file.length) return controller.close();
          const chunk = file.subarray(at, at + 65_536);
          at += chunk.length;
          pulled += chunk.length;
          controller.enqueue(chunk);
        },
      });
      return Promise.resolve(
        new Response(body, { status: 200, headers: { "Content-Type": type, "Content-Length": `${file.length}` } }),
      );
    };
    return { fetch: fetcher, pulled: () => pulled };
  }

  it("says a web page is a web page, and doesn't download it", async () => {
    const server = chunked(filled(20 * 1024 * 1024, "<!doctype html>"), "text/html; charset=utf-8");
    expect(await reasonOf(open({ fetch: server.fetch }))).toBe("web-page");
    expect(server.pulled()).toBeLessThanOrEqual(65_536);
  });

  it("refuses a whole download that doesn't start like a PDF as soon as its first 1,024 bytes say so", async () => {
    const server = chunked(filled(20 * 1024 * 1024), "application/octet-stream");
    expect(await reasonOf(open({ fetch: server.fetch }))).toBe("no-header");
    expect(server.pulled()).toBeLessThanOrEqual(2 * 65_536);
  });

  it("refuses a short file that doesn't start like a PDF, whole or by range", async () => {
    behaviour.file = filled(3000, "alert(1)");
    behaviour.type = "application/javascript";
    behaviour.ranges = false;
    expect(await reasonOf(open())).toBe("no-header");
    behaviour.ranges = true;
    expect(await reasonOf(open())).toBe("no-header");
  });

  it("calls an HTML answer to a range request a web page too", async () => {
    behaviour.file = filled(3000, "<html>");
    behaviour.type = "text/html";
    expect(await reasonOf(open())).toBe("web-page");
  });

  it("takes the header anywhere in the first 1,024 bytes, and no later", async () => {
    behaviour.file = filled(5000, "%PDF-1.4", 1016);
    await expect(open()).resolves.toBeDefined();
    behaviour.file = filled(5000, "%PDF-1.4", 1020);
    expect(await reasonOf(open())).toBe("no-header");
  });

  it("opens a PDF the server calls something else, or nothing", async () => {
    for (const type of ["application/octet-stream", "binary/octet-stream", "text/plain", undefined]) {
      behaviour.type = type;
      await expect(open()).resolves.toBeDefined();
    }
  });

  it("refuses only what was fetched, so a failed fetch is still a fetch failure", async () => {
    const failing: typeof fetch = () => Promise.reject(new TypeError("Failed to fetch"));
    const error = await open({ fetch: failing }).catch((e: unknown) => e);
    expect(isLaminaPdfError(error, "fetch-failed")).toBe(true);
  });
});

describe("a site that blocks ranged requests", () => {
  it("is read with a plain download, which sends no Range header", async () => {
    behaviour.blocksRanges = true;
    const source = await open();
    expect(source.whole?.length).toBe(FILE.length);
    expect(requests).toEqual([{ range: undefined, bytes: FILE.length }]);
    expect(inits.at(-1) && new Headers(inits.at(-1)?.headers).has("Range")).toBe(false);
  });

  it("still refuses what the plain download holds when it is not a PDF", async () => {
    behaviour.blocksRanges = true;
    behaviour.file = new TextEncoder().encode("alert(1);\n".repeat(200));
    await expect(open()).rejects.toMatchObject({ code: "not-pdf", data: { reason: "no-header" } });
  });

  it("fails as a network failure when the plain download fails too", async () => {
    behaviour.blocksRanges = true;
    const refusing: typeof fetch = () => Promise.reject(new TypeError("Failed to fetch"));
    await expect(open({ fetch: refusing })).rejects.toMatchObject({
      code: "fetch-failed",
      data: { reason: "network" },
    });
  });

  it("does not try again after an HTTP error, which is an answer", async () => {
    behaviour.status = 403;
    await expect(open()).rejects.toMatchObject({ code: "fetch-failed", data: { reason: "status", status: 403 } });
  });
});
