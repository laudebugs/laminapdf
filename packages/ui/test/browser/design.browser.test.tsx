// Form design's inspector and Fields tab, in a real browser: a text committed with Enter and then
// left by a blur is one edit, a field's print, button text and signer's reasons change as one edit
// each, and a Shift arrow in the list adds to the selection.

import { afterEach, describe, expect, it, vi } from "vitest";
import { userEvent } from "vitest/browser";
import { DesignFieldsPanel, type DesignFieldView, DesignInspector } from "../../src/editing.ts";
import { renderIn } from "./render.tsx";

const FIELD: DesignFieldView = {
  kind: "text",
  name: "full_name",
  label: "",
  options: [],
  editable: false,
  multiline: false,
  required: false,
  readOnly: false,
  printed: true,
  geometry: { x: 72, y: 140, width: 218, height: 20 },
  others: [],
  page: 0,
};

const noop = () => undefined;

afterEach(() => document.body.replaceChildren());

describe("the inspector", () => {
  it("makes one edit of a name committed with Enter and then left by a blur", async () => {
    const onName = vi.fn();
    const host = renderIn(
      <DesignInspector
        count={1}
        field={FIELD}
        onName={onName}
        onLabel={noop}
        onOptions={noop}
        onEditable={noop}
        onMultiline={noop}
        onRequired={noop}
        onReadOnly={noop}
        onGeometry={noop}
        onLock={noop}
        onDuplicate={noop}
        onDelete={noop}
      />,
    );
    const input = host.querySelector<HTMLInputElement>('[data-design-field="name"] input');
    if (input === null) throw new Error("no name input");
    input.focus();
    await userEvent.fill(input, "applicant");
    await userEvent.keyboard("{Enter}");
    input.blur();
    expect(onName).toHaveBeenCalledTimes(1);
    expect(onName).toHaveBeenCalledWith("applicant");
  });

  it("commits a changed label again after a refused one", async () => {
    const onLabel = vi.fn();
    const host = renderIn(
      <DesignInspector
        count={1}
        field={FIELD}
        onName={noop}
        onLabel={onLabel}
        onOptions={noop}
        onEditable={noop}
        onMultiline={noop}
        onRequired={noop}
        onReadOnly={noop}
        onGeometry={noop}
        onLock={noop}
        onDuplicate={noop}
        onDelete={noop}
      />,
    );
    const input = host.querySelector<HTMLInputElement>('[data-design-field="label"] input');
    if (input === null) throw new Error("no label input");
    await userEvent.fill(input, "Your name");
    input.blur();
    await userEvent.fill(input, "Your full name");
    input.blur();
    expect(onLabel.mock.calls.map(([text]) => text)).toEqual(["Your name", "Your full name"]);
  });
});

/** The inspector for `field`, with the handlers a test gives and no-ops for the rest. */
function inspector(field: DesignFieldView, handlers: Partial<Parameters<typeof DesignInspector>[0]> = {}): HTMLElement {
  return renderIn(
    <DesignInspector
      count={1}
      field={field}
      onName={noop}
      onLabel={noop}
      onOptions={noop}
      onEditable={noop}
      onMultiline={noop}
      onRequired={noop}
      onReadOnly={noop}
      onGeometry={noop}
      onLock={noop}
      onDuplicate={noop}
      onDelete={noop}
      {...handlers}
    />,
  );
}

/** The label of the switch named `text` in `host`: what a person clicks. */
function switchLabel(host: HTMLElement, text: string): HTMLLabelElement {
  const label = [...host.querySelectorAll("label")].find((l) => l.textContent?.includes(text));
  if (label === undefined) throw new Error(`no switch "${text}"`);
  return label;
}

/** The switch named `text` in `host`. */
function switchNamed(host: HTMLElement, text: string): HTMLInputElement {
  const input = switchLabel(host, text).querySelector("input");
  if (input === null) throw new Error(`no switch input "${text}"`);
  return input;
}

describe("printing, a button's text and the signer's reasons", () => {
  it("hides a field when printed with one click", async () => {
    const onPrinted = vi.fn();
    const host = inspector(FIELD, { onPrinted });
    await userEvent.click(switchLabel(host, "Hidden when printed"));
    expect(onPrinted.mock.calls).toEqual([[false]]);
  });

  it("keeps the switch off on a file that prints every field, and says why", () => {
    const host = inspector(FIELD, { onPrinted: noop, printDisabled: "This file is PDF/A, which prints every field." });
    expect(switchNamed(host, "Hidden when printed").disabled).toBe(true);
    expect(host.textContent).toContain("This file is PDF/A, which prints every field.");
  });

  it("commits a button's text once", async () => {
    const onCaption = vi.fn();
    const host = inspector({ ...FIELD, kind: "pushButton", caption: "Button" }, { onCaption });
    const input = host.querySelector<HTMLInputElement>('[data-design-field="caption"] input');
    if (input === null) throw new Error("no button text input");
    await userEvent.fill(input, "Send");
    await userEvent.keyboard("{Enter}");
    input.blur();
    expect(onCaption.mock.calls).toEqual([["Send"]]);
  });

  it("takes one reason a line, and asks for one only once there are reasons", async () => {
    const onSeed = vi.fn();
    const host = inspector(
      {
        ...FIELD,
        kind: "signature",
        lock: { action: "none", fields: [] },
        seed: { reasons: [], reasonsRequired: false },
      },
      { onSeed },
    );
    expect(switchNamed(host, "must give one").disabled).toBe(true);
    const area = host.querySelector<HTMLTextAreaElement>(".paper-design-seed textarea");
    if (area === null) throw new Error("no reasons box");
    await userEvent.fill(area, "I approve\n\n  I agree  ");
    area.blur();
    expect(onSeed.mock.calls).toEqual([[{ reasons: ["I approve", "I agree"] }]]);
  });

  it("makes no change for spaces and empty lines alone", async () => {
    const onSeed = vi.fn();
    const host = inspector(
      {
        ...FIELD,
        kind: "signature",
        lock: { action: "none", fields: [] },
        seed: { reasons: ["I agree"], reasonsRequired: false },
      },
      { onSeed },
    );
    const area = host.querySelector<HTMLTextAreaElement>(".paper-design-seed textarea");
    if (area === null) throw new Error("no reasons box");
    await userEvent.fill(area, "I agree\n\n ");
    area.blur();
    expect(onSeed).not.toHaveBeenCalled();
  });
});

describe("the Fields tab's list", () => {
  const rows = ["a", "b", "c"].map((name, i) => ({
    field: `f${i}`,
    widget: `w${i}`,
    page: 0,
    name,
    kind: "text" as const,
    locked: false,
  }));

  it("adds the next row to the selection with Shift and an arrow", async () => {
    const onSelect = vi.fn();
    const host = renderIn(
      <DesignFieldsPanel rows={rows} selected={new Set(["f0"])} pageName={String} onSelect={onSelect} />,
    );
    host.querySelector<HTMLElement>('[data-field="f0"]')?.focus();
    await userEvent.keyboard("{Shift>}{ArrowDown}{/Shift}");
    expect(onSelect).toHaveBeenCalledWith(rows[1], true);
  });

  it("keeps the focus on the row a click chose", async () => {
    const host = renderIn(<DesignFieldsPanel rows={rows} selected={new Set()} pageName={String} onSelect={noop} />);
    const row = host.querySelector<HTMLElement>('[data-field="f1"]');
    if (row === null) throw new Error("no row");
    await userEvent.click(row);
    expect(document.activeElement).toBe(row);
  });
});
