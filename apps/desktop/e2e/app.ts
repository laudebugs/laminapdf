// The desktop reader as the scenarios see it: open a fixture, read the view, wait for paint.
import { spawn } from "node:child_process";
import { join } from "node:path";
import { platform } from "node:process";
import type { ViewState } from "@laminapdf/viewer";
import { $, browser } from "@wdio/globals";
import { type ChainablePromiseElement, Key } from "webdriverio";
import { appBinary, root } from "./paths.ts";
import type { Paint } from "./probe/types.ts";

/** What the scenarios check of the view. */
export type View = Pick<ViewState, "pageCount" | "currentPage" | "percent" | "scrollTop">;

/** A file under the repository (`fixtures/`, or `target/fixtures/` for generated ones). */
export function fixture(...parts: string[]): string {
  return join(root, ...parts);
}

/**
 * The innermost element whose text contains `text`. (WebdriverIO's `*=` matches link text only.)
 */
export function withText(text: string): ChainablePromiseElement {
  return $(`//*[contains(text(), ${JSON.stringify(text)})]`);
}

/** Runs one of the app's commands as the webview would. */
export async function invoke(command: string, args: object = {}): Promise<unknown> {
  return browser.execute(
    (name, payload) => (globalThis as unknown as TauriGlobal).__TAURI__.core.invoke(name, payload),
    command,
    args,
  );
}

/** What the print started by `printToFile` ended with: the printed pages' sizes, or its error. */
type PrintResult = { readonly sizes: [number, number][] } | { readonly error: string };

/** A page's size in points, as `page_info` and `e2e_print_to_file` give it. */
export interface PageSize {
  readonly width: number;
  readonly height: number;
}

/** The shown document's pages, as the engine measures them. */
export async function pageSizes(): Promise<PageSize[]> {
  const doc = await browser.execute(() => globalThis.__laminaE2e?.doc());
  const pages = (await invoke("page_info", { doc })) as PageSize[];
  return pages.map(({ width, height }) => ({ width, height }));
}

/**
 * Prints the shown document to the PDF `path` through the native print path, with no dialog, and
 * returns the printed file's pages as the engine reads them back.
 */
export async function printToFile(path: string, timeout = 150_000): Promise<PageSize[]> {
  const doc = await browser.execute(() => globalThis.__laminaE2e?.doc());
  // A long print outlasts WebDriver's 30 s script timeout, and WebdriverIO would then send the
  // command again into the print still running. So the print starts here, and the result is polled.
  await browser.execute(
    (payload) => {
      const page = globalThis as unknown as TauriGlobal & { __laminaPrinted?: PrintResult | undefined };
      page.__laminaPrinted = undefined;
      page.__TAURI__.core.invoke("e2e_print_to_file", payload).then(
        (sizes) => {
          page.__laminaPrinted = { sizes: sizes as [number, number][] };
        },
        (error: unknown) => {
          page.__laminaPrinted = { error: JSON.stringify(error) };
        },
      );
    },
    { doc, path },
  );
  const result = await browser.waitUntil(
    () => browser.execute(() => (globalThis as unknown as { __laminaPrinted?: PrintResult }).__laminaPrinted ?? false),
    { timeout, interval: 500, timeoutMsg: `the print didn't finish within ${timeout} ms` },
  );
  if ("error" in result) throw new Error(`the print failed: ${result.error}`);
  const { sizes } = result;
  // The OS's PDF printer can take the foreground (Windows), and a window behind others may stop
  // drawing: bring it back, as the user's click on it would.
  await focusWindow();
  return sizes.map(([width, height]) => ({ width, height }));
}

/** Makes the next file dialog (Open, Locate…) pick `path`, which must be under the fixtures. */
export async function queuePick(path: string): Promise<void> {
  await invoke("e2e_queue_pick", { path });
}

