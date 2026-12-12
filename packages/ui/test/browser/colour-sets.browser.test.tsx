// The text colour field (design language §7.12): a button showing the colour in use that opens the
// colour sets, chosen from by pointer or keyboard, and Pick a colour… for any other colour.

import axe from "axe-core";
import { type ReactNode, useState } from "react";
import { afterEach, describe, expect, it } from "vitest";
import { page, userEvent } from "vitest/browser";
import { TextColourField } from "../../src/content/text-colour.tsx";
import type { ContentPaint } from "../../src/editing.ts";
import { cleanup, renderIn } from "./render.tsx";

afterEach(cleanup);

/** The field holding its own colour, as an inspector does; every colour chosen is in `chosen`. */
function Field({ initial, chosen }: { initial: ContentPaint | undefined; chosen: string[] }): ReactNode {
  const [colour, setColour] = useState(initial);
  return (
    <TextColourField
      value={colour}
      isDisabled={false}
      onChange={(next) => {
        chosen.push(next);
        setColour(next);
      }}
    />
  );
}

const button = () => page.getByRole("button", { name: /^Colour/ });

describe("the text colour field", () => {
  it("names the colour in use by its name", async () => {
    renderIn(<Field initial="teal" chosen={[]} />);
    await expect.element(button()).toHaveAccessibleName("Colour Teal");
  });

  it("names a colour of no set by its hex value", async () => {
    renderIn(<Field initial="#12ab9f" chosen={[]} />);
    await expect.element(button()).toHaveAccessibleName("Colour #12AB9F");
  });

  it("says a colour it can't read is as in the file", async () => {
    renderIn(<Field initial={undefined} chosen={[]} />);
    await expect.element(button()).toHaveAccessibleName("Colour As in the file");
  });

  it("opens the three sets in one grid, with only the colour in use chosen", async () => {
    renderIn(<Field initial="ink" chosen={[]} />);
    await button().click();
    await expect.element(page.getByRole("listbox", { name: "Colour" })).toBeVisible();
    for (const set of ["Standard", "Muted", "Vivid"])
      await expect.element(page.getByText(set, { exact: true })).toBeVisible();
    expect(document.querySelectorAll('[role="option"]')).toHaveLength(24);
    await expect.element(page.getByRole("option", { name: "Ink" })).toHaveAttribute("aria-selected", "true");
    expect(document.querySelectorAll('[role="option"][aria-selected="true"]')).toHaveLength(1);
  });

  it("chooses a colour with a click, which closes the sets", async () => {
    const chosen: string[] = [];
    renderIn(<Field initial="ink" chosen={chosen} />);
    await button().click();
    await page.getByRole("option", { name: "Emerald" }).click();
    expect(chosen).toEqual(["#047857"]);
    await expect.element(page.getByRole("listbox", { name: "Colour" })).not.toBeInTheDocument();
    await expect.element(button()).toHaveAccessibleName("Colour Emerald");
  });

  it("chooses with the arrow keys and Enter, and Escape closes without a change", async () => {
    const chosen: string[] = [];
    renderIn(<Field initial="ink" chosen={chosen} />);
    await button().click();
    await userEvent.keyboard("{Tab}");
    await userEvent.keyboard("{ArrowRight}{Enter}");
    expect(chosen).toEqual(["#57534e"]);
    await button().click();
    await userEvent.keyboard("{Escape}");
    expect(chosen).toEqual(["#57534e"]);
    await expect.element(button()).toHaveFocus();
  });

  it("moves down from one set into the next with the arrow keys", async () => {
    const chosen: string[] = [];
    renderIn(<Field initial="ink" chosen={chosen} />);
    await button().click();
    await userEvent.keyboard("{Tab}");
    // Ink starts Standard's row; Down moves to Charcoal, which starts Muted's.
    await userEvent.keyboard("{ArrowDown}{Enter}");
    expect(chosen).toEqual(["#3f3f46"]);
    await expect.element(button()).toHaveFocus();
  });

  it("opens the picker under the sets for any other colour", async () => {
    const chosen: string[] = [];
    renderIn(<Field initial="ink" chosen={chosen} />);
    await button().click();
    const pick = page.getByRole("button", { name: "Pick a colour…" });
    await expect.element(pick).toHaveAttribute("aria-expanded", "false");
    await pick.click();
    const hex = page.getByRole("textbox", { name: "Hex value" });
    await hex.fill("#12AB9F");
    await userEvent.keyboard("{Enter}");
    expect(chosen).toEqual(["#12ab9f"]);
  });

  it("passes axe with the sets and the picker open", async () => {
    renderIn(<Field initial="ink" chosen={[]} />);
    await button().click();
    await page.getByRole("button", { name: "Pick a colour…" }).click();
    const { violations } = await axe.run(document.body, {
      runOnly: { type: "tag", values: ["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"] },
    });
    const serious = violations.filter((v) => v.impact === "serious" || v.impact === "critical");
    expect(serious.map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(" ")).join(", ")}`)).toEqual([]);
  });
});
