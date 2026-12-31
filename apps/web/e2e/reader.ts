// What both browser suites check, wherever the reader is served: the e2e suite against `wrangler
// dev` (reader.e2e.test.ts) and the smoke test against a deployed preview, staging or production
// (smoke.test.ts). ADR 0011 §4's headers, a page load that records CSP violations and requests to
// other origins, and the checks that a file opened cleanly.

import { readFileSync } from "node:fs";
import axe from "axe-core";
import { type Browser, errors, type Locator, type Page } from "playwright";
import { expect } from "vitest";
import { BROWSER } from "./browser.ts";

/**
 * `expect.poll` with 30 s rather than 1 s, for what waits on the worker reading a document's
 * comment threads, which a busy machine takes longer than a second over.
 */
export function soon<T>(read: () => T): ReturnType<typeof expect.poll<T>> {
  return expect.poll(read, { timeout: 30_000 });
}

/** The test corpus, whose hello.pdf both suites open. */
const CORPUS = new URL("../../../fixtures/corpus/", import.meta.url);

/** ADR 0011 §4's headers, exactly, on every response. */
const HEADERS: Record<string, string> = {
  "content-security-policy":
    "default-src 'none'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self'; img-src 'self' blob: data:; font-src 'self'; connect-src 'self' https:; worker-src 'self'; manifest-src 'self'; frame-src 'self'; frame-ancestors 'self'; base-uri 'none'; form-action 'none'; object-src 'none'; upgrade-insecure-requests",
  "referrer-policy": "no-referrer",
  "permissions-policy":
    "camera=(), microphone=(), geolocation=(), payment=(), usb=(), serial=(), hid=(), bluetooth=(), browsing-topics=(), clipboard-read=(), clipboard-write=(self)",
  "strict-transport-security": "max-age=63072000; includeSubDomains",
  "x-content-type-options": "nosniff",
  "x-frame-options": "SAMEORIGIN",
  "cross-origin-resource-policy": "same-origin",
};
/** HTML is revalidated on every load, so a release reaches the next load. */
export const HTML_CACHE = "public, max-age=0, must-revalidate";
/** Vite's hashed files under /assets/ never change. */
export const ASSET_CACHE = "public, max-age=31536000, immutable";

/** The More menu's submenus, by name, and what each holds. */
export type MoreSubmenu =
  /** Rotate page right and left. */
  | "Pages"
  /** Sanitise document…, Redact…, Protect document… and Inspect objects. */
  | "Protect"
  /** Document properties…, Open another file… and Install Lamina PDF…. */
  | "More file actions"
  /** Keyboard shortcuts, What Lamina PDF can do and Privacy. */
  | "Help";

/**
 * Chooses `name` from the top bar's More menu, where View settings, Reader mode, Reader settings
 * and the Link tool are; through its submenu `within` when the item is in one. More fills in as the
 * later parts load, and an item arriving above an open submenu moves it from under the pointer and
 * closes it (#1097), so More is opened again until the click lands.
 */
export async function fromMore(page: Page, name: string | RegExp, within?: MoreSubmenu): Promise<void> {
  await expect
    .poll(() => choseFromMore(page, name, within), { timeout: 30_000, message: `More has no ${String(name)}` })
    .toBe(true);
}

/** Clicks `name` in More, or closes More again and says it couldn't. */
async function choseFromMore(page: Page, name: string | RegExp, within?: MoreSubmenu): Promise<boolean> {
  const patience = { timeout: 2_000 };
  await page.getByRole("button", { name: "More" }).first().click();
  try {
    if (within !== undefined) await page.getByRole("menuitem", { name: within, exact: true }).click(patience);
    await page.getByRole("menuitem", { name }).click(patience);
    return true;
  } catch (error) {
    if (!(error instanceof errors.TimeoutError)) throw error;
    await closeMenus(page);
    return false;
  }
}

/**
 * Chooses `name` from More › Protect once More has every item. More fills in as the later parts
 * load: Pages ▸ and the items around it arrive above Protect ▸, and the edit items join Protect ▸,
 * in either order. One arriving while Protect ▸ is open moves it from under the pointer, which then
 * opens another row and closes Protect ▸, so More is opened again until it has Pages ▸ and
 * Protect ▸ has Sanitise document….
 */
export async function fromProtect(page: Page, name: string): Promise<void> {
  await expect.poll(() => protectWhenWhole(page), { timeout: 30_000 }).toBe(true);
  await page.getByRole("menuitem", { name }).click();
}

