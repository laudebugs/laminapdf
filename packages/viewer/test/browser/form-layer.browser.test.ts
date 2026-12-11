// The form layer's text controls through a remount, in Chromium, Firefox and WebKit: an edit to
// another field remounts the page, which takes the focused control out and puts it back. What was
// typed in a field with a format stays through that, and a refused entry that comes back after the
// control was made anew is put back in it.

import type { FieldBehaviour, FormField } from "@laminapdf/sdk";
import { type EntryVerdict, FormLayer, type FormLayerOptions } from "@laminapdf/viewer";
import { afterEach, describe, expect, it } from "vitest";
import { userEvent } from "vitest/browser";

/** A date field shown as "November 18, 2026" and stored as "11/18/2026", and a plain one beside it. */
const DUE = field("f1.0", "due", "a1.0", [20, 20, 200, 40], "11/18/2026");
const PRICE = field("f2.0", "price", "a2.0", [20, 60, 200, 80], "10");
/** Due's behaviour: a date format, so its control is checked (a format's details don't matter here). */
const DATE_FORMAT = { format: { type: "date", format: "mmmm d, yyyy" } } as unknown as FieldBehaviour;
const RULES = {
  behaviours: { [DUE.id]: DATE_FORMAT },
  shown: { [DUE.id]: { shown: "November 18, 2026", red: false } },
};

function field(
  id: string,
  name: string,
  widget: string,
  rect: [number, number, number, number],
  value: string,
): FormField {
  return {
    id,
    shared: [],
    name,
    kind: "text",
    flags: 0,
    readOnly: false,
    required: false,
    value: { type: "text", value },
    options: [],
    onStates: [],
    signed: false,
    widgets: [{ id: widget, page: 0, rect, flags: 0 }],
  } as FormField;
}

/** A page slot in the document, and a layer over it mounted on page 0. */
function mounted(options: Partial<FormLayerOptions> = {}) {
  const slot = document.createElement("div");
  document.body.append(slot);
  const viewer = { pageSizes: () => [{ width: 300, height: 300 }], getState: () => ({ rotation: 0 }) };
  const layer = new FormLayer(viewer, {
    onCommit: () => {},
    words: { noChoice: "None", readOnly: "Read only", calculated: () => "" },
    ...options,
  });
  layer.setForm([DUE, PRICE], new Map(), RULES);
  layer.onMount(0, slot);
  return { layer, slot };
}

const control = (name: string) => document.querySelector<HTMLInputElement>(`[aria-label="${name}"]`);

/** Clicks the control of `name` and types `text` over what it holds, with the real mouse and keys. */
async function typeIn(name: string, text: string): Promise<HTMLInputElement> {
  const el = control(name);
  if (el === null) throw new Error(`no ${name} control`);
  await userEvent.click(el);
  await userEvent.keyboard("{Control>}a{/Control}{Meta>}a{/Meta}");
  await userEvent.keyboard(text);
  return el;
}

afterEach(() => {
  document.body.replaceChildren();
});

describe("the form layer's text controls through a remount", () => {
  it("keeps what was typed in a formatted field when another field's edit remounts the page", async () => {
    const { layer, slot } = mounted();
    const due = await typeIn("due", "nonsense");
    expect(due.value).toBe("nonsense");
    // Another field's edit lands: the page is remounted and the form set again.
    layer.onUnmount(0, slot);
    layer.setForm([DUE, { ...PRICE, value: { type: "text", value: "99" } }], new Map(), RULES);
    layer.onMount(0, slot);
    expect([control("due")?.value, document.activeElement?.getAttribute("aria-label")]).toEqual(["nonsense", "due"]);
  });

  it("keeps what was typed when Go to field picks the same field during a remount", async () => {
    const { layer, slot } = mounted();
    await typeIn("due", "nonsense");
    layer.onUnmount(0, slot);
    layer.focusWidget(DUE.widgets[0]?.id ?? "");
    layer.onMount(0, slot);
    await expect.poll(() => document.activeElement?.getAttribute("aria-label")).toBe("due");
    expect(control("due")?.value).toBe("nonsense");
  });

  it("hands over a later visit's answer after Go to field moved on during a remount", async () => {
    const committed: string[] = [];
    const { layer, slot } = mounted({ onCommit: (field) => committed.push(field.name) });
    await typeIn("due", "nonsense");
    // The page goes while due has the focus, and Go to field picks price before it is back.
    layer.onUnmount(0, slot);
    layer.focusWidget(PRICE.widgets[0]?.id ?? "");
    layer.onMount(0, slot);
    // Back to due, a new answer, and away: the visit ends and hands it over.
    await typeIn("due", "12/01/2026");
    await typeIn("price", "12");
    await expect.poll(() => committed).toContain("due");
  });

  it("puts a refused entry back in a control made anew while the answer was on its way", async () => {
    let answer: (verdict: EntryVerdict) => void = () => {};
    const { layer } = mounted({
      check: () =>
        new Promise((resolve) => {
          answer = resolve;
        }),
    });
    const due = await typeIn("due", "13/45/2027");
    const price = control("price");
    if (price === null) throw new Error("no price control");
    await userEvent.click(price);
    // Another field's edit redraws the form before the answer comes: due is made anew.
    layer.setForm([DUE, { ...PRICE, value: { type: "text", value: "99" } }], new Map(), RULES);
    expect(control("due")).not.toBe(due);
    answer({ ok: false, message: "Enter a date such as November 18, 2026." });
    await expect.poll(() => control("due")?.value).toBe("13/45/2027");
    expect(document.querySelector(".lamina-form-note-problem")?.textContent).toContain("Enter a date");
  });
});
