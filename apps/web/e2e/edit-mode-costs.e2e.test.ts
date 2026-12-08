// What one edit in Edit mode costs the reader (todo E19a), counted rather than timed, so the PR lane
// can hold it (ADR 0018 tier 11: no gate on a duration). A rectangle is drawn on page 1 of a
// 30-page file, once straight after the file opens and once after the view has scrolled through
// it, and the page counts what the edit set off until the worker has been quiet for a while: the
// calls the page sent the document worker, by method, and React's commits and the renders of the
// reader's root component. The counts are today's; each todo of round E19 that lowers one changes
// it here, with the reason.

import { Builder } from "@laminapdf/sdk";
import type { Browser, Page } from "playwright";
import { afterAll, beforeAll, describe, expect, inject, it } from "vitest";
import { launch } from "./browser.ts";
import { clean, load, type Watched } from "./reader.ts";

const origin = inject("origin");
let browser: Browser;

/** The file's page count: enough that a scroll reads many more pages than the one edited. */
const PAGES = 30;
/** US Letter's width in points. */
const WIDTH = 612;
/**
 * How long the worker must be quiet before an edit counts as settled, in ms: longer than Edit
 * mode's 800 ms wait before it reads the objects the file drew (READ_AFTER_MS in
 * packages/content/src/controller.ts), so those reads are counted too.
 */
const QUIET_MS = 1500;

/** `PAGES` US Letter pages, each with a filled box near its top: something on every page to read. */
function pages(): Buffer {
  using b = new Builder();
  for (let i = 0; i < PAGES; i++) {
    const page = b.page("Letter");
    page
      .surface()
      .fillColor([0.2, 0.4, 0.6])
      .path((p) => p.rect([72, 72, 200, 40]))
      .fill();
    page.finish();
  }
  using doc = b.finish();
  return Buffer.from(doc.save());
}

/** What the page counts, as the init script below keeps it on `globalThis.__editCosts`. */
interface Costs {
  /** The worker calls sent since `mark()`, by method. */
  readonly calls: Record<string, number>;
  /** React's commits since `mark()`. */
  readonly commits: number;
  /** The commits since `mark()` in which the reader's root component (`App`) rendered. */
  readonly appRenders: number;
}

/** What the init script puts on `globalThis`, for the test to call through `page.evaluate`. */
interface EditCostsProbe {
  /** Starts counting from now. */
  mark(): void;
  /** What was counted since the last `mark()`. */
  read(): Costs;
  /** Resolves once no worker call is open and none was sent or answered for `quietMs`. */
  settled(quietMs: number): Promise<void>;
}

declare global {
  var __editCosts: EditCostsProbe;
}

/**
 * Runs in the page before the reader's own code: wraps `Worker` so every call to a worker and every
 * answer is seen, and stands in for React DevTools' hook, which React calls on every commit, also in
 * a production build. The reader's root component is found by its props (`engine`, `platform`,
 * `updates`), which minification keeps. A function component's fiber carries React's PerformedWork
 * flag (1) after a commit in which it rendered, as React DevTools reads it.
 */
function instrument(): void {
  const calls: { readonly method: string; readonly at: number }[] = [];
  const open = new Set<number>();
  let lastActivity = performance.now();
  let commits = 0;
  let appRenders = 0;
  let since = { calls: 0, commits: 0, appRenders: 0 };
  const NativeWorker = window.Worker;
  class CountingWorker extends NativeWorker {
    constructor(url: string | URL, options?: WorkerOptions) {
      super(url, options);
      this.addEventListener("message", (event: MessageEvent<{ kind?: string; id?: number }>) => {
        if (event.data?.kind !== "result" || event.data.id === undefined) return;
        open.delete(event.data.id);
        lastActivity = performance.now();
      });
    }
    // One signature for both of Worker's: (message, transfer) and (message, options).
    override postMessage(message: unknown, transferOrOptions?: Transferable[] | StructuredSerializeOptions): void {
      const call = message as { kind?: string; id?: number; method?: string };
      if (call?.kind === "call" && call.id !== undefined && call.method !== undefined) {
        calls.push({ method: call.method, at: performance.now() });
        open.add(call.id);
        lastActivity = performance.now();
      }
      if (Array.isArray(transferOrOptions)) super.postMessage(message, transferOrOptions);
      else super.postMessage(message, transferOrOptions);
    }
  }
  window.Worker = CountingWorker;
  type Fiber = { child: Fiber | null; alternate: Fiber | null; flags: number; memoizedProps: unknown };
  const isApp = (fiber: Fiber) => {
    const props = fiber.memoizedProps as Record<string, unknown> | null;
    return props !== null && typeof props === "object" && "engine" in props && "updates" in props;
  };
  const PERFORMED_WORK = 1;
  Reflect.set(window, "__REACT_DEVTOOLS_GLOBAL_HOOK__", {
    supportsFiber: true,
    isDisabled: false,
    renderers: new Map(),
    inject: () => 1,
    checkDCE: () => undefined,
    onCommitFiberRoot: (_id: number, root: { current: Fiber }) => {
      commits += 1;
      for (let fiber = root.current.child; fiber !== null; fiber = fiber.child) {
        if (!isApp(fiber)) continue;
        if (fiber.alternate !== null && (fiber.flags & PERFORMED_WORK) === PERFORMED_WORK) appRenders += 1;
        break;
      }
    },
    onCommitFiberUnmount: () => undefined,
    onPostCommitFiberRoot: () => undefined,
  });
  const probe: EditCostsProbe = {
    mark: () => {
      since = { calls: calls.length, commits, appRenders };
    },
    read: () => {
      const byMethod: Record<string, number> = {};
      for (const { method } of calls.slice(since.calls)) byMethod[method] = (byMethod[method] ?? 0) + 1;
      return { calls: byMethod, commits: commits - since.commits, appRenders: appRenders - since.appRenders };
    },
    settled: (quietMs) =>
      new Promise<void>((resolve) => {
        const check = () => {
          if (open.size === 0 && performance.now() - lastActivity >= quietMs) resolve();
          else setTimeout(check, 100);
        };
        check();
      }),
  };
  globalThis.__editCosts = probe;
}

