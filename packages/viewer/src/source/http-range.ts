// A remote PDF read in the document worker with HTTP Range requests: `@laminapdf/sdk`'s
// httpRangeSource (tail-first probe, If-Range and ETag checks, the 200 fallback) with what a
// reader needs on top:
//
// - privacy: every request omits credentials and the referrer (ADR 0011 §3), and by default skips
//   the HTTP cache, so the file is not kept on disk after the tab closes;
// - a block cache that the render backend reads synchronously (`readSync`, `RenderSource`): PDFium
//   asks for bytes while it draws, and a miss makes the render throw `data-pending`, after which
//   the worker fills the ranges asked for and draws again;
// - readahead, a byte budget (least recently used blocks go first) and progress;
// - a cap on the whole download a server without range support makes, until large files can be
//   streamed to OPFS;
// - a check that the file is a PDF, since an address can name anything: it must hold `%PDF-` in
//   its first 1,024 bytes (a local file is more lenient, as damaged PDFs are common there), and a
//   web page is stopped before it downloads. Nothing fetched is ever run: the bytes only go to the
//   PDF reader as data.

import type { ByteRange, RenderSource } from "@laminapdf/render";
import { httpRangeSource, isLaminaPdfError, LaminaPdfError, type RangeSource } from "@laminapdf/sdk";
// Only docsUrl: the package has no side effects, so the explain pages stay out of the worker.
import { docsUrl } from "@laminapdf/sdk/explain";

/** Options for {@link HttpRangeByteSource.open}. */
export interface HttpRangeByteSourceOptions {
  /** Requests are aligned to blocks of this many bytes (default 65 536). */
  readonly blockSize?: number;
  /** Whole blocks fetched after each range asked for (default 1). */
  readonly readahead?: number;
  /** The most bytes the cache keeps; the least recently used blocks go first (default 64 MiB). */
  readonly cacheBytes?: number;
  /**
   * The largest file downloaded whole when the server ignores `Range` (default 256 MiB); above
   * it the open fails with `source-budget-exceeded`.
   */
  readonly maxWholeBytes?: number;
  /** Skip the browser's HTTP cache (default true). */
  readonly noStore?: boolean;
  /** Called after each fetch with the bytes received so far and the file's size. */
  readonly onProgress?: (progress: { readonly loaded: number; readonly total: number }) => void;
  /** Aborts the probe. */
  readonly signal?: AbortSignal;
  /** The `fetch` to use (default: the global one). */
  readonly fetch?: typeof fetch;
}

const DEFAULTS = { blockSize: 65_536, readahead: 1, cacheBytes: 64 * 1024 * 1024, maxWholeBytes: 256 * 1024 * 1024 };

/** What the source's fetch reports: bytes received, that the server sent the whole file, and the first answer's type. */
interface FetchHooks {
  readonly received: (bytes: number) => void;
  readonly whole: () => void;
  readonly typed: (contentType: string | null) => void;
  /**
   * An answer's body was cut off mid-stream for a reason of its own (too large, or not a PDF). The
   * browser reports a stream's error to the reader of the response as it likes, so the reason is
   * kept here, where `open` takes it from.
   */
  readonly refused: (error: LaminaPdfError) => void;
}

/** How far into a file the PDF header may start (ISO 32000-2 §7.5.2 allows it within the first 1,024 bytes). */
const HEADER_WINDOW = 1024;

/** `%PDF-`, as bytes. */
const PDF_MAGIC = [0x25, 0x50, 0x44, 0x46, 0x2d];

/** Whether `bytes` hold `%PDF-` within the first {@link HEADER_WINDOW} of them. */
function hasPdfHeader(bytes: Uint8Array): boolean {
  const last = Math.min(bytes.length, HEADER_WINDOW) - PDF_MAGIC.length;
  for (let at = 0; at <= last; at++) {
    if (PDF_MAGIC.every((byte, i) => bytes[at + i] === byte)) return true;
  }
  return false;
}