/**
 * Opens `path` as a user does: Choose a file on the home screen, else File ▸ Open a file…. The e2e
 * build opens the queued path instead of showing the dialog. The menu item is chosen through
 * {@link menuClick}, not by pressing ⌘O or Ctrl+O: on macOS CI a synthetic key press sometimes
 * never reached the app (the window kept its one tab and nothing was drawn for 15 s; #740), and
 * nothing in the app told the scenario so. The accelerator itself isn't what these scenarios test.
 * @returns When the open began, on the app's clock.
 */
export async function open(path: string): Promise<number> {
  await queuePick(path);
  const since = await now();
  const choose = $("button=Choose a file");
  if (await choose.isExisting()) await choose.click();
  else await menuClick("cmd:file.open");
  return since;
}

/**
 * Opens `path` and waits until its first page is drawn sharp: a page drawn after the open, so the
 * document before it can't answer for it.
 * @returns When the open began, on the app's clock.
 */
export async function openAndWait(path: string, timeout = 15_000): Promise<number> {
  const since = await open(path);
  await waitForSharpSince(0, since, timeout);
  return since;
}

/**
 * Kills this window's engine as a crash would, and waits until a new one has reopened the
 * document. (A toast from an earlier restart may still be showing, so the scenarios can't wait
 * on the toast alone.)
 */
export async function killEngine(): Promise<void> {
  const before = await restarts();
  await invoke("debug_kill_engine");
  await browser.waitUntil(async () => (await restarts()) > before, {
    timeout: 20_000,
    timeoutMsg: "the engine didn't restart and reopen the document",
  });
}

/** `performance.now()` in the app's window. */
export async function now(): Promise<number> {
  return browser.execute(() => performance.now());
}

/** Every change of a page's render state since `since`. */
export async function paintsSince(since: number): Promise<readonly Paint[]> {
  return browser.execute((from) => globalThis.__laminaE2e?.paintsSince(from) ?? [], since);
}

/** Pixels of page `index` (0-based) that aren't blank paper, on the probe's sample grid. */
export async function inkedPixels(index: number): Promise<number> {
  return browser.execute((page) => globalThis.__laminaE2e?.inkedPixels(page) ?? 0, index);
}

/** Scrolls the view to its end. */
export async function scrollToEnd(): Promise<void> {
  await browser.execute(() => globalThis.__laminaE2e?.scrollToEnd());
}

/** Waits until page `index` (0-based) is drawn sharp. */
export async function waitForSharp(index: number, timeout = 15_000): Promise<void> {
  await browser.waitUntil(
    async () => (await browser.execute((page) => globalThis.__laminaE2e?.pages()[page], index)) === "sharp",
    { timeout, timeoutMsg: `page ${index + 1} was never drawn sharp` },
  );
}

/** Waits until page `index` is drawn sharp again after `since`, and returns when (the app's clock). */
export async function waitForSharpSince(index: number, since: number, timeout = 15_000): Promise<number> {
  let at = 0;
  try {
    await browser.waitUntil(
      async () => {
        const paint = (await paintsSince(since)).find((p) => p.page === index && p.state === "sharp");
        at = paint?.at ?? 0;
        return paint !== undefined;
      },
      { timeout, timeoutMsg: `page ${index + 1} wasn't drawn again` },
    );
  } catch (error) {
    throw new Error(`${String(error)}: ${await drawingState(since)}`);
  }
  return at;
}

/** What the window shows of its drawing, for a failure message; says so when the app doesn't answer. */
async function drawingState(since: number): Promise<string> {
  try {
    return await browser.execute((from) => {
      const probe = globalThis.__laminaE2e;
      return JSON.stringify({
        pages: probe?.pages(),
        paints: probe?.paintsSince(from).slice(-6),
        grid: globalThis.document.querySelector(".paper-page-tile") !== null,
        texts: [...globalThis.document.querySelectorAll('[role="status"], [role="alert"], [role="dialog"]')].map((e) =>
          (e.textContent ?? "").replace(/\s+/g, " ").trim().slice(0, 120),
        ),
      });
    }, since);
  } catch (error) {
    return `the app didn't answer (${String(error).slice(0, 120)})`;
  }
}

/**
 * Chooses `label` from the top bar's More menu, where View settings, Reader mode and Reader
 * settings are.
 */