/** Opens More › Protect when More has every item, or closes More again and says it hadn't. */
async function protectWhenWhole(page: Page): Promise<boolean> {
  await page.getByRole("button", { name: "More" }).first().click();
  await page.getByRole("menu", { name: "More" }).waitFor();
  if (await page.getByRole("menuitem", { name: "Pages", exact: true }).isVisible()) {
    await page.getByRole("menuitem", { name: "Protect", exact: true }).click();
    const sanitise = page.getByRole("menuitem", { name: "Sanitise document…" });
    const whole = await sanitise.waitFor({ timeout: 2_000 }).then(
      () => true,
      () => false,
    );
    if (whole) return true;
  }
  await closeMenus(page);
  return false;
}

/** Closes every open menu: Escape closes one at a time, the submenu first. */
async function closeMenus(page: Page): Promise<void> {
  for (let open = await page.getByRole("menu").count(); open > 0; open -= 1) await page.keyboard.press("Escape");
}

/** Fails unless `response` carries every one of ADR 0011 §4's headers with its exact value. */
export function expectHeaders(response: Response): void {
  for (const [name, value] of Object.entries(HEADERS)) expect(response.headers.get(name), name).toBe(value);
}

/** `GET path` from `origin` without following redirects. */
export function get(origin: string, path: string): Promise<Response> {
  return fetch(new URL(path, origin), { redirect: "manual" });
}

/** A loaded page with its CSP violations and its requests to other origins recorded. */
export interface Watched {
  readonly page: Page;
  /** CSP violations so far. */
  violations(): Promise<string[]>;
  /** Requests to an origin other than the app's. */
  readonly foreign: string[];
  /**
   * The page's and its workers' console errors and warnings and its uncaught errors, newest last:
   * what {@link stuck} reports when a wait times out.
   */
  readonly log: string[];
}

/** How many console lines {@link stuck} reports. */
const LOG_TAIL = 40;

/**
 * Runs `wait`; when it throws (a locator's timeout), throws instead an error that also says what
 * the reader showed: its title, phase-bearing parts (the viewer's box, the top bar, any dialog),
 * what it last said and the page's last console errors. A failure that happens only on CI then
 * says where the reader stopped, which a bare timeout doesn't.
 */
export async function stuck<T>(watched: Watched, step: string, wait: () => Promise<T>): Promise<T> {
  try {
    return await wait();
  } catch (error) {
    const shown = await watched.page
      .evaluate(() => {
        const text = (selector: string) =>
          Array.from(document.querySelectorAll(selector), (e) => (e.textContent ?? "").trim().slice(0, 200));
        const viewer = document.querySelector(".web-viewer");
        return {
          title: document.title,
          hash: location.hash.slice(0, 120),
          viewer:
            viewer === null
              ? "absent"
              : `hidden=${viewer.hasAttribute("hidden")} covered=${viewer.hasAttribute("data-covered")} canvases=${viewer.querySelectorAll("canvas").length}`,
          headings: text("h1, h2"),
          dialogs: text('[role="dialog"], [role="alertdialog"]'),
          said: text("[aria-live]"),
          status: text('[role="status"], [role="alert"], .paper-top-bar-save-state'),
        };
      })
      .catch((e: unknown) => ({ unreadable: String(e) }));
    const log = watched.log.slice(-LOG_TAIL);
    const detail = JSON.stringify({ shown, log }, null, 2);
    throw new Error(`${step}: ${error instanceof Error ? error.message : String(error)}\nthe page: ${detail}`, {
      cause: error,
    });
  }
}

/** An init script (runs before the page's own) and its argument. */
export interface InitScript {
  readonly script: (arg: number[]) => void;
  readonly arg: number[];
}

/**
 * Opens the app at `path` on `origin` in a new page of `browser`, after `init`, until its home
 * screen shows (unless `options.home` is false). `options` are otherwise the page's: the e2e
 * suite's local server needs `ignoreHTTPSErrors` for its self-signed certificate, while a
 * deployed reader's certificate is checked; a device profile (`devices["iPhone 15"]`) gives the
 * page a phone's viewport, touch and user agent.
 */
