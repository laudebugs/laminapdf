// Form design's inspector and Fields tab, in a real browser: a text committed with Enter and then
// left by a blur is one edit, and a Shift arrow in the list adds to the selection.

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
