// The macOS window's translucent bars (src/app.css, src/window-chrome.ts): the alpha app.css paints
// the palette's ground at keeps every text colour on the bars at 4.5:1 over a white or a black
// desktop. Here, not in src/, because it reads app.css from disk, which src/'s lint forbids.
import { readFileSync } from "node:fs";
import { composite, contrastRatio, hex, PALETTES, THEMES } from "@laminapdf/tokens";
import { describe, expect, it } from "vitest";

describe("the translucent bars' alpha", () => {
  // Read from disk: in Node, Vitest serves a stylesheet's `?raw` import empty.
  const appCss = readFileSync(new URL("../src/app.css", import.meta.url), "utf8");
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
