// The built reader against axe (todo C7a): no serious or critical violation in any main state
// (home, an open document with its sidebar, find, View settings, Settings, Keyboard shortcuts, the
// command palette) in each UI theme and in two colour palettes, in this run's browser. Choosing a
// palette and a mode recolours the reader at once. With motion reduced in Settings, nothing in the chrome
// animates.

import { env } from "node:process";
import { PALETTES, THEMES } from "@laminapdf/tokens";
import type { Browser, Page } from "playwright";
import { afterAll, beforeAll, describe, expect, inject, it } from "vitest";
import { appVersion } from "../plugins/app-version.ts";
import { BROWSER, launch } from "./browser.ts";
import { chooseFile, fromMore, load, serious, type Watched } from "./reader.ts";

const origin = inject("origin");

/** Stores `appearance` before the app runs, as Settings would have. */
const withAppearance = (appearance: Readonly<Record<string, string>>) => ({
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

  /** The reader with `appearance` stored, with axe allowed in past the CSP. */
  const start = (appearance: Readonly<Record<string, string>>): Promise<Watched> =>
    load(browser, origin, "/", withAppearance(appearance), {
      ignoreHTTPSErrors: true,
      viewport: { width: 1280, height: 900 },
      bypassCSP: true,
    });

  it.each([
    ["the light theme", { theme: "light" }],
    ["the dark theme", { theme: "dark" }],
    ["a stored High contrast theme", { theme: "high-contrast" }],
    ["Clay, light", { theme: "light", palette: "clay" }],
    ["Amethyst, dark", { theme: "dark", palette: "amethyst" }],
  ])("passes axe in every main state, in %s", async (_name, appearance) => {
    const watched = await start(appearance);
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
    await fromMore(page, "View settings");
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
    const { page } = await start({ theme: "dark", accent: "plum" });
    const attrs = () =>
      page.evaluate(() => [document.documentElement.dataset.theme, document.documentElement.dataset.accent]);
    expect(await attrs()).toEqual(["dark", "plum"]);
    await fromMore(page, "View settings");
    const view = page.getByRole("dialog", { name: "View" });
    // Each radio's label is what a pointer presses.
    await view.locator("label", { hasText: "Light" }).click();
    await view.locator('label[data-accent="blue"]').click();
    expect(await attrs()).toEqual(["light", "blue"]);
    const stored = await page.evaluate(() => JSON.parse(localStorage.getItem("lamina.appearance") ?? "{}"));
    expect([stored.theme, stored.accent]).toEqual(["light", "blue"]);
    await page.close();
  });

  it("recolours the whole reader at once when the palette or the mode changes, and keeps them", async () => {
    const { page } = await start({ theme: "light" });
    // Set on this document: a reload would lose it.
    await page.evaluate(() => Reflect.set(window, "sameDocument", true));
    await fromMore(page, "View settings");
    const view = page.getByRole("dialog", { name: "View" });
    await view.locator("label", { hasText: /^Forest$/ }).click();
    expect(await look(page)).toEqual({ palette: "forest", theme: "light", ground: rgb(PALETTES.forest.light.ground) });
    expect(await themeColor(page)).toBe(rgb(PALETTES.forest.light.ground));
    await view.locator("label", { hasText: /^Dark$/ }).click();
    expect(await look(page)).toEqual({ palette: "forest", theme: "dark", ground: rgb(PALETTES.forest.dark.ground) });
    expect(await themeColor(page)).toBe(rgb(PALETTES.forest.dark.ground));
    expect(await page.evaluate(() => Reflect.get(window, "sameDocument"))).toBe(true);
    const stored = await page.evaluate(() => JSON.parse(localStorage.getItem("lamina.appearance") ?? "{}"));
    expect([stored.theme, stored.palette]).toEqual(["dark", "forest"]);
    await page.close();
  });

  it("gives the browser's bar the top bar's colour, following the device's mode when no mode is chosen", async () => {
    const { page } = await start({ palette: "plum" });
    await page.emulateMedia({ colorScheme: "light" });
    await expect.poll(() => themeColor(page)).toBe(rgb(PALETTES.plum.light.ground));
    await page.emulateMedia({ colorScheme: "dark" });
    await expect.poll(() => themeColor(page)).toBe(rgb(PALETTES.plum.dark.ground));
    // One tag, for whichever mode the device is in: the first frame's two are gone.
    expect(await page.locator('meta[name="theme-color"]').count()).toBe(1);
    expect(await themeColor(page)).toBe(await look(page).then((it) => it.ground));
    await page.close();
  });

  it("names Paper's ground in the first frame's theme-color, light and dark", async () => {
    const { page } = await start({ theme: "light" });
    const html = await page.request.get(new URL("/", origin).href).then((response) => response.text());
    expect(html).toContain(`content="${THEMES.light.teal.ground}"`);
    expect(html).toContain(`content="${THEMES.dark.teal.ground}"`);
    await page.close();
  });

  it("opens a stored High contrast theme as the High contrast palette, before the first paint", async () => {
    const { page } = await start({ theme: "high-contrast" });
    expect(await look(page)).toEqual({
      palette: "high-contrast",
      theme: undefined,
      ground: rgb(PALETTES["high-contrast"].light.ground),
    });
    await page.close();
  });

  it("shows the reader's version in Settings › About", async () => {
    const { page } = await start({ theme: "light" });
    // The version the build was given: a release tag's, else package.json's.
    const version = appVersion(env);
    await page.getByRole("button", { name: "More" }).first().click();
    await page.getByRole("menuitem", { name: "Settings", exact: true }).click();
    const settings = page.getByRole("dialog", { name: "Settings" });
    await settings.getByRole("button", { name: "About" }).click();
    // The whole number: 0.1.2 mustn't pass for 0.1.23.
    const shown = new RegExp(`version ${version.replaceAll(".", "\\.")}(?!\\d)`);
    await expect.poll(() => settings.textContent()).toMatch(shown);
    await page.close();
  });

  it("moves nothing in the chrome with motion reduced in Settings, though fades stay", async () => {
    const watched = await start({ theme: "light", motion: "reduce" });
    const { page } = watched;
    await chooseFile(watched, "outline.pdf");
    await watched.page.locator(".web-viewer canvas").first().waitFor();
    await fromMore(page, "View settings");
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

/** The palette and mode on the root, and the ground colour the reader is drawn on. */
/**
 * The document's palette, mode and resolved `--paper-ground`, as the browser paints it: the built
 * stylesheet writes colours in its own shortest form (`#fff`), so the ground goes through an element.
 */
function look(page: Page): Promise<{ palette: string | undefined; theme: string | undefined; ground: string }> {
  return page.evaluate(() => {
    const root = document.documentElement;
    const probe = document.createElement("div");
    probe.style.color = "var(--paper-ground)";
    root.append(probe);
    const ground = getComputedStyle(probe).color;
    probe.remove();
    return { palette: root.dataset.palette, theme: root.dataset.theme, ground };
  });
}

/** The colour the page's `theme-color` meta tag gives the browser's bar, as a computed style reports it. */
function themeColor(page: Page): Promise<string> {
  return page.evaluate(() => {
    const content = document.querySelector<HTMLMetaElement>('meta[name="theme-color"]')?.content ?? "";
    const probe = document.createElement("div");
    probe.style.color = content;
    document.documentElement.append(probe);
    const colour = getComputedStyle(probe).color;
    probe.remove();
    return colour;
  });
}

/** A token's `#RRGGBB` as the `rgb(r, g, b)` a computed style reports. */
function rgb(hex: string): string {
  const [r, g, b] = [1, 3, 5].map((at) => Number.parseInt(hex.slice(at, at + 2), 16));
  return `rgb(${r}, ${g}, ${b})`;
}
