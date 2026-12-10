// Settings › Appearance's Mode and Palette in a real browser: choosing either recolours the whole
// app at once, with the palette's own tokens, and each palette card previews that palette in light
// and dark whatever the app is set to.

import { PALETTES, THEMES } from "@laminapdf/tokens";
import { type ReactNode, useEffect, useState } from "react";
import { afterEach, describe, expect, it } from "vitest";
import { page, userEvent } from "vitest/browser";
import { type Appearance, AppearanceSettings, applyAppearance, DEFAULT_APPEARANCE } from "../../src/index.ts";
import { cleanup, renderIn } from "./render.tsx";

/** The settings, applied to the document element as the readers apply them. */
function Look({ initial }: { readonly initial: Appearance }): ReactNode {
  const [appearance, setAppearance] = useState(initial);
  useEffect(() => applyAppearance(document.documentElement, appearance), [appearance]);
  return <AppearanceSettings appearance={appearance} onChange={setAppearance} />;
}

/** A custom property's value on `element`, as the browser computes it. */
const token = (name: string, element: Element = document.documentElement) =>
  getComputedStyle(element).getPropertyValue(`--paper-${name}`).trim();

/** Presses the radio whose visible label is `name`, as a pointer does. */
async function choose(name: string): Promise<void> {
  const label = [...document.querySelectorAll("label")].find((l) => l.textContent === name);
  if (label === undefined) throw new Error(`no radio labelled ${name}`);
  await userEvent.click(label);
}

afterEach(() => {
  cleanup();
  applyAppearance(document.documentElement, DEFAULT_APPEARANCE);
});

describe("choosing a palette and a mode", () => {
  it("recolours the app with the palette's light and dark sets, then Paper's again", async () => {
    renderIn(<Look initial={{ ...DEFAULT_APPEARANCE, theme: "light" }} />);
    await choose("Forest");
    expect([document.documentElement.dataset.palette, token("ground"), token("accent")]).toEqual([
      "forest",
      PALETTES.forest.light.ground,
      PALETTES.forest.light.accent,
    ]);
    await choose("Dark");
    expect([token("ground"), token("text")]).toEqual([PALETTES.forest.dark.ground, PALETTES.forest.dark.text]);
    await choose("Paper");
    expect([document.documentElement.dataset.palette, token("ground")]).toEqual([undefined, THEMES.dark.teal.ground]);
  });

  it("offers Paper's accents only with Paper, and says why", async () => {
    renderIn(<Look initial={{ ...DEFAULT_APPEARANCE, palette: "plum" }} />);
    const teal = page.getByRole("radio", { name: "Teal" });
    await expect.element(teal).toBeDisabled();
    await expect.element(page.getByText("Plum has its own accent. Choose Paper to pick one.")).toBeVisible();
    await choose("Paper");
    await expect.element(teal).toBeEnabled();
  });

  it("previews each palette light and dark, whatever the app is set to", () => {
    applyAppearance(document.documentElement, { ...DEFAULT_APPEARANCE, theme: "dark", palette: "clay" });
    renderIn(<AppearanceSettings appearance={DEFAULT_APPEARANCE} onChange={() => {}} />, { theme: "dark" });
    const previews = (palette: string) =>
      [...document.querySelectorAll(".paper-colour-palette-card")]
        .find((card) => card.textContent?.startsWith(palette))
        ?.querySelectorAll(".paper-colour-palette-preview") ?? [];
    const [light, dark] = previews("Amethyst");
    expect([light && token("gutter", light), dark && token("gutter", dark)]).toEqual([
      PALETTES.amethyst.light.gutter,
      PALETTES.amethyst.dark.gutter,
    ]);
    const [paperLight] = previews("Paper");
    expect(paperLight && token("ground", paperLight)).toBe(THEMES.light.teal.ground);
  });
});
