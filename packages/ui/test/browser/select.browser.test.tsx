// The select (§7.19): Lamina's own list in place of the browser's picker, opened by mouse and keys,
// with type-ahead, groups, disabled options, a description line, and the menus' look.

import axe from "axe-core";
import { useState } from "react";
import { afterEach, describe, expect, it, onTestFinished, vi } from "vitest";
import { page, userEvent } from "vitest/browser";
import { isEditable, Select, type SelectOption } from "../../src/index.ts";
import { cleanup, focused, renderIn, selectOption, settled } from "./render.tsx";

afterEach(cleanup);

type Font = "file" | "newsreader" | "noto-sans" | "noto-serif" | "arial" | "helvetica";

const FONTS: readonly SelectOption<Font>[] = [
  { value: "file", label: "The file's font" },
  { value: "newsreader", label: "Newsreader" },
  { value: "noto-sans", label: "Noto Sans", description: "Downloads 100.3 KB the first time" },
  { value: "noto-serif", label: "Noto Serif", isDisabled: true, description: "Lacks letters this text uses" },
  { value: "arial", label: "Arial", group: "On this Mac" },
  { value: "helvetica", label: "Helvetica", group: "On this Mac" },
];

/** A Font select that keeps what was chosen, as the inspector does, and reports each change. */
function FontSelect({ onChange }: { onChange: (font: Font) => void }) {
  const [font, setFont] = useState<Font>("newsreader");
  return (
    <Select
      label="Font"
      description="Where the font is from"
      options={FONTS}
      value={font}
      onChange={(next) => {
        onChange(next);
        setFont(next);
      }}
    />
  );
}

const trigger = () => page.getByRole("button", { name: /Font$/ }).element() as HTMLElement;
const listbox = () => document.querySelector("[role=listbox]");
const option = (name: string) => page.getByRole("option", { name, exact: true }).element() as HTMLElement;