export async function fromMore(label: string): Promise<void> {
  await $('button[aria-label="More"]').click();
  await $(`//*[@role="menuitem"][starts-with(normalize-space(.), "${label}")]`).click();
}

/** Chooses `label` from the top bar's zoom menu and waits until the view's zoom changes. */
export async function zoomOnce(label: "Zoom in" | "Zoom out"): Promise<void> {
  const { percent } = await view();
  await $('button[aria-label^="Zoom, "]').click();
  await $(`//*[@role="menuitem"][starts-with(normalize-space(.), "${label}")]`).click();
  await browser.waitUntil(async () => (await view()).percent !== percent, { timeoutMsg: `${label} didn't zoom` });
}

/**
 * Zooms out once and waits for the engine to answer new tiles and the current page to be sharp:
 * after a kill, only a restarted engine can. (After a restart that reopened the same file the
 * viewer keeps the pictures it has, so a page already drawn isn't drawn again by itself.)
 */
export async function drawsAfterZoomOut(): Promise<void> {
  const { currentPage } = await view();
  const before = await tilesDrawn();
  await zoomOnce("Zoom out");
  await browser.waitUntil(async () => (await tilesDrawn()) > before, { timeoutMsg: "the engine drew no tile" });
  await waitForSharp(currentPage);
}

/** The view's page count, current page (0-based), zoom and scroll, as the viewer reports them. */
export async function view(): Promise<View> {
  const state = await browser.execute((): View | undefined => {
    const v = globalThis.__laminaE2e?.view();
    return v === undefined
      ? undefined
      : { pageCount: v.pageCount, currentPage: v.currentPage, percent: v.percent, scrollTop: v.scrollTop };
  });
  if (state === undefined) throw new Error("no view: the e2e probe isn't loaded");
  return state;
}

/** Goes to page `number` (1-based) through the top bar's page field. */
export async function goToPage(number: number): Promise<void> {
  const field = $('input[aria-label="Page"]');
  await field.click();
  await field.setValue(String(number));
  await browser.keys("Enter");
}

async function tilesDrawn(): Promise<number> {
  return browser.execute(() => globalThis.__laminaE2e?.tilesDrawn() ?? 0);
}

export async function restarts(): Promise<number> {
  return browser.execute(() => globalThis.__laminaE2e?.restarts() ?? 0);
}

interface TauriGlobal {
  readonly __TAURI__: { readonly core: { invoke(command: string, args: object): Promise<unknown> } };
}

/**
 * Starts the app's binary a second time with `args`, as a double-click or "Open with" does on
 * Windows and Linux, and resolves with its exit code: the single-instance plugin hands the
 * arguments to the running app, and the second process exits at once.
 */
export function launchAgain(args: readonly string[]): Promise<number | null> {
  return new Promise((resolve, reject) => {
    const second = spawn(appBinary, args, { stdio: "ignore" });
    const timer = setTimeout(() => {
      second.kill();
      reject(new Error("the second launch didn't exit within 20 s: it may have opened a second app"));
    }, 20_000);
    second.once("error", reject);
    second.once("exit", (code) => {
      clearTimeout(timer);
      resolve(code);
    });
  });
}

/** Waits until the window shows a document of `pages` pages with its first page drawn sharp. */
export async function waitForDocument(pages: number, timeout = 20_000): Promise<void> {
  await browser.waitUntil(async () => (await view()).pageCount === pages, {
    timeout,
    timeoutMsg: `no ${pages}-page document opened`,
  });
  await waitForSharp(0, timeout);
}

/** The names in the recent files list, newest first, as the main process keeps it. */
export async function recentNames(): Promise<string[]> {
  const entries = (await invoke("recent_list")) as { name: string }[];
  return entries.map((entry) => entry.name);
}

/** Brings the window WebDriver is on to the front, as a click on it would. */
export async function focusWindow(): Promise<void> {
  await invoke("e2e_focus");
}

/** The native menus as they show now, one item a line (src-tauri/src/menu.rs's `render`). */
export async function menuSnapshot(): Promise<string> {
  return (await invoke("e2e_menu_snapshot")) as string;
}

