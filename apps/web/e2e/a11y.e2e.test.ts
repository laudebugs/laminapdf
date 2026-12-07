// The built reader against axe (todo C7a): no serious or critical violation in any main state
// (home, an open document with its sidebar, find, View settings, Settings, Keyboard shortcuts, the
// palette) in each UI theme, in this run's browser. With motion reduced in Settings, nothing in the
// chrome animates.

import { env } from "node:process";
import type { Browser } from "playwright";
import { afterAll, beforeAll, describe, expect, inject, it } from "vitest";
import { appVersion } from "../plugins/app-version.ts";
import { BROWSER, launch } from "./browser.ts";
import { chooseFile, load, serious, type Watched } from "./reader.ts";

const origin = inject("origin");

/** Stores `appearance` before the app runs, as Settings would have. */
const withAppearance = (appearance: object) => ({
  script: (arg: number[]) => {
    Reflect.deleteProperty(window, "showOpenFilePicker");
    localStorage.setItem("lamina.appearance", String.fromCharCode(...arg));
  },
  arg: [...JSON.stringify(appearance)].map((c) => c.charCodeAt(0)),
});

describe(`accessibility in ${BROWSER}`, () => {
  let browser: Browser;

  beforeAll(async () => {
    browser = await launch();
  });

  afterAll(async () => {
    await browser?.close();
  });

  /** The reader in `theme`, with axe allowed in past the CSP. */
  const start = (theme: string, extra: object = {}): Promise<Watched> =>
    load(browser, origin, "/", withAppearance({ theme, ...extra }), {
      ignoreHTTPSErrors: true,
      viewport: { width: 1280, height: 900 },
      bypassCSP: true,
    });

  it.each(["light", "dark", "high-contrast"])("passes axe in every main state, %s theme", async (theme) => {
    const watched = await start(theme);
    const { page } = watched;
    const found: Record<string, string[]> = {};
    found.home = await serious(page);
    await chooseFile(watched, "outline.pdf");
    await watched.page.locator(".web-viewer canvas").first().waitFor();
    found.open = await serious(page);
    await page.keyboard.press("ControlOrMeta+F");
    await page.getByRole("search").getByRole("textbox").waitFor();
    found.find = await serious(page);
    await page.keyboard.press("Escape");
    await page.getByRole("button", { name: "View settings" }).click();
    await page.getByRole("dialog", { name: "View" }).waitFor();
    found.view = await serious(page);
    await page.getByRole("button", { name: "More settings…" }).click();
    await page.getByRole("dialog", { name: "Settings" }).waitFor();
    found.settings = await serious(page);
    await page.keyboard.press("Escape");
    await page.getByRole("button", { name: "More" }).first().click();
    await page.getByRole("menuitem", { name: "Keyboard shortcuts" }).click();
    await page.getByRole("dialog", { name: "Keyboard shortcuts" }).waitFor();
    found.shortcuts = await serious(page);
    await page.keyboard.press("Escape");
    await page.getByRole("button", { name: /^Commands/ }).click();
    await page.getByRole("dialog").getByRole("combobox").waitFor();
    // A row's group and chip describe it, as in a menu; @laminapdf/ui's palette tests check that
    // description, which axe's experimental label-content-name-mismatch doesn't allow for.
    found.palette = await serious(page, ["label-content-name-mismatch"]);
    expect(found).toEqual({ home: [], open: [], find: [], view: [], settings: [], shortcuts: [], palette: [] });
    await page.close();
  });

  it("sets the theme and accent before the app's first paint, and changes them from View settings", async () => {
    const { page } = await start("dark", { accent: "plum" });
    const attrs = () =>
      page.evaluate(() => [document.documentElement.dataset.theme, document.documentElement.dataset.accent]);
    expect(await attrs()).toEqual(["dark", "plum"]);
    await page.getByRole("button", { name: "View settings" }).click();
    const view = page.getByRole("dialog", { name: "View" });
    // Each radio's label is what a pointer presses.
    await view.locator("label", { hasText: "Light" }).click();
    await view.locator('label[data-accent="blue"]').click();
    expect(await attrs()).toEqual(["light", "blue"]);
    const stored = await page.evaluate(() => JSON.parse(localStorage.getItem("lamina.appearance") ?? "{}"));
    expect([stored.theme, stored.accent]).toEqual(["light", "blue"]);
    await page.close();
  });

  it("shows the reader's version in Settings › About", async () => {
    const { page } = await start("light");
    // The version the build was given: a release tag's, else package.json's.
    const version = appVersion(env);
    await page.getByRole("button", { name: "More" }).first().click();
    await page.getByRole("menuitem", { name: "Settings" }).click();
    const settings = page.getByRole("dialog", { name: "Settings" });
    await settings.getByRole("button", { name: "About" }).click();
    // The whole number: 0.1.2 mustn't pass for 0.1.23.
    const shown = new RegExp(`version ${version.replaceAll(".", "\\.")}(?!\\d)`);
    await expect.poll(() => settings.textContent()).toMatch(shown);
    await page.close();
  });

  it("moves nothing in the chrome with motion reduced in Settings, though fades stay", async () => {
    const watched = await start("light", { motion: "reduce" });
    const { page } = watched;
    await chooseFile(watched, "outline.pdf");
    await watched.page.locator(".web-viewer canvas").first().waitFor();
    await page.getByRole("button", { name: "View settings" }).click();
    await page.getByRole("dialog", { name: "View" }).waitFor();
    await page.keyboard.press("Escape");
    await page.getByRole("button", { name: /^Commands/ }).click();
    await page.getByRole("dialog").getByRole("combobox").waitFor();
    // Reduced motion removes movement and keeps fades (design language §7.0): no keyframe
    // animation, and no transition of anything that moves or resizes; colour and opacity may fade.
    // Whole property names: `border-right-color` is a colour that fades, not a `right` that moves.
    const moving = await page.evaluate(() =>
      document
        .getAnimations()
        .filter(
          (a) =>
            !(a instanceof CSSTransition) ||
            /^(transform|translate|scale|rotate|top|left|right|bottom)$|^(inset|margin)|(width|height|size)$/.test(
              a.transitionProperty,
            ),
        )
        .map(
          (a) =>
            `${(a.effect as KeyframeEffect | null)?.target?.className ?? "?"} ${a instanceof CSSTransition ? a.transitionProperty : "animation"}`,
        ),
    );
    expect(moving).toEqual([]);
    const behaviour = await page.evaluate(
      () => getComputedStyle(document.querySelector(".lamina-viewer") as Element).scrollBehavior,
    );
    expect(behaviour).toBe("auto");
    await page.close();
  });
});
