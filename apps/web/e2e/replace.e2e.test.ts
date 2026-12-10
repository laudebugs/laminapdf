// Replace in the find bar, in the built reader, in this run's browser, over the hello-world
// example: in Edit mode the bar has a Replace row; "world" is searched for, "there" typed and
// Replace all pressed; the bar says one was replaced and the page now finds "there" and no
// longer "world". Reading mode has no Replace row. No CSP violation or other origin throughout.

import type { Browser, Page } from "playwright";
import { afterAll, beforeAll, describe, expect, inject, it } from "vitest";
import { BROWSER, launch } from "./browser.ts";
import { clean, load, started, type Watched, WITHOUT_PICKER } from "./reader.ts";

const origin = inject("origin");
const FILE = new URL("../../../fixtures/golden/examples/hello.pdf", import.meta.url);

describe(`replace in ${BROWSER}`, () => {
  let browser: Browser;

  beforeAll(async () => {
    browser = await launch();
  });

  afterAll(async () => {
    await browser?.close();
  });

  async function opened(): Promise<Watched> {
    const watched = await load(browser, origin, "/", WITHOUT_PICKER, {
      ignoreHTTPSErrors: true,
      viewport: { width: 1280, height: 800 },
    });
    const { page } = watched;
    const chooser = started(page.waitForEvent("filechooser"));
    await page.getByRole("button", { name: "Choose a file" }).click();
    await (await chooser).setFiles(FILE.pathname);
    await page.locator(".web-viewer canvas").first().waitFor({ timeout: 30_000 });
    return watched;
  }

  const search = async (page: Page, query: string) => {
    await page.keyboard.press("ControlOrMeta+F");
    await page.getByRole("textbox", { name: "Find in document" }).fill(query);
  };

  it("[cap A.08 web round-trip] replaces every match as one step, and reading mode has no Replace row", async () => {
    const watched = await opened();
    const { page } = watched;
    await search(page, "world");
    expect(await page.getByRole("button", { name: "Replace", exact: true }).count()).toBe(0);
    await page.keyboard.press("Escape");

    await page.getByRole("button", { name: "Edit", exact: true }).click();
    await page.getByRole("toolbar", { name: "Edit tools" }).waitFor();
    await search(page, "world");
    await expect.poll(() => page.locator(".paper-find-count").textContent(), { timeout: 30_000 }).toBe("1 of 1");
    await page.getByRole("button", { name: "Replace", exact: true }).click();
    await page.getByRole("textbox", { name: "Replace with" }).fill("there");
    await page.getByRole("button", { name: "Replace all" }).click();
    await expect
      .poll(() => page.locator(".paper-find-replace [role=status]").textContent(), { timeout: 30_000 })
      .toBe("1 replaced");
    await expect.poll(() => page.locator(".paper-find-count").textContent(), { timeout: 30_000 }).toBe("No matches");

    await page.getByRole("textbox", { name: "Find in document" }).fill("there");
    await expect.poll(() => page.locator(".paper-find-count").textContent(), { timeout: 30_000 }).toBe("1 of 1");
    await clean(watched);
    await page.close();
  });
});