/** Chooses the native menu item `id` (`cmd:view.zoom-in`, `recent:<id>`): WebDriver can't reach the OS's menus. */
export async function menuClick(id: string): Promise<void> {
  await invoke("e2e_menu_click", { id });
}

/**
 * Chooses menu item `id` and returns at once, without waiting for the choice to finish: for an
 * item that opens or closes a window, whose answer the embedded WebDriver server can lose as the
 * windows change, after which WebdriverIO would send the choice again into another window. The
 * page makes the choice a moment after this call answers: started at once, a new window could
 * open before the answer came back, and on WebKitGTK the answer was then lost all the same.
 */
export async function menuClickAndGo(id: string): Promise<void> {
  // The callback runs in the page, so the wait goes in as an argument.
  await browser.execute(
    (item, wait) => {
      setTimeout(() => {
        void (globalThis as unknown as TauriGlobal).__TAURI__.core.invoke("e2e_menu_click", { id: item });
      }, wait);
    },
    id,
    AFTER_THE_ANSWER_MS,
  );
}

/** How long the page waits before a step that changes the windows: long enough for the answer. */
export const AFTER_THE_ANSWER_MS = 100;

/** Waits until the menu snapshot matches `pattern`; returns the snapshot. */
export async function waitForMenus(pattern: RegExp, timeoutMsg: string): Promise<string> {
  let text = "";
  try {
    await browser.waitUntil(async () => {
      text = await menuSnapshot().catch((error: unknown) => `(no snapshot: ${String(error)})`);
      return pattern.test(text);
    });
  } catch {
    throw new Error(`${timeoutMsg}; the menus were:\n${text}`);
  }
  return text;
}

/** Runs the command palette's command named `title`: ⌘K or Ctrl+K, its title, its row. */
export async function runCommand(title: string): Promise<void> {
  await browser.keys([platform === "darwin" ? Key.Command : Key.Ctrl, "k"]);
  const input = $('input[role="combobox"]');
  await input.waitForExist();
  await input.setValue(title);
  // Enter runs the active row, which typing doesn't choose (↓ does), so click the command's row.
  await $(`//*[@role="option"][normalize-space(.) = "${title}" or .//*[normalize-space(.) = "${title}"]]`).click();
}

/** The window's tabs' names, in order; the strip shows from the first tab on. */
export async function tabNames(): Promise<string[]> {
  return browser.execute(() =>
    Array.from(globalThis.document.querySelectorAll('[role="tab"]'), (tab) => tab.textContent ?? ""),
  );
}

/** The shown tab's name, if the strip shows. */
export async function shownTab(): Promise<string | undefined> {
  const tab = $('[role="tab"][aria-selected="true"]');
  return (await tab.isExisting()) ? tab.getText() : undefined;
}

/**
 * Closes every tab with Cmd+W or Ctrl+W until the start screen shows, so a scenario starts as if
 * nothing were open (the scenarios share one app, and opening no longer replaces a document).
 */
export async function closeAll(): Promise<void> {
  await browser.keys("Escape");
  for (let presses = 0; presses < 40; presses++) {
    if (await $("button=Choose a file").isExisting()) return;
    await browser.keys([platform === "darwin" ? Key.Command : Key.Ctrl, "w"]);
    await browser.pause(150);
  }
  throw new Error("the window didn't go back to its start screen");
}

/**
 * Closes every tab, answering Close without saving for one with edits, so a scenario starts at the
 * start screen whatever the one before it left: the run closes the tabs before a file's first
 * scenario only.
 */
export async function closeEveryTab(): Promise<void> {
  await browser.keys(Key.Escape);
  for (let tries = 0; tries < 20; tries++) {
    if (await $("button=Choose a file").isExisting()) return;
    await menuClick("cmd:tab.close");
    const ask = $("[role=alertdialog]");
    if (await ask.isExisting()) await ask.$("button=Close without saving").click();
    await browser.pause(150);
  }
  throw new Error("the window didn't go back to its start screen");
}