/** The reader with the 30-page file open in Edit mode, counting. */
async function editing(): Promise<Watched> {
  const watched = await load(
    browser,
    origin,
    "/",
    { script: instrument, arg: [] },
    { ignoreHTTPSErrors: true, viewport: { width: 1400, height: 1000 } },
  );
  const { page } = watched;
  const chooser = page.waitForEvent("filechooser");
  await page.getByRole("button", { name: "Choose a file" }).click();
  await (await chooser).setFiles({ name: "thirty.pdf", mimeType: "application/pdf", buffer: pages() });
  await page.locator(".web-viewer canvas").first().waitFor({ timeout: 30_000 });
  await page.getByRole("button", { name: "Edit", exact: true }).click();
  await page.getByRole("toolbar", { name: "Edit tools" }).waitFor();
  await settled(page);
  return watched;
}

/** Waits until the worker has been quiet for `QUIET_MS`. */
const settled = (page: Page) => page.evaluate((quietMs) => globalThis.__editCosts.settled(quietMs), QUIET_MS);

/**
 * Draws a rectangle on page `index` (zero-based) by a drag, and counts what it set off until the
 * worker settles: the edit itself, its redraw and every read that follows it.
 */
async function drawAndCount(page: Page, index: number, changes: number): Promise<Costs> {
  const sheet = page.locator(`.lamina-page[data-page-index="${index}"]`);
  await sheet.scrollIntoViewIfNeeded();
  await settled(page);
  const box = await sheet.boundingBox();
  if (box === null) throw new Error(`page ${index + 1} isn't shown`);
  const scale = box.width / WIDTH;
  const toolbar = page.getByRole("toolbar", { name: "Edit tools" });
  await toolbar.getByRole("button", { name: "Choose shape", exact: true }).click();
  await page.getByRole("menuitemradio", { name: "Rectangle" }).click();
  await page.evaluate(() => globalThis.__editCosts.mark());
  const from = { x: box.x + 300 * scale, y: box.y + 300 * scale };
  await page.mouse.move(from.x, from.y);
  await page.mouse.down();
  await page.mouse.move(from.x + 60 * scale, from.y + 40 * scale, { steps: 6 });
  await page.mouse.up();
  const text = changes === 1 ? "1 unsaved change" : `${changes} unsaved changes`;
  await expect.poll(() => page.locator(".paper-top-bar-save-state").textContent(), { timeout: 30_000 }).toBe(text);
  await settled(page);
  return page.evaluate(() => globalThis.__editCosts.read());
}

/** Scrolls the view through every page and back to the top, so Edit mode has read most of them. */
async function scrollThrough(page: Page): Promise<void> {
  for (let index = 0; index < PAGES; index += 3) {
    await page.locator(`.lamina-page[data-page-index="${index}"]`).scrollIntoViewIfNeeded();
    await settled(page);
  }
  await page.locator('.lamina-page[data-page-index="0"]').scrollIntoViewIfNeeded();
}

describe("what one edit in Edit mode costs", () => {
  beforeAll(async () => {
    browser = await launch();
  });

  afterAll(async () => {
    await browser.close();
  });

  it("counts the worker calls and React's renders one rectangle sets off, before and after a scroll through the file", async () => {
    const watched = await editing();
    const { page } = watched;
    const fresh = await drawAndCount(page, 0, 1);
    await scrollThrough(page);
    const scrolled = await drawAndCount(page, 0, 2);
    // The figures go to the log first, so a run that fails below still says what it measured.
    console.log(`E19a edit costs: ${JSON.stringify({ fresh, scrolled })}`);
    // The edit itself: one call, whatever was read before it.
    expect(fresh.calls.applyEdit).toBe(1);
    expect(scrolled.calls.applyEdit).toBe(1);
    // Today Edit mode reads the added objects of every page it has read, after every edit, and
    // then what the file drew on those pages: the more pages a person has looked at, the more an
    // edit costs. E19b makes it read the edited page only, and these become equal.
    expect(scrolled.calls.addedObjects ?? 0).toBeGreaterThan(fresh.calls.addedObjects ?? 0);
    expect(scrolled.calls.contentObjects ?? 0).toBeGreaterThan(fresh.calls.contentObjects ?? 0);
    // Today one edit renders the reader's root more than once. E19e makes it once at most.
    expect(fresh.appRenders).toBeGreaterThan(1);
    await clean(watched);
  });
});
