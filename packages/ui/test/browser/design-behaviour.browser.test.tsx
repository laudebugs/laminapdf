// Form design's Format, Validation and Calculation sections and its Calculation order dialog, in a
// real browser: each choice hands on the one setting it changes, a calculation waits for the first
// field it reads, a PDF/A file disables every control, and the dialog's moves hand on the new order.

import { afterEach, describe, expect, it, vi } from "vitest";
import { page, userEvent } from "vitest/browser";
import { CalculationOrderDialog, DesignBehaviour, type DesignBehaviourProps } from "../../src/editing.ts";
import { cleanup, renderIn } from "./render.tsx";

const noop = () => undefined;

afterEach(cleanup);

/** The sections for a text field reading `rent` and `deposit`, with `props` over the defaults. */
function sections(props: Partial<DesignBehaviourProps>): HTMLElement {
  return renderIn(
    <DesignBehaviour
      kind="text"
      behaviour={{}}
      sources={["rent", "deposit"]}
      onFormat={noop}
      onValidate={noop}
      onCalculate={noop}
      {...props}
    />,
  );
}

/** Opens the first select in section `part` of `host` and clicks the option named `option`. */
async function choose(host: HTMLElement, part: string, option: string): Promise<void> {
  const button = host.querySelector<HTMLElement>(`[data-design-field="${part}"] .paper-select-button`);
  if (button === null) throw new Error(`no ${part} select`);
  await userEvent.click(button);
  await userEvent.click(page.getByRole("option", { name: option, exact: true }));
}

/**
 * The label of the calculation's `at`th field, which a person clicks: the drawn box covers the
 * input itself.
 */
function checkBox(host: HTMLElement, at: number): HTMLElement {
  const box = host.querySelectorAll('[data-design-field="calculate"] input[type="checkbox"]')[at];
  const label = box?.closest("label");
  if (label === null || label === undefined) throw new Error(`no check box ${at}`);
  return label;
}

describe("the behaviour sections", () => {
  it("hands on a currency format with two decimals once Number is chosen", async () => {
    const onFormat = vi.fn();
    const host = sections({ onFormat });
    await choose(host, "format", "Number");
    expect(onFormat).toHaveBeenCalledWith(expect.objectContaining({ type: "number", decimals: 2 }));
  });

  it("hands on no format when As typed is chosen", async () => {
    const onFormat = vi.fn();
    const host = sections({ onFormat, behaviour: { format: { type: "date", pattern: "dd/mm/yyyy" } } });
    await choose(host, "format", "As typed");
    expect(onFormat).toHaveBeenCalledWith(null);
  });

  it("keeps a date pattern the list doesn't offer", () => {
    const host = sections({ behaviour: { format: { type: "date", pattern: "yy.mm.dd" } } });
    const patterns = host.querySelectorAll('[data-design-field="format"] .paper-select-button');
    expect(patterns[1]?.textContent).toBe("yy.mm.dd");
  });

  it("hands on a range with an open top when only the smallest value is typed", async () => {
    const onValidate = vi.fn();
    const host = sections({ onValidate });
    const [min] = host.querySelectorAll<HTMLInputElement>('[data-design-field="validate"] input');
    if (min === undefined) throw new Error("no smallest value");
    await userEvent.fill(min, "0");
    await userEvent.keyboard("{Enter}");
    expect(onValidate).toHaveBeenCalledWith({ min: 0, max: undefined });
  });

  it("waits for the first field before handing on a sum, then hands it on with that field", async () => {
    const onCalculate = vi.fn();
    const host = sections({ onCalculate });
    await choose(host, "calculate", "Sum of fields");
    expect(onCalculate).not.toHaveBeenCalled();
    await userEvent.click(checkBox(host, 0));
    expect(onCalculate).toHaveBeenCalledWith({ function: "sum", fields: ["rent"] });
  });

  it("takes the calculation away when its last field is unticked", async () => {
    const onCalculate = vi.fn();
    const host = sections({ onCalculate, behaviour: { calculate: { function: "sum", fields: ["deposit"] } } });
    await userEvent.click(checkBox(host, 1));
    expect(onCalculate).toHaveBeenCalledWith(null);
  });

  it("keeps a field the calculation reads that isn't in the list, ticked, when another is ticked", async () => {
    const onCalculate = vi.fn();
    const host = sections({ onCalculate, behaviour: { calculate: { function: "sum", fields: ["items"] } } });
    // "items" (a parent's name) comes first, then rent and deposit.
    await userEvent.click(checkBox(host, 1));
    expect(onCalculate).toHaveBeenCalledWith({ function: "sum", fields: ["items", "rent"] });
  });

  it("shows a dropdown's Validation only", () => {
    const host = sections({ kind: "comboBox" });
    expect(host.querySelector('[data-design-field="format"]')).toBeNull();
    expect(host.querySelector('[data-design-field="calculate"]')).toBeNull();
    expect(host.querySelector('[data-design-field="validate"]')).not.toBeNull();
  });

  it("disables every control on a PDF/A file and says why", () => {
    const host = sections({ disabled: "This file is PDF/A." });
    const controls = [...host.querySelectorAll<HTMLInputElement | HTMLButtonElement>("input, .paper-select-button")];
    expect(controls.length).toBeGreaterThan(0);
    expect(controls.every((c) => c.matches(":disabled"))).toBe(true);
    expect(host.textContent).toContain("This file is PDF/A.");
  });
});

describe("the Calculation order dialog", () => {
  const fields = [
    { id: "f1.0", name: "subtotal" },
    { id: "f2.0", name: "tax" },
    { id: "f3.0", name: "total" },
  ];

  it("hands on the order with a field moved down one place", async () => {
    const onOrder = vi.fn();
    renderIn(<CalculationOrderDialog fields={fields} onOrder={onOrder} onClose={noop} />);
    const down = document.querySelector<HTMLButtonElement>('button[aria-label="Move subtotal down"]');
    if (down === null) throw new Error("no Move subtotal down");
    await userEvent.click(down);
    expect(onOrder).toHaveBeenCalledWith(["f2.0", "f1.0", "f3.0"]);
  });

  it("disables Move up on the first field and Move down on the last", () => {
    renderIn(<CalculationOrderDialog fields={fields} onOrder={noop} onClose={noop} />);
    expect(document.querySelector('button[aria-label="Move subtotal up"]')?.matches(":disabled")).toBe(true);
    expect(document.querySelector('button[aria-label="Move total down"]')?.matches(":disabled")).toBe(true);
  });
});