/** Waits until the strip shows `name` as the shown tab. */
export async function waitForShown(name: string): Promise<void> {
  await browser.waitUntil(async () => (await shownTab()) === name, { timeoutMsg: `${name} isn't the shown tab` });
}

/** Moves the shown tab to a new window and switches to it; resolves to this window's handle. */
export async function moveToNewWindow(): Promise<string> {
  const here = await browser.getWindowHandle();
  const before = await browser.getWindowHandles();
  await runCommand("Move tab to new window");
  await browser.waitUntil(async () => (await browser.getWindowHandles()).length > before.length, {
    timeoutMsg: "no new window",
  });
  const added = (await browser.getWindowHandles()).find((handle) => !before.includes(handle));
  if (added === undefined) throw new Error("no new window handle");
  await browser.switchToWindow(added);
  return here;
}

/**
 * Opens Settings from the More menu, flips the switch labelled `label`, and closes it. The switch
 * is flipped with its input's own `click()`: the embedded WebDriver's clicks and keys are synthetic
 * events, which reach React's handlers (so buttons work) but never run a checkbox's built-in
 * toggle, which a person's click or Space does; `click()` runs it.
 */
export async function toggleSetting(label: string): Promise<void> {
  await openSetting(label);
  const input = settingSwitch(label);
  const was = await input.isSelected();
  await browser.execute((text) => {
    const found = [...globalThis.document.querySelectorAll("label")].find((l) => l.textContent?.includes(text));
    found?.querySelector<HTMLInputElement>('input[role="switch"]')?.click();
  }, label);
  await browser.waitUntil(async () => (await input.isSelected()) !== was, { timeoutMsg: `${label} didn't flip` });
  await browser.keys("Escape");
}

/** Whether the switch labelled `label` in Settings can't be changed now. */
export async function settingDisabled(label: string): Promise<boolean> {
  await openSetting(label);
  const disabled = (await settingSwitch(label).getAttribute("disabled")) !== null;
  await browser.keys("Escape");
  return disabled;
}

/** Whether the switch labelled `label` in Settings is on. */
export async function settingOn(label: string): Promise<boolean> {
  await openSetting(label);
  const on = await settingSwitch(label).isSelected();
  await browser.keys("Escape");
  return on;
}

/** Opens Settings and waits for the switch labelled `label`. */
async function openSetting(label: string): Promise<void> {
  await $('button[aria-label="More"]').click();
  await $('//*[@role="menuitem"][contains(., "Settings")]').click();
  await settingSwitch(label).waitForExist();
}

/** The switch labelled `label` in the open Settings dialog. */
function settingSwitch(label: string): ChainablePromiseElement {
  return $(`//label[contains(., "${label}")]//input[@role="switch"]`);
}

/**
 * Closes the window WebDriver is on and goes back to `handle`, once the closed one is gone: until
 * then it can still hold the keyboard, and a shortcut sent next goes to it.
 */
export async function closeWindowFor(handle: string): Promise<void> {
  const closing = await browser.getWindowHandle();
  await browser.closeWindow();
  await browser.waitUntil(async () => !(await browser.getWindowHandles()).includes(closing), {
    timeoutMsg: "the window didn't close",
  });
  await browser.switchToWindow(handle);
  // macOS can leave it in the background, where WebKit slows its work (a shortcut, an open).
  await focusWindow();
}

/**
 * Leaves the window the scenarios began in (`home`), alone and on its start screen. The window tests start
 * here so that each, and the retry of a failed attempt, opens its own files: an attempt that
 * failed leaves windows and documents open (an encrypted one unlocked), and a retry built on them
 * fails at once, hiding the first attempt's error behind its own.
 */
export async function startOver(home: string): Promise<void> {
  for (const handle of await browser.getWindowHandles()) {
    if (handle === home) continue;
    await browser.switchToWindow(handle);
    await closeWindowFor(home);
  }
  await browser.switchToWindow(home);
  await closeAll();
}

