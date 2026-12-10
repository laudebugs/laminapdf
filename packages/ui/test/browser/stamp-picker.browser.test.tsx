// The stamp picker's look in a browser: its choices take the pointer, and the Custom tab spaces
// Add image… from the lines around it.
import { afterEach, describe, expect, it } from "vitest";
import { page } from "vitest/browser";
import { StampPicker } from "../../src/comment/stamp-picker.tsx";
import { cleanup, renderIn } from "./render.tsx";

afterEach(cleanup);

const PICKER = {
  dynamicLine: "by R. Osei · 29 Oct 2026, 10:14",
  custom: [],
  onChoose: () => {},
  onAdd: () => {},
  onRename: () => {},
  onRemove: () => {},
};

describe("the stamp picker", () => {
  it("shows the pointer over a stamp, as over any other choice", async () => {
    renderIn(<StampPicker {...PICKER} />);
    // Polled: React Aria fills its tab collection a frame after mounting.
    await expect
      .poll(() => {
        const choice = document.querySelector<HTMLElement>(".paper-stamp-choice");
        return choice && getComputedStyle(choice).cursor;
      })
      .toBe("pointer");
  });

  it("leaves room above and below Add image… on the Custom tab", async () => {
    renderIn(<StampPicker {...PICKER} />);
    await page.getByRole("tab", { name: "Custom" }).click();
    const add = page.getByRole("button", { name: "Add image…" }).element().getBoundingClientRect();
    const tabs = page.getByRole("tablist").element().getBoundingClientRect();
    const empty = page.getByText("No custom stamps yet").element().getBoundingClientRect();
    expect(add.top - tabs.bottom).toBeGreaterThanOrEqual(12);
    expect(empty.top - add.bottom).toBeGreaterThanOrEqual(12);
  });
});
