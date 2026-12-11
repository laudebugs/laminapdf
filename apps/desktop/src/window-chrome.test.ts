// The macOS overlay title bar: which presses drag the window, and the translucent bars following
// Reduce transparency, at an alpha that keeps the bars' text readable.
import { readFileSync } from "node:fs";
import { composite, contrastRatio, hex, PALETTES, THEMES } from "@laminapdf/tokens";
import { describe, expect, it } from "vitest";
import { dragsWindow, showTransparency } from "./window-chrome.ts";

/** An element whose ancestors, itself first, match `matches`: `closest` as the DOM's. */
function element(...chain: string[][]): { closest(selectors: string): unknown } {
  return {
    closest: (selectors: string) => {
      const wanted = selectors.split(",").map((selector) => selector.trim());
      return chain.find((classes) => classes.some((name) => wanted.includes(name))) ?? null;
    },
  };
}

describe("the overlay title bar", () => {
  it("drags the window from the tab strip's and the top bar's empty parts", () => {
    expect(dragsWindow(element(["div"], [".paper-document-tabs"]) as never)).toBe(true);
    expect(dragsWindow(element(["span"], [".paper-top-bar"]) as never)).toBe(true);
  });

  it("leaves tabs, buttons and fields to their own presses", () => {
    expect(dragsWindow(element(['[role="tab"]'], [".paper-document-tabs"]) as never)).toBe(false);
    expect(dragsWindow(element(["svg"], ["button"], [".paper-top-bar"]) as never)).toBe(false);
    expect(dragsWindow(element(["input"], [".paper-top-bar"]) as never)).toBe(false);
  });

  it("never drags from the page or the panels", () => {
    expect(dragsWindow(element(["div"], [".paper-reader-canvas"]) as never)).toBe(false);
    expect(dragsWindow(null)).toBe(false);
  });
});

describe("the translucent bars", () => {
  it("turn solid while Reduce transparency is on, and translucent again once it is off", () => {
    const attributes = new Map<string, string>();
    const root = {
      setAttribute: (name: string, value: string) => attributes.set(name, value),
      removeAttribute: (name: string) => attributes.delete(name),
    };
    showTransparency(root, false);
    expect(attributes.has("data-translucent")).toBe(true);
    showTransparency(root, true);
    expect(attributes.has("data-translucent")).toBe(false);
  });
});

describe("the translucent bars' alpha", () => {
  // Read from disk: in Node, Vitest serves a stylesheet's `?raw` import empty.
  const appCss = readFileSync(new URL("./app.css", import.meta.url), "utf8");
  /** `--desktop-bar-alpha-<mode>` from app.css, 0–1. */
  const alpha = (mode: "light" | "dark") => {
    const declared = new RegExp(`--desktop-bar-alpha-${mode}: (\\d+)%;`).exec(appCss)?.[1];
    if (declared === undefined) throw new Error(`app.css declares no --desktop-bar-alpha-${mode}`);
    return Number(declared) / 100;
  };
  const sets = [
    ...(["light", "dark"] as const).map((mode) => ({ name: `Paper ${mode}`, mode, colours: THEMES[mode].teal })),
    ...Object.entries(PALETTES).flatMap(([palette, modes]) =>
      (["light", "dark"] as const).map((mode) => ({ name: `${palette} ${mode}`, mode, colours: modes[mode] })),
    ),
  ];

  it.each(sets)(
    "keeps every text colour on the bars at 4.5:1 over a white or a black desktop, in $name",
    ({ mode, colours }) => {
      const bar = { ...hex(colours.ground), a: alpha(mode) };
      for (const desktop of ["#FFFFFF", "#000000"]) {
        const behind = composite(bar, hex(desktop));
        for (const text of ["muted", "text-3", "text", "accent"] as const) {
          expect(contrastRatio(hex(colours[text]), behind), `${text} over ${desktop}`).toBeGreaterThanOrEqual(4.5);
        }
      }
    },
  );
});