/** Whether a `Content-Type` says the answer is a web page. */
function isWebPage(contentType: string | null): boolean {
  return contentType !== null && /^(text\/html|application\/xhtml\+xml)\b/i.test(contentType.trim());
}

/**
 * The error for an address that isn't a PDF: `web-page` when the server said it sent HTML,
 * `no-header` when the file doesn't start like a PDF. The type is a hint for the message only: a
 * server can say anything, so the header decides.
 */
function notPdf(reason: "web-page" | "no-header", contentType: string | null): LaminaPdfError {
  return new LaminaPdfError({
    code: "not-pdf",
    kind: "input",
    message:
      reason === "web-page"
        ? "the address is a web page, not a PDF"
        : "the file does not start like a PDF: no %PDF- in its first 1,024 bytes",
    data: { reason, contentType },
    docsUrl: docsUrl("not-pdf"),
  });
}

/**
 * The fetch every request of the source goes through: no cookies or credentials, no referrer, no
 * HTTP cache unless asked, CORS mode. Each answer's body is counted as it arrives (the source's
 * progress), and a full answer is cut off past `maxWholeBytes`, whether it says its length or not
 * (chunked, or compressed so that its length isn't the file's).
 */
function privateFetch(base: typeof fetch, noStore: boolean, maxWholeBytes: number, hooks: FetchHooks): typeof fetch {
  return async (input, init) => {
    const response = await base(input, {
      ...init,
      credentials: "omit",
      referrerPolicy: "no-referrer",
      mode: "cors",
      ...(noStore ? { cache: "no-store" } : {}),
    });
    const whole = response.status === 200;
    const contentType = response.headers.get("Content-Type");
    hooks.typed(contentType);
    if (whole && isWebPage(contentType)) {
      // A page isn't downloaded to be told it isn't a PDF.
      await response.body?.cancel();
      throw notPdf("web-page", contentType);
    }
    if (whole) {
      const length = Number(response.headers.get("Content-Length") ?? Number.NaN);
      if (Number.isFinite(length) && length > maxWholeBytes) {
        await response.body?.cancel();
        throw tooLarge(length, maxWholeBytes);
      }
      hooks.whole();
    }
    if (response.body === null) return response;
    let total = 0;
    // A whole answer starts at the file's first byte: its first 1,024 are held until they say
    // whether it is a PDF, so a large non-PDF stops there, not at the size cap.
    const head = new SniffedHead(whole);
    const cutOff = (controller: TransformStreamDefaultController<Uint8Array>, reason: LaminaPdfError) => {
      hooks.refused(reason);
      controller.error(reason);
    };
    const counted = response.body.pipeThrough(
      new TransformStream<Uint8Array, Uint8Array>({
        transform(chunk, controller) {
          total += chunk.length;
          if (whole && total > maxWholeBytes) {
            cutOff(controller, tooLarge(total, maxWholeBytes));
            return;
          }
          if (head.takeAndJudge(chunk)) {
            cutOff(controller, notPdf("no-header", contentType));
            return;
          }
          hooks.received(chunk.length);
          controller.enqueue(chunk);
        },
        flush(controller) {
          if (head.endsWithoutHeader()) cutOff(controller, notPdf("no-header", contentType));
        },
      }),
    );
    const { status, statusText, headers } = response;
    return new Response(counted, { status, statusText, headers });
  };
}

/** The first {@link HEADER_WINDOW} bytes of a whole answer, kept until they can be judged. */
class SniffedHead {
  readonly #active: boolean;
  #bytes = new Uint8Array(0);
  #judged = false;

  constructor(active: boolean) {
    this.#active = active;
  }

