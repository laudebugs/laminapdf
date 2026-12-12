// The text colour's sets (design language §7.12): every colour readable on white paper, and the
// content colours they share given the same values.

import { contrastRatio, hex } from "@laminapdf/tokens";
import { describe, expect, it } from "vitest";
import { CONTENT_COLOURS, hexOfRgb, TEXT_COLOUR_SETS } from "../src/content/commands.ts";

/** Every colour of every set. */
const colours: readonly { readonly id: string; readonly hex: string }[] = TEXT_COLOUR_SETS.flatMap(
  (set): readonly { readonly id: string; readonly hex: string }[] => set.colours,
);

describe("the text colour sets", () => {
  it("holds as many colours in each set, so each fills one row of the grid", () => {
    expect(new Set(TEXT_COLOUR_SETS.map((set) => set.colours.length)).size).toBe(1);
  });

  it("holds colours each 4.5:1 or more on white paper", () => {
    const faint = colours.filter((colour) => contrastRatio(hex(colour.hex), hex("#ffffff")) < 4.5);
    expect(faint.map((colour) => colour.id)).toEqual([]);
  });

  it("gives Ink, Teal and Red the content colours' values, so text in them shows as chosen", () => {
    const shared = CONTENT_COLOURS.filter((content) => colours.some((colour) => colour.id === content.id));
    expect(shared.map((content) => content.id)).toEqual(["ink", "teal", "red"]);
    for (const content of shared) {
      expect(colours.find((colour) => colour.id === content.id)?.hex, content.id).toBe(hexOfRgb(content.rgb));
    }
  });
});