describe("Select", () => {
  it("names its button by the label and shows the chosen option, with its help linked", () => {
    renderIn(<FontSelect onChange={() => {}} />);
    const button = trigger();
    expect(button.textContent).toBe("Newsreader");
    expect(button.getAttribute("aria-haspopup")).toBe("listbox");
    const described = (button.getAttribute("aria-describedby") ?? "")
      .split(" ")
      .map((id) => document.getElementById(id));
    expect(described.map((el) => el?.textContent)).toContain("Where the font is from");
  });

  it("shows only the chosen option's name, not its description, in the field and its button's name", async () => {
    renderIn(<FontSelect onChange={() => {}} />);
    await selectOption("Font", "Noto Sans");
    const button = trigger();
    expect([
      button.textContent,
      page.getByRole("button", { name: "Noto Sans Font", exact: true }).elements().length,
    ]).toEqual(["Noto Sans", 1]);
  });

  it("shows no placeholder of its own for a value that isn't one of the options", () => {
    renderIn(<Select label="Font" options={FONTS} value={"courier" as Font} onChange={() => {}} />);
    expect(trigger().textContent).toBe("");
  });

  it("opens by mouse, checks the chosen option, and commits the one clicked", async () => {
    const onChange = vi.fn();
    renderIn(<FontSelect onChange={onChange} />);
    await userEvent.click(trigger());
    await expect.poll(listbox).not.toBeNull();
    expect(listbox()?.getAttribute("aria-labelledby")).toBeTruthy();
    expect(option("Newsreader").getAttribute("aria-selected")).toBe("true");
    expect(option("Newsreader").querySelector("svg")).not.toBeNull();
    expect(option("Arial").querySelector("svg")).toBeNull();
    await userEvent.click(option("Arial"));
    expect(onChange).toHaveBeenCalledWith("arial");
    // The list fades out before it unmounts.
    await expect.poll(listbox).toBeNull();
    expect(trigger().textContent).toBe("Arial");
    await expect.poll(focused).toBe(trigger());
  });

  it("opens with the keys, moves with the arrows, and Escape keeps the value", async () => {
    const onChange = vi.fn();
    renderIn(<FontSelect onChange={onChange} />);
    await userEvent.tab();
    expect(focused()).toBe(trigger());
    await userEvent.keyboard("{Enter}");
    expect(focused()).toBe(option("Newsreader"));
    await userEvent.keyboard("{ArrowDown}");
    expect(focused()).toBe(option("Noto Sans"));
    await userEvent.keyboard("{Escape}");
    await expect.poll(listbox).toBeNull();
    expect(onChange).not.toHaveBeenCalled();
    // React Aria gives focus back to the button once the list has gone, a moment after.
    await expect.poll(focused).toBe(trigger());
    await userEvent.keyboard("{Alt>}{ArrowDown}{/Alt}");
    await expect.poll(listbox).not.toBeNull();
    await userEvent.keyboard("{ArrowDown}{Enter}");
    expect(onChange).toHaveBeenCalledWith("noto-sans");
  });

  it.each([" ", "{ArrowDown}", "{ArrowUp}"])("opens with %s on the button", async (key) => {
    renderIn(<FontSelect onChange={() => {}} />);
    await userEvent.tab();
    await userEvent.keyboard(key);
    await expect.poll(listbox).not.toBeNull();
  });

  it("jumps to an option by its first letters", async () => {
    const onChange = vi.fn();
    renderIn(<FontSelect onChange={onChange} />);
    await userEvent.click(trigger());
    await userEvent.keyboard("he");
    expect(focused()).toBe(option("Helvetica"));
    await userEvent.keyboard("{Enter}");
    expect(onChange).toHaveBeenCalledWith("helvetica");
  });

  it("skips a disabled option and won't choose it", async () => {
    const onChange = vi.fn();
    renderIn(<FontSelect onChange={onChange} />);
    await userEvent.click(trigger());
    const disabled = option("Noto Serif");
    expect(disabled.getAttribute("aria-disabled")).toBe("true");
    expect(getComputedStyle(disabled).color).toBe(colourOf("--paper-disabled"));
    await userEvent.keyboard("{ArrowDown}{ArrowDown}");
    expect(focused()).toBe(option("Arial"));
    await userEvent.click(disabled, { force: true });
    expect(onChange).not.toHaveBeenCalled();
  });

  it("lists a group under its header, as a group of the listbox", async () => {
    renderIn(<FontSelect onChange={() => {}} />);
    await userEvent.click(trigger());
    const group = page.getByRole("group", { name: "On this Mac" }).element();
    expect([...group.querySelectorAll("[role=option]")].map((o) => o.textContent)).toEqual(["Arial", "Helvetica"]);
  });

  it("shows an option's description under its label, as its description", async () => {
    renderIn(<FontSelect onChange={() => {}} />);
    await userEvent.click(trigger());
    const noto = option("Noto Sans");
    const line = noto.querySelector(".paper-menu-reason") as HTMLElement;
    expect(line.textContent).toBe("Downloads 100.3 KB the first time");
    expect(noto.getAttribute("aria-describedby")).toBe(line.id);
    const label = noto.querySelector("[slot=label]");
    expect(line.getBoundingClientRect().top).toBeGreaterThan((label as Element).getBoundingClientRect().top);
  });

  it("is at least as wide as its field, and scrolls inside a short window", async () => {
    renderIn(
      <div style={{ inlineSize: "320px" }}>
        <FontSelect onChange={() => {}} />
      </div>,
    );
    await page.viewport(1280, 220);
    try {
      await userEvent.click(trigger());
      await settled();
      // The popover is placed a frame after it mounts: measure once it fits the window.
      const popover = () => listbox()?.closest(".paper-popover") as HTMLElement;
      await expect.poll(() => popover().getBoundingClientRect().bottom).toBeLessThanOrEqual(220);
      await expect
        .poll(() => popover().getBoundingClientRect().width)
        .toBeGreaterThanOrEqual(trigger().getBoundingClientRect().width - 1);
      const box = popover().getBoundingClientRect();
      expect(box.bottom).toBeLessThanOrEqual(220);
      expect(box.top).toBeGreaterThanOrEqual(0);
      const list = listbox() as HTMLElement;
      expect(list.scrollHeight).toBeGreaterThan(list.clientHeight);
      // Each option and group keeps the height of what it holds: the list scrolls instead.
      const squeezed = [...list.children].filter((child) => child.scrollHeight > child.clientHeight + 1);
      expect(squeezed).toEqual([]);
      await userEvent.keyboard("{End}");
      // The list scrolls the last option into view a frame after the key.
      await expect
        .poll(() => option("Helvetica").getBoundingClientRect().bottom)
        .toBeLessThanOrEqual(list.getBoundingClientRect().bottom + 1);
    } finally {
      await page.viewport(1280, 800);
    }
  });

  it("fits a phone's window, with options at the touch height", async () => {
    await page.viewport(390, 844);
    try {
      // A coarse pointer sets the touch target on the root (density.css), which the list, portalled
      // to the body, inherits; a DensityProvider's wrapper wouldn't reach it.
      document.documentElement.style.setProperty("--ui-target", "var(--paper-target-min-touch)");
      onTestFinished(() => {
        document.documentElement.style.removeProperty("--ui-target");
      });
      renderIn(<FontSelect onChange={() => {}} />);
      await userEvent.click(trigger());
      await settled();
      const box = ((listbox() as HTMLElement).closest(".paper-popover") as HTMLElement).getBoundingClientRect();
      expect([box.left >= 0, box.right <= 390]).toEqual([true, true]);
      expect(option("Arial").getBoundingClientRect().height).toBeGreaterThanOrEqual(44);
    } finally {
      await page.viewport(1280, 800);
    }
  });

  it("takes typing, as a native select does, so single-key shortcuts leave its letters alone", async () => {
    renderIn(<FontSelect onChange={() => {}} />);
    expect(isEditable(trigger())).toBe(true);
    await userEvent.click(trigger());
    expect(isEditable(option("Arial"))).toBe(true);
  });

  it("chooses an option with the shared selectOption helper, as other suites do", async () => {
    const onChange = vi.fn();
    renderIn(<FontSelect onChange={onChange} />);
    await selectOption("Font", "Helvetica");
    expect(onChange).toHaveBeenCalledWith("helvetica");
  });
});