  /** Call once per chunk, in order: keeps it, and is true once the head is complete and holds no PDF header. */
  takeAndJudge(chunk: Uint8Array): boolean {
    if (!this.#active || this.#judged) return false;
    const joined = new Uint8Array(this.#bytes.length + chunk.length);
    joined.set(this.#bytes);
    joined.set(chunk, this.#bytes.length);
    this.#bytes = joined;
    if (joined.length < HEADER_WINDOW) return false;
    this.#judged = true;
    return !hasPdfHeader(joined);
  }

  /** At the end of a short answer: true when what arrived holds no PDF header. */
  endsWithoutHeader(): boolean {
    return this.#active && !this.#judged && !hasPdfHeader(this.#bytes);
  }
}

function tooLarge(size: number, budget: number): LaminaPdfError {
  return new LaminaPdfError({
    code: "source-budget-exceeded",
    kind: "limit",
    message: "the server doesn't send parts of the file, and the whole file is larger than the reader downloads",
    data: { reason: "whole-download", size, budget },
    docsUrl: docsUrl("source-budget-exceeded"),
  });
}

/** httpRangeSource reports a throwing fetch as `fetch-failed`; the cap's and the PDF check's own errors are its cause. */
function unwrapCause(e: unknown): unknown {
  if (!isLaminaPdfError(e, "fetch-failed")) return e;
  return isLaminaPdfError(e.cause, "source-budget-exceeded") || isLaminaPdfError(e.cause, "not-pdf") ? e.cause : e;
}

/** `fetch` that sends no `Range` or `If-Range`, so a cross-origin request needs no permission check. */
function withoutRange(base: typeof fetch): typeof fetch {
  return (input, init) => {
    const headers = new Headers(init?.headers);
    headers.delete("Range");
    headers.delete("If-Range");
    return base(input, { ...init, headers });
  };
}

/** Whether `e` is a fetch that failed before any answer (a block, an offline network), not the caller's abort. */
function isNetworkFailure(e: unknown, signal: AbortSignal | undefined): boolean {
  // The reader's own refusals (not a PDF, too large) reach here wrapped as network failures: they stay refusals.
  return (
    signal?.aborted !== true &&
    isLaminaPdfError(e, "fetch-failed") &&
    e.data?.reason === "network" &&
    unwrapCause(e) === e
  );
}

/** A remote file as a `RangeSource` (for Lamina PDF) and a `RenderSource` (for the render backend). */
export class HttpRangeByteSource implements RangeSource, RenderSource {
  readonly size: number;
  readonly blockSize: number;
  readonly #inner: RangeSource;
  readonly #readahead: number;
  readonly #cacheBytes: number;
  readonly #onProgress: HttpRangeByteSourceOptions["onProgress"];
  /** Cached blocks by index, least recently used first (a Map keeps insertion order). */
  readonly #blocks = new Map<number, Uint8Array>();
  #cached = 0;
  /** Blocks being fetched, so two fills never fetch one block twice. */
  readonly #inFlight = new Map<number, Promise<void>>();
  /** The whole file, when the server sent it whole. */
  #whole: Uint8Array | undefined;
  #loaded = 0;

  private constructor(inner: RangeSource, options: HttpRangeByteSourceOptions) {
    this.#inner = inner;
    this.size = inner.size;
    this.blockSize = Math.max(1, Math.floor(options.blockSize ?? DEFAULTS.blockSize));
    this.#readahead = Math.max(0, Math.floor(options.readahead ?? DEFAULTS.readahead));
    this.#cacheBytes = options.cacheBytes ?? DEFAULTS.cacheBytes;
    this.#onProgress = options.onProgress;
  }

  /**
   * Probes `url` (its last 64 KiB: the size, and the part a reader reads first) and returns the
   * source. A server that ignores `Range` sends the whole file, which is kept.
   *
   * @throws LaminaPdfError `fetch-failed` (`data.reason` `network` covers a refused CORS check,
   *   which the browser doesn't tell apart from being offline), `not-pdf` (`data.reason`
   *   `web-page` or `no-header`), `source-changed`, `source-budget-exceeded`, or the signal's reason.
   */
  static async open(url: string, options: HttpRangeByteSourceOptions = {}): Promise<HttpRangeByteSource> {
    let whole = false;
    let received = 0;
    let contentType: string | null = null;
    let source: HttpRangeByteSource | undefined;
    let refusal: LaminaPdfError | undefined;
    const fetcherOver = (base: typeof fetch) =>
      privateFetch(base, options.noStore ?? true, options.maxWholeBytes ?? DEFAULTS.maxWholeBytes, {
        received: (bytes) => {
          received += bytes;
          if (source !== undefined) source.#loaded = received;
        },
        whole: () => {
          whole = true;
        },
        typed: (type) => {
          contentType ??= type;
        },
        refused: (error) => {
          refusal ??= error;
        },
      });
    const probe = (base: typeof fetch) =>
      httpRangeSource(url, {
        fetch: fetcherOver(base),
        blockSize: options.blockSize ?? DEFAULTS.blockSize,
        ...(options.signal === undefined ? {} : { signal: options.signal }),
      });
    const base = options.fetch ?? fetch;
    const inner = await probe(base)
      // A ranged request the browser can't send or read (a site that refuses the permission check
      // a Range header needs, or doesn't expose Content-Range) fails at the network level, where
      // a plain GET may still work: the whole file, as for a server that ignores Range.
      .catch((e: unknown) =>
        isNetworkFailure(e, options.signal) && refusal === undefined ? probe(withoutRange(base)) : Promise.reject(e),
      )
      .catch((e: unknown) => {
        // A stream cut off mid-body is reported to the reader of the response as the browser
        // likes, so its own reason, kept by `refused`, comes first.
        throw refusal ?? unwrapCause(e);
      });
    source = new HttpRangeByteSource(inner, options);
    source.#loaded = received;
    // The probe's answer was the file: httpRangeSource holds it, and this reads it back once.
    if (whole) source.#whole = await inner.read(0, inner.size);
    // The probe was the file's tail: its start comes from the first block, which the cache keeps
    // for the first read a reader makes.
    if (source.#whole === undefined) await source.fill([[0, Math.min(HEADER_WINDOW, source.size)]], options.signal);
    const start = source.readSync(0, Math.min(HEADER_WINDOW, source.size));
    if (start === undefined) throw new Error("the file's first block was not kept after it was fetched");
    if (!hasPdfHeader(start)) throw notPdf(isWebPage(contentType) ? "web-page" : "no-header", contentType);
    source.#progress();
    return source;
  }

  /** The whole file, when the server sent it whole (then every read is answered from it). */
  get whole(): Uint8Array | undefined {
    return this.#whole;
  }

  /** Bytes received from the network so far (the probe's included), re-fetches of evicted blocks too. */
  get loaded(): number {
    return this.#loaded;
  }

  /** The `length` bytes at `offset` if every block is cached, else undefined (`RenderSource`). */
  readSync(offset: number, length: number): Uint8Array | undefined {
    const end = Math.min(this.size, offset + length);
    if (offset < 0 || end < offset) return undefined;
    if (this.#whole !== undefined) return this.#whole.subarray(offset, end);
    const first = Math.floor(offset / this.blockSize);
    const last = Math.floor((end - 1) / this.blockSize);
    if (end === offset) return new Uint8Array();
    if (first === last) {
      const block = this.#touch(first);
      if (block === undefined) return undefined;
      const at = first * this.blockSize;
      return block.subarray(offset - at, end - at);
    }
    const out = new Uint8Array(end - offset);
    for (let index = first; index <= last; index++) {
      const block = this.#touch(index);
      if (block === undefined) return undefined;
      const at = index * this.blockSize;
      const from = Math.max(offset, at) - at;
      const to = Math.min(end, at + block.length) - at;
      out.set(block.subarray(from, to), at + from - offset);
    }
    return out;
  }

  /**
   * Fetches the blocks `ranges` touch (and the readahead after each) that aren't cached: the
   * ranges of a render backend's `data-pending`.
   */
  async fill(ranges: readonly ByteRange[], signal?: AbortSignal): Promise<void> {
    if (this.#whole !== undefined) return;
    const wanted = this.#blocksFor(ranges);
    const waits: Promise<void>[] = [];
    let run: number[] = [];
    const flush = () => {
      if (run.length > 0) waits.push(this.#fetchRun(run, signal));
      run = [];
    };
    for (const index of wanted) {
      const pending = this.#inFlight.get(index);
      if (pending !== undefined || this.#blocks.has(index)) {
        flush();
        if (pending !== undefined) waits.push(pending);
        continue;
      }
      if (run.length > 0 && run[run.length - 1] !== index - 1) flush();
      run.push(index);
    }
    flush();
    await Promise.all(waits);
    // Keep what this fill asked for: evicting it now would make the caller miss again.
    this.#evict(new Set(wanted));
  }

  /** The blocks `ranges` touch, with the readahead after each, in order and once each. */
  #blocksFor(ranges: readonly ByteRange[]): number[] {
    const wanted = new Set<number>();
    const lastBlock = Math.max(0, Math.ceil(this.size / this.blockSize) - 1);
    for (const [offset, length] of ranges) {
      if (length <= 0) continue;
      const first = Math.floor(offset / this.blockSize);
      const last = Math.min(lastBlock, Math.floor((offset + length - 1) / this.blockSize) + this.#readahead);
      for (let index = first; index <= last; index++) wanted.add(index);
    }
    return [...wanted].sort((a, b) => a - b);
  }

  /** `RangeSource.read`: fills, then reads from the cache. */
  async read(offset: number, length: number, options?: { readonly signal?: AbortSignal }): Promise<Uint8Array> {
    const cached = this.readSync(offset, length);
    if (cached !== undefined && cached.length === length) return cached.slice();
    await this.fill([[offset, length]], options?.signal);
    const bytes = this.readSync(offset, length);
    if (bytes === undefined) throw new Error("a range read missed blocks it had just fetched");
    return bytes.slice();
  }

  /** Fetches the consecutive blocks `run` in one request. */
  #fetchRun(run: readonly number[], signal: AbortSignal | undefined): Promise<void> {
    const first = run[0] ?? 0;
    const last = run[run.length - 1] ?? first;
    const start = first * this.blockSize;
    const end = Math.min(this.size, (last + 1) * this.blockSize);
    const fetching = this.#inner.read(start, end - start, signal === undefined ? {} : { signal }).then(
      (bytes) => {
        for (const index of run) {
          const at = index * this.blockSize - start;
          this.#store(index, bytes.slice(at, Math.min(bytes.length, at + this.blockSize)));
        }
        this.#progress();
      },
      (e: unknown) => {
        throw unwrapCause(e);
      },
    );
    const done = fetching.finally(() => {
      for (const index of run) if (this.#inFlight.get(index) === done) this.#inFlight.delete(index);
    });
    for (const index of run) this.#inFlight.set(index, done);
    return done;
  }

  #store(index: number, block: Uint8Array): void {
    const old = this.#blocks.get(index);
    if (old !== undefined) this.#cached -= old.length;
    this.#blocks.delete(index);
    this.#blocks.set(index, block);
    this.#cached += block.length;
  }

  /** Block `index`, marked as used now; undefined when it isn't cached. */
  #touch(index: number): Uint8Array | undefined {
    const block = this.#blocks.get(index);
    if (block !== undefined) {
      this.#blocks.delete(index);
      this.#blocks.set(index, block);
    }
    return block;
  }

  /** Drops the least recently used blocks over the budget, never one in `keep`. */
  #evict(keep: ReadonlySet<number>): void {
    for (const [index, block] of this.#blocks) {
      if (this.#cached <= this.#cacheBytes) return;
      if (keep.has(index)) continue;
      this.#blocks.delete(index);
      this.#cached -= block.length;
    }
  }

  #progress(): void {
    this.#onProgress?.({ loaded: this.#loaded, total: this.size });
  }
}