export async function load(
  browser: Browser,
  origin: string,
  path = "/",
  init?: InitScript,
  options: Parameters<Browser["newPage"]>[0] & { home?: boolean } = {},
): Promise<Watched> {
  const { home = true, ...pageOptions } = options;
  const page = await browser.newPage(pageOptions);
  const foreign: string[] = [];
  const log: string[] = [];
  const at = () => new Date().toISOString().slice(11, 23);
  page.on("console", (message) => {
    if (message.type() === "error" || message.type() === "warning")
      log.push(`${at()} console.${message.type()}: ${message.text().slice(0, 500)}`);
  });
  page.on("pageerror", (error) => log.push(`${at()} pageerror: ${error.message.slice(0, 500)}`));
  page.on("crash", () => log.push(`${at()} the page crashed`));
  page.on("worker", (worker) => {
    log.push(`${at()} worker started: ${worker.url().slice(-80)}`);
    worker.on("close", () => log.push(`${at()} worker closed: ${worker.url().slice(-80)}`));
  });
  page.on("request", (request) => {
    const url = new URL(request.url());
    if (url.protocol.startsWith("http") && url.origin !== new URL(origin).origin) foreign.push(url.href);
  });
  await page.addInitScript(() => {
    const seen: { text: string; target: string; at: string }[] = [];
    Object.assign(window, { cspViolations: seen });
    document.addEventListener("securitypolicyviolation", (e) =>
      seen.push({
        text: `${e.violatedDirective} ${e.blockedURI}`,
        target: e.target instanceof Element ? e.target.tagName : "",
        at: `${e.sourceFile}:${e.lineNumber}:${e.columnNumber}`,
      }),
    );
  });
  if (init !== undefined) await page.addInitScript(init.script, init.arg);
  await page.goto(new URL(path, origin).href);
  // A `#url=` link opens a remote file at once, so its page may never show the home screen.
  if (home) await page.getByRole("heading", { name: "Open a PDF" }).waitFor();
  return {
    page,
    foreign,
    log,
    violations: async () => {
      const seen = await page.evaluate(
        () => (window as unknown as { cspViolations: { text: string; target: string; at: string }[] }).cspViolations,
      );
      if (BROWSER !== "webkit") return seen.map((v) => v.text);
      // Playwright's WebKit reports every native <select> as a refused inline style
      // (@laminapdf/test-utils/webkit-select explains it). Here the selects are made by script and
      // gone before the check, so instead of counting them this matches each report to the
      // script's `createElement("select")`; those are left out, and everything else must be clean.
      const sources = new Map<string, boolean>();
      for (const { at } of seen) if (!sources.has(at)) sources.set(at, await createsSelect(page, at));
      return seen.filter((v) => !sources.get(v.at)).map((v) => v.text);
    },
  };
}

/**
 * The button of the select labelled `field` in `scope`. React Aria names it by the chosen option
 * and then the label ("Custom Preset"), so the name ends with the label; `getByLabel` would also
 * find the hidden native select React Aria keeps for autofill.
 */
export function selectButton(scope: Page | Locator, field: string): Locator {
  const literally = field.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  // Only a select's button opens a listbox, so a plain button whose name ends the same is left out.
  return scope
    .getByRole("button", { name: new RegExp(`(^|\\s)${literally}$`) })
    .and(scope.locator('[aria-haspopup="listbox"]'));
}

/**
 * Opens the select labelled `field` in `scope` and clicks the option named `option`, as a person
 * does: Playwright's `selectOption()` works only on a native select, and Lamina draws its own.
 */
export async function selectOption(scope: Page | Locator, field: string, option: string | RegExp): Promise<void> {
  await selectButton(scope, field).click();
  const page = "page" in scope ? scope.page() : scope;
  // The open list is modal, so the page's other options are hidden from this query.
  await page.getByRole("option", { name: option, exact: true }).click();
}

/** Without showOpenFilePicker the platform falls back to the file input, in every engine. */
export const WITHOUT_PICKER: InitScript = {
  script: () => Reflect.deleteProperty(window, "showOpenFilePicker"),
  arg: [],
};

/**
 * Attaches a catch to an event wait, so it can't fail the run on its own: every `waitForEvent` in
 * this suite goes through here (`started(page.waitForEvent("download"))`), started before the
 * action that fires the event. A try that fails before awaiting its wait leaves it pending, and its
 * timeout 30 s later was an unhandled rejection that failed the whole browser job after the retry
 * had passed (#1077). A test that awaits the returned promise still gets the timeout.
 */
export function started<T>(wait: Promise<T>): Promise<T> {
  wait.catch(() => undefined);
  return wait;
}

/**
 * Waits until nothing on the page is moving: a dialog's entrance, a menu's exit, a toast. Endless
 * animations (a spinner) don't count, since they never finish. Wait for what moves to be in the
 * page first: an entrance that starts a frame later isn't seen.
 */
export async function still(page: Page): Promise<void> {
  await expect
    .poll(() =>
      page.evaluate(
        () =>
          document
            .getAnimations()
            .filter(
              (a) =>
                a.playState === "running" &&
                a.effect !== null &&
                a.effect.getComputedTiming().iterations !== Number.POSITIVE_INFINITY,
            ).length,
      ),
    )
    .toBe(0);
}

/**
 * Waits until `read` gives the same answer twice in a row, `interval` ms apart: for what settles
 * without an animation to wait on, as a page refitting to the room the panels leave it.
 */
export async function heldStill(
  read: () => Promise<unknown>,
  { interval = 100, timeout = 20_000 }: { interval?: number; timeout?: number } = {},
): Promise<void> {
  let last: string | undefined;
  await expect
    .poll(
      async () => {
        const now = JSON.stringify(await read());
        const same = now === last;
        last = now;
        return same;
      },
      { interval, timeout },
    )
    .toBe(true);
}