const PALETTES = ["paper", "clay", "plum", "amethyst", "forest", "high-contrast"] as const;

describe.each(["light", "dark"] as const)("axe with the select's list open, %s", (theme) => {
  it.each(PALETTES)("in the %s palette", async (palette) => {
    document.documentElement.dataset.theme = theme;
    if (palette === "paper") delete document.documentElement.dataset.palette;
    else document.documentElement.dataset.palette = palette;
    onTestFinished(() => {
      delete document.documentElement.dataset.palette;
    });
    renderIn(<FontSelect onChange={() => {}} />, { theme });
    await userEvent.click(trigger());
    await settled();
    // As for a menu item, axe's experimental label-content-name-mismatch wants an option's name to
    // hold its description line too; the line is its description, which the tests above check.
    const { violations } = await axe.run(document.body, {
      runOnly: { type: "tag", values: ["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"] },
      rules: { "label-content-name-mismatch": { enabled: false } },
    });
    expect(violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(" ")).join(", ")}`)).toEqual([]);
  });
});

/** The colour a custom property resolves to, as `getComputedStyle` reports a colour. */
function colourOf(property: string): string {
  const probe = document.createElement("span");
  probe.style.color = `var(${property})`;
  document.body.append(probe);
  const colour = getComputedStyle(probe).color;
  probe.remove();
  return colour;
}
