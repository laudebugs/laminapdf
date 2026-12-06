// Page layout (todo D9h) in the built reader, over the corpus's three-page outline.pdf: View settings'
// Two pages shows the first page alone and the next two side by side, and the choice outlasts a
// reload; Single page shows one page at a time, which Page Down turns past its end; Continuous puts
// every page back in one column. No CSP violation or other origin throughout.

import type { Browser, Page } from "playwright";
import { afterAll, beforeAll, describe, expect, inject, it } from "vitest";
import { BROWSER, launch } from "./browser.ts";
import { chooseFile, clean, load, type Watched, WITHOUT_PICKER } from "./reader.ts";

const origin = inject("origin");

/** The label of the page the viewer shows, from the page box. */
const shownPage = (page: Page) => page.getByRole("textbox", { name: "Page" }).inputValue();

/** Page `index`'s box on screen, or null when it isn't laid out in view. */
function pageBox(page: Page, index: number) {
  return page.locator(`.lamina-page[data-page-index="${index}"]`).boundingBox();
}

/** Chooses `name` under Page layout in View settings. */
async function choose(page: Page, name: string): Promise<void> {
  await page.getByRole("button", { name: "View settings" }).click();
  const group = page.getByRole("radiogroup", { name: "Page layout" });
  // The radio's label, as a person clicks it: the drawn circle covers the input itself.
  await group.getByText(name, { exact: true }).click();
  await expect.poll(() => group.getByRole("radio", { name, exact: true }).isChecked()).toBe(true);
  await page.keyboard.press("Escape");
}

describe(`page layout in ${BROWSER}`, () => {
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
    await chooseFile(watched, "outline.pdf");
    await watched.page.locator(".web-viewer canvas").first().waitFor();
    return watched;
  }

  it("shows two pages side by side after the first, and keeps the choice across a reload", async () => {
    const watched = await opened();
    const { page } = watched;
    await choose(page, "Two pages");
    const sideBySide = async () => {
      const [cover, left, right] = await Promise.all([pageBox(page, 0), pageBox(page, 1), pageBox(page, 2)]);
      if (cover === null || left === null || right === null) return false;
      return left.y > cover.y + cover.height && right.x >= left.x + left.width && Math.abs(right.y - left.y) < 2;
    };
    await expect.poll(sideBySide).toBe(true);

    await page.reload();
    await chooseFile(watched, "outline.pdf");
    await page.locator(".web-viewer canvas").first().waitFor();
    await expect.poll(sideBySide).toBe(true);
    await choose(page, "Continuous");
    await clean(watched);
  });

  it("shows one page at a time, turns it with Page Down, and goes back to one column", async () => {
    const watched = await opened();
    const { page } = watched;
    await choose(page, "Single page");
    await expect.poll(() => shownPage(page)).toBe("i");
    // Only the page shown is laid out in the scrolling area: the next one sits above it, out of view.
    await expect.poll(async () => (await pageBox(page, 1))?.y ?? -1).toBeLessThan(0);

    // At the page's end, one Page Down turns to the next page. (Two presses in a row would race the
    // viewer's pause between turns, so the test scrolls to the end first and presses once.)
    await page.locator(".lamina-page").first().click();
    await page.locator(".lamina-viewer").evaluate((root) => {
      root.scrollTop = root.scrollHeight;
    });
    await page.keyboard.press("PageDown");
    await expect.poll(() => shownPage(page)).toBe("A-1");

    await choose(page, "Continuous");
    await expect
      .poll(async () => {
        const [a, b] = await Promise.all([pageBox(page, 1), pageBox(page, 2)]);
        return a !== null && b !== null && b.y > a.y + a.height;
      })
      .toBe(true);
    await expect.poll(() => shownPage(page)).toBe("A-1");
    await clean(watched);
  });
});