/**
 * Presses with `press` until `shown` shows, giving each press 2 s to be answered: a page's objects
 * are read in the background once it opens and after each edit, and a press before that picks
 * nothing. Pressing again at once could press what the first press picked, and start editing it.
 */
export async function pressUntil(press: () => Promise<void>, shown: Locator): Promise<void> {
  await expect
    .poll(
      async () => {
        await press();
        return shown.waitFor({ timeout: 2_000 }).then(
          () => true,
          () => false,
        );
      },
      { timeout: 30_000, interval: 100 },
    )
    .toBe(true);
}

/** Chooses corpus file `name` with Choose a file, on a page loaded with {@link WITHOUT_PICKER}. */
export async function chooseFile({ page }: Watched, name: string): Promise<void> {
  const chooser = started(page.waitForEvent("filechooser"));
  await page.getByRole("button", { name: "Choose a file" }).click();
  await (await chooser).setFiles(new URL(name, CORPUS).pathname);
}

/** Waits for the viewer's first canvas and the window title that names `fileName`. */
export async function opened(watched: Watched, fileName: string): Promise<void> {
  const { page } = watched;
  await stuck(watched, `opening ${fileName}`, () => page.locator(".web-viewer canvas").first().waitFor());
  // The title follows the first canvas by a render, which a loaded runner can stretch past the
  // poll's default second (#404).
  await expect.poll(() => page.title(), { timeout: 15_000 }).toBe(`${fileName} · Lamina PDF`);
}

/** The page made no CSP violation and asked no other origin for anything; then it closes. */
export async function clean(watched: Watched): Promise<void> {
  expect(await watched.violations()).toEqual([]);
  expect(watched.foreign).toEqual([]);
  await watched.page.close();
}

/** Corpus file `name`'s bytes, as an array a page can take. */
export const bytes = (name: string): number[] => [...readFileSync(new URL(name, CORPUS))];

/**
 * Waits for the page's finite animations to end, a view transition's included (a cancelled one
 * rejects, and counts as ended): until then an overlay is faint and a view transition takes every
 * hit on the page. Two frames first, as an animation may start a frame after what caused it.
 */
export async function settled(page: Page): Promise<void> {
  await page.evaluate(async () => {
    for (let i = 0; i < 2; i++) await new Promise(requestAnimationFrame);
    const ending = document
      .getAnimations()
      .filter((a) => a.effect?.getComputedTiming().endTime !== Number.POSITIVE_INFINITY);
    await Promise.all(ending.map((a) => a.finished.catch(() => undefined)));
  });
}

/** axe's serious and critical violations on the page now, as `id: targets`, without the rules `off`. */
export async function serious(page: Page, off: readonly string[] = []): Promise<string[]> {
  // Overlays fade in: axe measures contrast once they have.
  await settled(page);
  await page.evaluate(axe.source);
  return page.evaluate(async (off) => {
    /** How much of a node's markup a failure shows: enough to tell which node it is. */
    const MARKUP_SHOWN = 160;
    /** The messages of a node's failed checks, each with the markup of the nodes it names. */
    const why = (node: axe.NodeResult) =>
      [...node.any, ...node.all, ...node.none]
        .map((check) =>
          [check.message, ...(check.relatedNodes ?? []).map((r) => r.html.slice(0, MARKUP_SHOWN))].join(" | "),
        )
        .join("; ");
    const run = (window as unknown as { axe: typeof axe }).axe;
    const result = await run.run(document, {
      runOnly: { type: "tag", values: ["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"] },
      rules: Object.fromEntries(off.map((id) => [id, { enabled: false }])),
    });
    return (
      result.violations
        .filter((v) => v.impact === "serious" || v.impact === "critical")
        // Each node with the start of its markup (a React Aria ID alone names nothing in a CI log),
        // and why it failed with the nodes axe blames beside it: a rare failure can't be rerun to ask.
        .map(
          (v) =>
            `${v.id}: ${v.nodes.map((n) => `${n.target.join(" ")} ${n.html.slice(0, MARKUP_SHOWN)} (${why(n)})`).join(", ")}`,
        )
    );
  }, off);
}

/** Whether script position `at` (`url:line:column`) is a `createElement("select")` call. */
async function createsSelect(page: Page, at: string): Promise<boolean> {
  const m = /^(.*):(\d+):(\d+)$/.exec(at);
  if (m === null || !(m[1] ?? "").startsWith("http")) return false;
  const [, url = "", line, column] = m;
  // Through Playwright's own request context, so the page and its watchers see no extra request.
  const source = await (await page.request.get(url, { ignoreHTTPSErrors: true })).text();
  const text = source.split("\n")[Number(line) - 1] ?? "";
  const col = Number(column) - 1;
  return text.slice(0, col).endsWith("createElement") && /^\(\s*[`'"]select[`'"]/.test(text.slice(col));
}
