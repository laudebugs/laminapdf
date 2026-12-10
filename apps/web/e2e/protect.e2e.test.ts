// Protect document… and Remove protection… (Paper G06), in this run's browser, with no file
// pickers, so every save is a download. A file is protected with an open password, a permissions
// password and limits, saved, and opened again with the right password (a wrong one fails); the
// status bar's security item opens the panel with how it is protected. A protected file's
// protection is removed, with and without the permissions password, and a wrong one changes
// nothing. A signed file's notice names its signature and Save a protected copy… leaves it as it
// is; a PDF/A file's notice says its claim goes. Throughout, the fixture passwords appear nowhere
// but in their own fields: not in the page's text or attributes, the console, a toast, a request,
// the browser's storage or the saved file. Each screen passes axe, and on a phone the dialog is a
// sheet. A file whose limits forbid changing its content and its pages refuses a drag, Delete and
// a reorder until its permissions password is given, which Enter the permissions password… takes.

import { mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { env } from "node:process";
import { Document, init } from "@laminapdf/sdk";
import type { Browser, Download, Locator, Page } from "playwright";
import { afterAll, beforeAll, describe, expect, inject, it } from "vitest";
import written from "../../../fixtures/encrypted/written/expected.json" with { type: "json" };
import { launch } from "./browser.ts";
import { clean, load, serious, started, still } from "./reader.ts";

/** The fixtures' passwords, read from their sidecars: no password is written in a test. */
const OPEN = written.files["r6-user.pdf"].password;
const OWNER = written.owner_password;

const origin = inject("origin");
/** Where screenshots go, when asked for (LAMINA_PDF_E2E_SHOTS=<dir>). */
const SHOTS = env.LAMINA_PDF_E2E_SHOTS;
let browser: Browser;
const fixture = (path: string) => new URL(`../../../fixtures/${path}`, import.meta.url).pathname;
const PLAIN = fixture("encrypted/source.pdf");
/** user `open-pw`, owner `owner-pw`, everything allowed (fixtures/README.md). */
const PROTECTED = fixture("encrypted/written/r6-user.pdf");
/** no user password, owner `owner-pw`, low-resolution printing, no copying, no comments. */
const LIMITED = fixture("encrypted/written/r6-owner-permissions.pdf");
const SIGNED = fixture("signed/approval.pdf");
const PDFA = fixture("forms/pdfa-form.pdf");
/** Thirteen pages, for a reorder. */
const PAGES = fixture("golden/examples/flowing_report.pdf");
/** Two attached files: notes.txt and readings.csv. */
const ATTACHED = fixture("attachments/associated.pdf");
/** An outline of bookmarks. */
const OUTLINED = fixture("golden/links-and-outlines.pdf");
/** The fixtures' passwords, which the dialogs are given and nothing else may show or keep. */
const SECRETS = [OPEN, OWNER];

/** What the page said and sent besides its fields: its console (workers too), requests and downloads. */
interface Heard {
  readonly console: string[];
  readonly requests: string[];
}

/** The reader at `width` × 900 with `file` open, `password` typed when it asks for one. */
async function reader(file: string, options: { width?: number; password?: string } = {}) {
  const watched = await load(
    browser,
    origin,
    "/",
    {
      script: () => {
        Reflect.deleteProperty(window, "showOpenFilePicker");
        Reflect.deleteProperty(window, "showSaveFilePicker");
        // Everything the page ever shows, kept as it appears: a toast or a dialog gone by the end
        // of a test is still searched for the passwords.
        const seen: string[] = [];
        Reflect.set(window, "__laminaSeen", seen);
        const said = (record: MutationRecord): string[] => {
          if (record.type === "characterData") return [record.target.textContent ?? ""];
          if (record.type === "attributes") {
            return [(record.target as Element).getAttribute(record.attributeName ?? "") ?? ""];
          }
          return [...record.addedNodes].map((n) => (n instanceof Element ? n.outerHTML : (n.textContent ?? "")));
        };
        new MutationObserver((records) => {
          for (const record of records) seen.push(...said(record));
        }).observe(document, { subtree: true, childList: true, attributes: true, characterData: true });
      },
      arg: undefined,
    } as never,
    {
      ignoreHTTPSErrors: true,
      viewport: { width: options.width ?? 1400, height: 900 },
      bypassCSP: true,
      permissions: [],
    },
  );
  const heard = listen(watched.page);
  await choose(watched.page, file, options.password);
  return { watched, page: watched.page, heard };
}

/** Records every console line of the page and its workers, and every request's address and body. */
function listen(page: Page): Heard {
  const heard: Heard = { console: [], requests: [] };
  page.on("console", (message) => heard.console.push(message.text()));
  page.on("pageerror", (error) => heard.console.push(String(error)));
  page.on("worker", (worker) => {
    // Playwright gives a worker's console lines on the worker where the page doesn't get them.
    const events = worker as unknown as { on?: (event: string, listener: (m: { text(): string }) => void) => void };
    try {
      events.on?.("console", (message) => heard.console.push(message.text()));
    } catch {
      // This Playwright has no console events on workers: the page's own get them.
    }
  });
  page.on("request", (request) => heard.requests.push(`${request.url()} ${request.postData() ?? ""}`));
  return heard;
}

/** Opens `file` with Choose a file, and types `password` when it asks for one. */
async function choose(page: Page, file: string, password?: string): Promise<void> {
  const chooser = started(page.waitForEvent("filechooser"));
  await page.getByRole("button", { name: "Choose a file" }).click();
  await (await chooser).setFiles(file);
  if (password !== undefined) {
    const dialog = page.getByRole("dialog", { name: "Enter the password" });
    await dialog.waitFor();
    await dialog.getByLabel("Password", { exact: true }).fill(password);
    await dialog.getByRole("button", { name: "Open" }).click();
  }
  await page.locator(".web-viewer canvas").first().waitFor({ timeout: 30_000 });
  await promptGone(page);
}

/**
 * Waits for React Aria's announcer to let go of what the password prompt said: for a few seconds
 * it names the prompt's closed title, which axe counts as an image without a name.
 */
async function promptGone(page: Page): Promise<void> {
  await page.locator('[aria-live="assertive"] [role="img"]').first().waitFor({ state: "detached", timeout: 15_000 });
}

/** A screenshot of the page, when screenshots were asked for. */
async function shot(page: Page, name: string): Promise<void> {
  if (SHOTS === undefined) return;
  await still(page);
  await page.screenshot({ path: `${SHOTS}/protect-${name}.png` });
}

/** Runs More's item `name`, once the edit items have loaded. */
async function fromMore(page: Page, name: string): Promise<void> {
  await expect
    .poll(
      async () => {
        await page.getByRole("button", { name: "More" }).first().click();
        await page.getByRole("menu", { name: "More" }).waitFor();
        const protect = page.getByRole("menuitem", { name: "Protect", exact: true });
        if (await protect.isVisible()) await protect.click();
        const item = page.getByRole("menuitem", { name });
        if (await item.isVisible()) return true;
        // Escape closes one menu at a time: the submenu, then More.
        for (let open = await page.getByRole("menu").count(); open > 0; open -= 1) await page.keyboard.press("Escape");
        return false;
      },
      { timeout: 20_000 },
    )
    .toBe(true);
  await page.getByRole("menuitem", { name }).click();
}

/** Runs palette command `name`. */
async function fromPalette(page: Page, name: string): Promise<void> {
  await page.keyboard.press("ControlOrMeta+K");
  await page.keyboard.type(name);
  await page
    .getByRole("option", { name: new RegExp(`^${name}`) })
    .first()
    .waitFor();
  await page.keyboard.press("Enter");
}

/**
 * Ticks or unticks `name` as a person does: a click on its words. Its input is visually hidden,
 * and Firefox and WebKit can't scroll a clipped input into view.
 */
async function toggle(dialog: Locator, name: string): Promise<void> {
  const box = dialog.getByRole("checkbox", { name, exact: true });
  const before = await box.isChecked();
  await dialog.getByText(name, { exact: true }).click();
  await expect.poll(() => box.isChecked()).toBe(!before);
}

/** Saves (a download, with no pickers) and returns where the bytes are, copied out of the page's reach. */
async function saved(page: Page, start: () => Promise<void>, name = "saved.pdf"): Promise<string> {
  const download: Promise<Download> = started(page.waitForEvent("download", { timeout: 30_000 }));
  await start();
  const bytes = readFileSync(await (await download).path());
  const path = join(mkdtempSync(join(tmpdir(), "protect-")), name);
  writeFileSync(path, bytes);
  return path;
}

/** The save state the top bar says. */
const saveState = (page: Page) => page.locator(".paper-top-bar-save-state").textContent();

/**
 * Everything the page shows and keeps outside its password fields: the document with every
 * attribute (an input's value is a property, not an attribute), the toasts, and the browser's
 * storage: local and session storage and every IndexedDB record the origin holds.
 */
async function everywhere(page: Page): Promise<string> {
  return page.evaluate(async () => {
    const parts = [document.documentElement.outerHTML, ...((Reflect.get(window, "__laminaSeen") as string[]) ?? [])];
    for (const store of [localStorage, sessionStorage]) {
      for (let i = 0; i < store.length; i++) {
        const key = store.key(i) ?? "";
        parts.push(key, store.getItem(key) ?? "");
      }
    }
    const names = "databases" in indexedDB ? (await indexedDB.databases()).map((d) => d.name ?? "") : [];
    for (const name of names) {
      const db = await new Promise<IDBDatabase>((resolve, reject) => {
        const opening = indexedDB.open(name);
        opening.onsuccess = () => resolve(opening.result);
        opening.onerror = () => reject(opening.error);
      });
      for (const storeName of Array.from(db.objectStoreNames)) {
        const all = await new Promise<unknown[]>((resolve) => {
          const request = db.transaction(storeName).objectStore(storeName).getAll();
          request.onsuccess = () => resolve(request.result);
          request.onerror = () => resolve([]);
        });
        parts.push(JSON.stringify(all, (_, v) => (v instanceof ArrayBuffer || ArrayBuffer.isView(v) ? "<bytes>" : v)));
      }
      db.close();
    }
    return parts.join("\n");
  });
}

/** The page, its console, its toasts, its requests and its storage hold none of the fixture passwords. */
async function nothingLeaked(page: Page, heard: Heard): Promise<void> {
  const shown = await everywhere(page);
  for (const secret of SECRETS) {
    const at = shown.indexOf(secret);
    expect(
      shown.includes(secret),
      `the page or its storage holds ${secret}: ${shown.slice(Math.max(0, at - 300), at + 50)}`,
    ).toBe(false);
    expect(heard.console.filter((line) => line.includes(secret))).toEqual([]);
    expect(heard.requests.filter((line) => line.includes(secret))).toEqual([]);
  }
}

/** The bytes at `path` hold none of the fixture passwords. */
function noPasswordIn(path: string): void {
  const text = readFileSync(path).toString("latin1");
  for (const secret of SECRETS) expect(text.includes(secret)).toBe(false);
}

/**
 * A copy of `source` (the thirteen-page file unless named) protected with the permissions password
 * alone, whose limits forbid changing its content, its pages and its comments: it opens with no
 * password, bound by them.
 */
function limitedPages(source = PAGES): string {
  using doc = Document.open(readFileSync(source));
  doc.setEncryption({ user: "", owner: OWNER, permissions: { assemble: false, comment: false } });
  const path = join(mkdtempSync(join(tmpdir(), "protect-")), "limited-pages.pdf");
  writeFileSync(path, doc.save());
  return path;
}

beforeAll(async () => {
  browser = await launch();
  await init();
});

afterAll(async () => {
  await browser?.close();
});

describe("protect", () => {
  it("[cap G.01 web round-trip] [cap G.02 web round-trip] [cap G.03 web round-trip] [cap G.04 web round-trip] [cap G.11 web read] protects a file with both passwords and limits, saves, reopens it only with its password and shows how it is protected", async () => {
    const { watched, page, heard } = await reader(PLAIN);
    // From the Edit toolbar's Protect button.
    await page.getByRole("button", { name: "Edit", exact: true }).click();
    await page.getByRole("toolbar", { name: "Edit tools" }).getByRole("button", { name: "Protect" }).click();
    const dialog = page.getByRole("dialog", { name: "Protect document" });
    await dialog.waitFor();
    expect(
      await dialog.getByLabel("Open password", { exact: true }).evaluate((e) => e === document.activeElement),
    ).toBe(true);
    expect(await serious(page)).toEqual([]);
    await shot(page, "dialog");
    // Empty: nothing protects, and each field says what it needs.
    await dialog.getByRole("button", { name: "Protect and save" }).click();
    await dialog.getByText("Type a password to open the file, or untick Require a password to open.").waitFor();
    // Typed twice, differently: the second field says so.
    await dialog.getByLabel("Open password", { exact: true }).fill(OPEN);
    await dialog.getByLabel("Type it again", { exact: true }).fill(`${OPEN}x`);
    await dialog.getByRole("alert").filter({ hasText: "The passwords don’t match." }).waitFor();
    await shot(page, "mismatch");
    await dialog.getByLabel("Type it again", { exact: true }).fill(OPEN);
    // The limits: a permissions password, low-resolution printing, no copying, no page changes.
    await toggle(dialog, "Limit printing, copying and editing");
    await dialog.getByLabel("Permissions password (needed to change these limits)").fill(OWNER);
    await dialog.getByLabel("Printing", { exact: true }).selectOption("lowResolution");
    await toggle(dialog, "Copy text and images");
    await toggle(dialog, "Insert, rotate or delete pages");
    await dialog.getByText("Screen readers can always read the text.", { exact: false }).waitFor();
    expect(await serious(page)).toEqual([]);
    await shot(page, "filled");
    // Show reveals what was typed in its own field only, and hides it again.
    const show = dialog.getByRole("button", { name: "Show the open password" });
    await show.click();
    expect(await show.getAttribute("aria-pressed")).toBe("true");
    await show.click();
    await nothingLeaked(page, heard);
    const file = await saved(
      page,
      () => dialog.getByRole("button", { name: "Protect and save" }).click(),
      "protected.pdf",
    );
    await dialog.waitFor({ state: "hidden" });
    await expect.poll(async () => (await saveState(page)) ?? "").not.toMatch(/unsaved change/);
    noPasswordIn(file);
    await nothingLeaked(page, heard);
    await clean(watched);

    // Opened again: it asks; a wrong password fails, the open password opens it.
    const again = await load(
      browser,
      origin,
      "/",
      { script: () => Reflect.deleteProperty(window, "showOpenFilePicker"), arg: undefined } as never,
      { ignoreHTTPSErrors: true, viewport: { width: 1400, height: 900 }, bypassCSP: true, permissions: [] },
    );
    const second = listen(again.page);
    const chooser = started(again.page.waitForEvent("filechooser"));
    await again.page.getByRole("button", { name: "Choose a file" }).click();
    await (await chooser).setFiles(file);
    const prompt = again.page.getByRole("dialog", { name: "Enter the password" });
    await prompt.waitFor();
    await prompt.getByLabel("Password", { exact: true }).fill(OWNER.replace("owner", "wrong"));
    await prompt.getByRole("button", { name: "Open" }).click();
    await prompt.getByText("That password didn't open the file.", { exact: false }).waitFor();
    await prompt.getByLabel("Password", { exact: true }).fill(OPEN);
    await prompt.getByRole("button", { name: "Open" }).click();
    await again.page.locator(".web-viewer canvas").first().waitFor({ timeout: 30_000 });
    await promptGone(again.page);
    // The security item, and the panel it opens: how the file is protected, never a key.
    const item = again.page.getByRole("button", { name: "Protected · AES-256 · opened with the open password" });
    await item.waitFor({ timeout: 20_000 });
    await item.click();
    const panel = again.page.getByRole("complementary", { name: "Protection" });
    await panel.waitFor();
    const facts = (await panel.textContent()) ?? "";
    for (const fact of [
      "Standard (password)",
      "6 (version 5)",
      "AES-256",
      "256 bits",
      "no copying",
      "no page changes",
    ]) {
      expect(facts).toContain(fact);
    }
    expect(facts).toContain("Printing low resolution only");
    expect(facts).toContain("Opened withThe open password");
    expect(await item.getAttribute("aria-expanded")).toBe("true");
    expect(await serious(again.page)).toEqual([]);
    await shot(again.page, "panel");
    await nothingLeaked(again.page, second);
    await clean(again);
  });

  it("[cap G.05 web round-trip] removes the protection after the permissions password, and a wrong one changes nothing", async () => {
    const { watched, page, heard } = await reader(PROTECTED, { password: OPEN });
    await fromPalette(page, "Remove protection");
    const dialog = page.getByRole("dialog", { name: "Remove protection" });
    await dialog.waitFor();
    await dialog.getByText("You opened this file with its open password.", { exact: false }).waitFor();
    expect(await dialog.locator("dl").textContent()).toContain("AES-256 (standard security, revision 6)");
    const field = dialog.getByLabel("Permissions password", { exact: true });
    await field.fill(OPEN);
    await dialog.getByRole("button", { name: "Remove protection" }).click();
    await dialog.getByText("That password doesn’t match. Check with whoever protected the file.").waitFor();
    expect(await field.getAttribute("aria-invalid")).toBe("true");
    expect((await saveState(page)) ?? "").not.toMatch(/unsaved change/);
    expect(await serious(page)).toEqual([]);
    await shot(page, "remove-wrong");
    await field.fill(OWNER);
    await dialog.getByRole("button", { name: "Remove protection" }).click();
    await dialog.waitFor({ state: "hidden" });
    await expect.poll(() => saveState(page)).toBe("1 unsaved change");
    const file = await saved(
      page,
      () => page.getByRole("button", { name: "Download", exact: true }).click(),
      "open.pdf",
    );
    noPasswordIn(file);
    await nothingLeaked(page, heard);
    await clean(watched);
    // Saved without its protection, it opens with no password.
    const plain = await reader(file);
    expect(await plain.page.getByRole("button", { name: /^Protected/ }).count()).toBe(0);
    await clean(plain.watched);
  });

  it("removes the protection with no field when the permissions password opened the file", async () => {
    const { watched, page } = await reader(PROTECTED, { password: OWNER });
    await page.getByRole("button", { name: "Protected · AES-256 · opened with the permissions password" }).click();
    const panel = page.getByRole("complementary", { name: "Protection" });

    await panel.getByRole("button", { name: "Remove protection…" }).click();
    const dialog = page.getByRole("dialog", { name: "Remove protection" });
    await dialog.getByText("You opened this file with its permissions password", { exact: false }).waitFor();
    expect(await dialog.getByLabel("Permissions password", { exact: true }).count()).toBe(0);
    expect(await serious(page)).toEqual([]);
    await shot(page, "remove-owner");
    await dialog.getByRole("button", { name: "Remove protection" }).click();
    await expect.poll(() => saveState(page)).toBe("1 unsaved change");
    await clean(watched);
  });

  it("disables the tools a file's limits forbid until its permissions password is given", async () => {
    const { watched, page, heard } = await reader(LIMITED);
    await fromPalette(page, "Remove protection");
    const dialog = page.getByRole("dialog", { name: "Remove protection" });
    await dialog.waitFor();
    // It opens with no password: the permissions password is asked for, and why.
    expect(await dialog.getAttribute("aria-describedby")).not.toBe(null);
    await dialog
      .getByText(
        "This file opens without a password but sets limits. To remove protection, enter the permissions password.",
      )
      .waitFor();
    // Comment mode's tools say why they can't run.
    await page.keyboard.press("Escape");
    await page.keyboard.press("ControlOrMeta+K");
    await page.keyboard.type("Highlight");
    await page.getByText("This file's permissions don't allow adding comments.", { exact: false }).first().waitFor();
    await page.keyboard.press("Escape");
    // Change passwords or limits… asks for the permissions password first, then opens Protect pre-filled.
    await fromPalette(page, "Remove protection");
    await dialog.getByLabel("Permissions password", { exact: true }).fill(OWNER);
    await dialog.getByRole("button", { name: "Change passwords or limits…" }).click();
    const protect = page.getByRole("dialog", { name: "Change protection" });
    await protect.getByRole("button", { name: "Protect and save" }).waitFor();
    expect(await protect.getByRole("checkbox", { name: "Limit printing, copying and editing" }).isChecked()).toBe(true);
    expect(await protect.getByRole("checkbox", { name: "Copy text and images" }).isChecked()).toBe(false);
    expect(await protect.getByLabel("Printing", { exact: true }).inputValue()).toBe("lowResolution");
    await protect.getByRole("button", { name: "Cancel" }).click();
    // The permissions password lifted the limits.
    await page.keyboard.press("ControlOrMeta+K");
    await page.keyboard.type("Highlight");
    await page
      .getByRole("option", { name: /^Highlight/ })
      .first()
      .waitFor();
    // The option shows with its reason while the limits still hold: the reason must go.
    await expect
      .poll(() => page.getByText("This file's permissions don't allow adding comments.", { exact: false }).count())
      .toBe(0);
    await page.keyboard.press("Escape");
    await nothingLeaked(page, heard);
    await clean(watched);
  });

  it("[cap G.04 web round-trip] refuses a drag, Delete and a reorder a file's limits forbid, until Enter the permissions password… lifts them", async () => {
    const { watched, page, heard } = await reader(limitedPages());
    const item = page.getByRole("button", { name: "Protected · AES-256 · opened without a password" });
    await item.waitFor({ timeout: 20_000 });
    // Organise: Delete and a keyboard reorder change nothing, and say why.
    await page.getByRole("button", { name: "Organise", exact: true }).click();
    const tiles = page.locator(".paper-page-tile");
    await tiles.first().waitFor();
    const order = () => tiles.evaluateAll((all) => all.map((t) => (t as HTMLElement).dataset.pageId ?? ""));
    const before = await order();
    await tiles.first().click({ position: { x: 20, y: 20 } });
    await page.keyboard.press("Delete");
    await page
      .getByText("This file's permissions don't allow inserting, rotating or deleting pages.")
      .first()
      .waitFor();
    await page.keyboard.press("ControlOrMeta+Shift+ArrowRight");
    // A drag past the next tile, as a mouse does.
    const [a, b] = [await tiles.nth(0).boundingBox(), await tiles.nth(1).boundingBox()];
    if (a === null || b === null) throw new Error("a tile isn't shown");
    await page.mouse.move(a.x + 20, a.y + 20);
    await page.mouse.down();
    await page.mouse.move(a.x + 30, a.y + 20, { steps: 4 });
    await page.mouse.move(b.x + b.width - 6, b.y + b.height / 2, { steps: 12 });
    await page.mouse.up();
    // A fixed wait: a refused drag changes nothing and says nothing new, so there is nothing to
    // poll for; the test gives a reorder half a second to show, then checks none did.
    await page.waitForTimeout(500);
    expect([await order(), (await saveState(page)) ?? ""]).toEqual([before, expect.not.stringMatching(/unsaved/)]);
    // Edit mode: the page's own text is chosen (]), but Delete, the arrows and a drag change nothing.
    // WebKit may still hold the drag's press: the switch is tried until Edit's toolbar shows.
    await page.keyboard.press("Escape");
    await expect
      .poll(
        async () => {
          await page.getByRole("button", { name: "Edit", exact: true }).click();
          return page.getByRole("toolbar", { name: "Edit tools" }).isVisible();
        },
        { timeout: 30_000 },
      )
      .toBe(true);
    // A press near the page's corner gives it the keys once its objects are read.
    const sheet = await page.locator('.lamina-page[data-page-index="0"]').boundingBox();
    if (sheet === null) throw new Error("page 1 isn't shown");
    await expect
      .poll(
        async () => {
          await page.mouse.click(sheet.x + 4, sheet.y + sheet.height - 4);
          await page.keyboard.press("]");
          return page.locator(".lamina-content-frame").count();
        },
        { timeout: 30_000 },
      )
      .toBeGreaterThan(0);
    await page.getByText("This file's permissions don't allow changing its content.").first().waitFor();
    await page.keyboard.press("Delete");
    await page.keyboard.press("ArrowRight");
    // The chosen text is near the page's top: a drag from it, as a mouse does.
    const from = { x: sheet.x + sheet.width * 0.4, y: sheet.y + sheet.height * 0.14 };
    await page.mouse.move(from.x, from.y);
    await page.mouse.down();
    await page.mouse.move(from.x + 40, from.y + 40, { steps: 8 });
    await page.mouse.up();
    // A fixed wait, as for the refused reorder above: nothing to poll for when nothing may change.
    await page.waitForTimeout(800);
    expect((await saveState(page)) ?? "").not.toMatch(/unsaved/);
    await page.keyboard.press("Escape");
    // Enter the permissions password…, from the protection panel, lifts the limits.
    await item.click();
    const panel = page.getByRole("complementary", { name: "Protection" });
    await panel.getByRole("button", { name: "Enter the permissions password…" }).click();
    const permit = page.getByRole("dialog", { name: "Enter the permissions password" });
    await permit.getByLabel("Permissions password", { exact: true }).fill(OPEN);
    await permit.getByRole("button", { name: "Lift the limits" }).click();
    await permit.getByText("That password doesn’t match.", { exact: false }).waitFor();
    expect(await serious(page)).toEqual([]);
    await shot(page, "permit");
    await permit.getByLabel("Permissions password", { exact: true }).fill(OWNER);
    await permit.getByRole("button", { name: "Lift the limits" }).click();
    await permit.waitFor({ state: "hidden" });
    await page.getByRole("button", { name: "Protected · AES-256 · permissions password given" }).waitFor();
    // Now Delete takes a page out.
    await page.getByRole("button", { name: "Organise", exact: true }).click();
    await tiles.first().waitFor();
    await tiles.nth(1).click({ position: { x: 20, y: 20 } });
    await page.keyboard.press("Delete");
    await expect.poll(() => saveState(page)).toBe("1 unsaved change");
    expect((await order()).length).toBe(before.length - 1);
    await nothingLeaked(page, heard);
    await clean(watched);
  });

  it("disables the bookmarks' and the attachments' changes a file's limits forbid, until Enter the permissions password… lifts them", async () => {
    // Attachments: limits always forbid changing the content, which adding, describing and deleting
    // a file is.
    const attached = await reader(limitedPages(ATTACHED));
    await attached.page.getByRole("button", { name: "Protected · AES-256 · opened without a password" }).waitFor();
    await attached.page.getByRole("button", { name: "Organise", exact: true }).click();
    if ((await attached.page.getByRole("tab", { name: "Attachments" }).count()) === 0) {
      await attached.page.getByRole("button", { name: "Sidebar" }).click();
    }
    await attached.page.getByRole("tab", { name: "Attachments" }).click();
    const files = attached.page.getByRole("region", { name: "Attachments" });
    await files.getByText("This file's permissions don't allow changing its content.", { exact: false }).waitFor();
    expect(
      await Promise.all([
        files.getByRole("button", { name: "Add file…" }).isDisabled(),
        files.getByRole("button", { name: "Delete attachment" }).isDisabled(),
        files.getByLabel("Description", { exact: true }).isDisabled(),
        files.getByLabel("Relationship", { exact: true }).isDisabled(),
      ]),
    ).toEqual([true, true, true, true]);
    expect(await serious(attached.page)).toEqual([]);
    await shot(attached.page, "attachments-limited");
    await clean(attached.watched);

    // Bookmarks: the limits forbid assembling the document, which changing its outline is.
    const { watched, page, heard } = await reader(limitedPages(OUTLINED));
    const item = page.getByRole("button", { name: "Protected · AES-256 · opened without a password" });
    await item.waitFor();
    // The file asks for its outline (/UseOutlines), which opens the rail once the first page has
    // painted. Sidebar is pressed only while the rail is shut; a press that races the rail's own
    // opening closes it again, and the next try opens it.
    const outline = page.getByRole("tab", { name: "Outline" });
    const sidebar = page.getByRole("button", { name: "Sidebar" });
    await expect
      .poll(async () => {
        if ((await outline.count()) === 0 && (await sidebar.getAttribute("aria-pressed")) !== "true") {
          await sidebar.click();
        }
        return outline.count();
      })
      .toBe(1);
    await outline.click();
    await page.getByRole("button", { name: "Edit bookmarks" }).click();
    const reason = page.getByText("This file's permissions don't allow changing its bookmarks.", { exact: false });
    await reason.waitFor();
    const add = page.getByRole("button", { name: "Add bookmark" });
    expect([await add.isDisabled(), await page.locator(".paper-outline-grip").count()]).toEqual([true, 0]);
    // Named destinations: Go to works, but a name can't be added, renamed or deleted.
    await page.getByRole("button", { name: "Named destinations" }).click();
    const names = page.getByRole("dialog", { name: "Named destinations" });
    await names.getByText("This file's permissions don't allow changing its content.", { exact: false }).waitFor();
    expect(
      await names
        .getByRole("button", { name: /^(Rename|Delete) / })
        .evaluateAll((all) => all.every((b) => (b as HTMLButtonElement).disabled)),
    ).toBe(true);
    await names.getByRole("button", { name: "Done" }).click();
    expect(await serious(page)).toEqual([]);
    await shot(page, "bookmarks-limited");
    // Enter the permissions password…, from the protection panel, lifts the limits.
    await item.click();
    const panel = page.getByRole("complementary", { name: "Protection" });
    await panel.getByRole("button", { name: "Enter the permissions password…" }).click();
    const permit = page.getByRole("dialog", { name: "Enter the permissions password" });
    await permit.getByLabel("Permissions password", { exact: true }).fill(OWNER);
    await permit.getByRole("button", { name: "Lift the limits" }).click();
    await permit.waitFor({ state: "hidden" });
    await reason.waitFor({ state: "detached" });
    await add.click();
    await expect.poll(() => saveState(page)).toBe("1 unsaved change");
    await nothingLeaked(page, heard);
    await clean(watched);
  });

  it("names the signature a signed file's protect removes, and Save a protected copy… leaves the signed file as it is", async () => {
    const { watched, page, heard } = await reader(SIGNED);
    await fromMore(page, "Protect document…");
    const dialog = page.getByRole("dialog", { name: "Protect document" });
    const notice = dialog.getByRole("note").filter({ hasText: "Protecting removes 1 signature." });
    await notice.waitFor({ timeout: 20_000 });
    expect(await notice.textContent()).toMatch(/so this signature no longer applies: .+\. Ask the signer/);
    await dialog.getByRole("button", { name: "Remove signature and protect" }).waitFor();
    await dialog.getByLabel("Open password", { exact: true }).fill(OPEN);
    await dialog.getByLabel("Type it again", { exact: true }).fill(OPEN);
    expect(await serious(page)).toEqual([]);
    await shot(page, "signed");
    const copy = await saved(
      page,
      () => dialog.getByRole("button", { name: "Save a protected copy…" }).click(),
      "copy.pdf",
    );
    await dialog.waitFor({ state: "hidden" });
    // The open file is as it was: still signed, nothing to save.
    expect((await saveState(page)) ?? "").not.toMatch(/unsaved change/);
    noPasswordIn(copy);
    expect(readFileSync(copy).toString("latin1")).toContain("/Encrypt");
    await nothingLeaked(page, heard);
    await clean(watched);
  });

  it("says a PDF/A file's claim goes before it is protected", async () => {
    const { watched, page } = await reader(PDFA);
    await fromMore(page, "Protect document…");
    const dialog = page.getByRole("dialog", { name: "Protect document" });
    await dialog.getByRole("note").filter({ hasText: "This file says it meets PDF/A." }).waitFor({ timeout: 20_000 });
    await dialog.getByLabel("Open password", { exact: true }).fill(OPEN);
    await dialog.getByLabel("Type it again", { exact: true }).fill(OPEN);
    expect(await serious(page)).toEqual([]);
    await shot(page, "pdfa");
    const file = await saved(
      page,
      () => dialog.getByRole("button", { name: "Remove the PDF/A claim and protect" }).click(),
      "pdfa.pdf",
    );
    expect(readFileSync(file).toString("latin1")).toContain("/Encrypt");
    await clean(watched);
  });

  it("shows Protect as a sheet on a phone", async () => {
    const { watched, page } = await reader(PLAIN, { width: 390 });
    await fromPalette(page, "Protect document");
    const dialog = page.getByRole("dialog", { name: "Protect document" });
    await dialog.waitFor();
    expect(await dialog.evaluate((d) => d.closest(".paper-sheet") !== null)).toBe(true);
    expect(await serious(page)).toEqual([]);
    await shot(page, "phone");
    await clean(watched);
  });
});