/**
 * Marks the button of the select labelled `field` inside an element matching `within` with
 * `data-e2e-select`, in the page, and says whether there is one. It skips scopes inside
 * `[data-exiting]`: a dialog that just closed stays in the page during its exit, ahead of the one
 * that replaced it. The button is matched by its label alone: its `aria-labelledby` also names the
 * chosen value, which could read the same as another select's label.
 */
function markSelect(within: string, field: string): Promise<boolean> {
  return browser.execute(
    (scope, name) => {
      const document = globalThis.document;
      for (const marked of document.querySelectorAll("[data-e2e-select]")) marked.removeAttribute("data-e2e-select");
      const scopes = [...document.querySelectorAll(scope)].filter((el) => el.closest("[data-exiting]") === null);
      const buttons = scopes.flatMap((el) => [...el.querySelectorAll('button[aria-haspopup="listbox"]')]);
      // A select with a visible label names its button by that label's id; one without (a table
      // cell's) by an aria-label on the button itself.
      const labelled = (button: Element) =>
        button.getAttribute("aria-label") === name ||
        (button.getAttribute("aria-labelledby") ?? "")
          .split(" ")
          .map((id) => document.getElementById(id))
          .some((el) => el !== null && !el.matches(".paper-select-value") && el.textContent === name);
      const button = buttons.find(labelled);
      button?.setAttribute("data-e2e-select", "");
      return button !== undefined;
    },
    within,
    field,
  );
}

/**
 * Opens the select labelled `field` inside `within` and waits for its own list, which it marks
 * `data-e2e-list`: the page can hold other lists (Organise's page grid, a list still fading out).
 * It marks the button first (`markSelect`), then presses it with the DOM's `click()`, as the
 * embedded WebDriver server clicks, which React Aria takes as a press.
 */
export async function openSelect(within: string, field: string): Promise<void> {
  if (!(await markSelect(within, field))) throw new Error(`no select labelled ${field} in ${within}`);
  await browser.execute(() => globalThis.document.querySelector<HTMLButtonElement>("[data-e2e-select]")?.click());
  await browser.waitUntil(markOpenList, { timeoutMsg: `the ${field} select didn't open` });
}

/**
 * Marks the list the marked select opened with `data-e2e-list`, found by the id its button's
 * `aria-controls` names, and says whether it is open.
 */
function markOpenList(): Promise<boolean> {
  return browser.execute(() => {
    const document = globalThis.document;
    for (const marked of document.querySelectorAll("[data-e2e-list]")) marked.removeAttribute("data-e2e-list");
    const id = document.querySelector("[data-e2e-select]")?.getAttribute("aria-controls");
    const overlay = id === null || id === undefined ? null : document.getElementById(id);
    const list = overlay?.matches('[role="listbox"]') ? overlay : overlay?.querySelector('[role="listbox"]');
    list?.setAttribute("data-e2e-list", "");
    return list !== null && list !== undefined;
  });
}

/** Clicks the option labelled `option` in the list `openSelect` opened. */
export async function clickOption(option: string): Promise<void> {
  const clicked = await browser.execute((name) => {
    const document = globalThis.document;
    const label = (o: Element) => document.getElementById(o.getAttribute("aria-labelledby") ?? "")?.textContent;
    const options = document.querySelectorAll<HTMLDivElement>('[data-e2e-list] [role="option"]');
    const found = [...options].find((o) => label(o) === name);
    found?.click();
    return found !== undefined;
  }, option);
  if (!clicked) throw new Error(`the open list has no option ${option}`);
}

/** Opens the select labelled `field` inside `within` and chooses `option`. */
export async function chooseOption(within: string, field: string, option: string): Promise<void> {
  await openSelect(within, field);
  await clickOption(option);
}

/**
 * The label of the option chosen in the select labelled `field` inside `within`, read from the
 * button `markSelect` marks; undefined when there is no such select.
 */
export async function chosenOption(within: string, field: string): Promise<string | undefined> {
  if (!(await markSelect(within, field))) return undefined;
  return browser.execute(
    () => globalThis.document.querySelector("[data-e2e-select] .paper-select-value")?.textContent ?? undefined,
  );
}
