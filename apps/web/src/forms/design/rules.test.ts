import type { FormField } from "@laminapdf/sdk";
import { describe, expect, it } from "vitest";
import {
  copiedRect,
  copyName,
  copyOp,
  createOp,
  type DesignWords,
  designItems,
  designRows,
  FLAGS,
  flagsWith,
  freeName,
  inspectorField,
  lockOp,
  nameProblem,
  userRect,
  widgetRects,
} from "./rules.ts";

const WORDS: DesignWords = {
  option: (n) => `Option ${n}`,
  button: "Button",
  kind: (kind) => `kind:${kind}`,
  signed: "signed",
};

/** A field of `kind` named `name` with one widget. */
function field(name: string, kind: FormField["kind"], extra: Partial<FormField> = {}): FormField {
  return {
    id: `f-${name}`,
    shared: [],
    name,
    kind,
    flags: 0,
    readOnly: false,
    required: false,
    options: [],
    onStates: [],
    signed: false,
    widgets: [{ id: `w-${name}`, page: 0, rect: [10, 20, 110, 40], flags: 0 }],
    ...extra,
  } as FormField;
}

const PAGE = { width: 600, height: 800 };

describe("names", () => {
  it("numbers a new field's name past the ones taken", () => {
    expect(freeName("text", [])).toBe("text_1");
    expect(freeName("text", ["text_1", "text_2"])).toBe("text_3");
  });

  it("never gives a name that is a group of another field's, or inside one", () => {
    expect(freeName("address", ["address_1.city"])).toBe("address_2");
  });

  it("numbers a copy from its name without the number it has", () => {
    expect(copyName("email", ["email"])).toBe("email_2");
    expect(copyName("email_2", ["email", "email_2", "email_3"])).toBe("email_4");
  });

  it("says another field has the name typed, and keeps the field's own", () => {
    const fields = [field("repair_type", "comboBox"), field("name", "text")];
    expect(nameProblem("repair_type", fields[1] as FormField, fields)).toEqual({ kind: "taken", other: "repair_type" });
    expect(nameProblem("name", fields[1] as FormField, fields)).toBeUndefined();
  });

  it("says a name with an empty part or a control character is invalid", () => {
    const fields = [field("a", "text")];
    const a = fields[0] as FormField;
    expect(nameProblem("", a, fields)).toEqual({ kind: "invalid" });
    expect(nameProblem("a..b", a, fields)).toEqual({ kind: "invalid" });
    expect(nameProblem("a\u0007", a, fields)).toEqual({ kind: "invalid" });
  });
});

describe("what a tool draws", () => {
  it("places a click at the tool's default size", () => {
    expect(widgetRects("text", { point: [100, 100] }, PAGE)).toEqual([[100, 100, 250, 120]]);
  });

  it("uses the box dragged out, and the default size for a side too small", () => {
    expect(widgetRects("text", { rect: [50, 60, 300, 90] }, PAGE)).toEqual([[50, 60, 300, 90]]);
    expect(widgetRects("check", { rect: [50, 60, 52, 62] }, PAGE)).toEqual([[50, 60, 64, 74]]);
  });

  it("keeps a field on the page", () => {
    expect(widgetRects("text", { point: [590, 795] }, PAGE)).toEqual([[450, 780, 600, 800]]);
  });

  it("stacks a radio group's buttons below the first, all on the page", () => {
    const rects = widgetRects("radio", { point: [100, 790] }, PAGE);
    expect(rects).toHaveLength(2);
    expect(rects[1]?.[1]).toBeGreaterThan(rects[0]?.[1] ?? 0);
    expect(Math.max(...rects.map((r) => r[3]))).toBeLessThanOrEqual(800);
  });
});

describe("the ops", () => {
  const toUser = ([x, y]: readonly [number, number]) => ({ x, y: 800 - y });

  it("maps page space to a user-space rectangle with its corners in order", () => {
    expect(userRect(toUser, [10, 20, 110, 40])).toEqual({ x0: 10, y0: 760, x1: 110, y1: 780 });
  });

  it("makes a text field with its name and widget", () => {
    const rect = userRect(toUser, [10, 20, 110, 40]);
    expect(createOp("text", "text_1", [{ page: "p1.0", rect }], WORDS)).toEqual({
      op: "createField",
      args: { name: "text_1", kind: { type: "text" }, widgets: [{ page: "p1.0", rect }] },
    });
  });

  it("gives a dropdown options, a radio group an export value for each button and a button a caption", () => {
    const rect = userRect(toUser, [10, 20, 110, 40]);
    const widgets = [
      { page: "p1.0", rect },
      { page: "p1.0", rect },
    ];
    const drop = createOp("dropdown", "d", [widgets[0] as (typeof widgets)[number]], WORDS) as unknown as {
      args: { kind: { options: unknown[] } };
    };
    const radio = createOp("radio", "r", widgets, WORDS) as unknown as { args: { widgets: { export: string }[] } };
    const push = createOp("button", "b", [widgets[0] as (typeof widgets)[number]], WORDS) as unknown as {
      args: { kind: { caption: string } };
    };
    expect(drop.args.kind.options).toHaveLength(3);
    expect(radio.args.widgets.map((w) => w.export)).toEqual(["Option 1", "Option 2"]);
    expect(push.args.kind.caption).toBe("Button");
  });

  it("copies a field without the bits that make its kind, keeping a radio button's on state", () => {
    const radio = field("pick", "radioGroup", {
      flags: FLAGS.radio | FLAGS.required,
      widgets: [
        { id: "w1", page: 0, rect: [0, 0, 10, 10], flags: 0, onState: "yes" },
        { id: "w2", page: 0, rect: [0, 20, 10, 30], flags: 0, onState: "no" },
      ],
    } as Partial<FormField>);
    const rect = { x0: 0, y0: 0, x1: 10, y1: 10 };
    const op = copyOp(
      radio,
      "pick_2",
      [
        { page: "p", rect, export: "yes" },
        { page: "p", rect, export: "no" },
      ],
      WORDS,
    ) as unknown as {
      args: { flags: number; widgets: { export: string }[] };
    };
    expect(op.args.flags).toBe(FLAGS.required);
    expect(op.args.widgets.map((w) => w.export)).toEqual(["yes", "no"]);
  });

  it("puts a copy beside what it copies without leaving the page", () => {
    expect(copiedRect([10, 20, 110, 40], PAGE)).toEqual([22, 32, 122, 52]);
    expect(copiedRect([500, 780, 600, 800], PAGE)).toEqual([500, 780, 600, 800]);
  });

  it("sets and clears a flag without giving the kind's bits", () => {
    const combo = field("c", "comboBox", { flags: FLAGS.combo | FLAGS.edit });
    expect(flagsWith(combo, FLAGS.required, true)).toBe(FLAGS.edit | FLAGS.required);
    expect(flagsWith(combo, FLAGS.edit, false)).toBe(0);
  });

  it("writes no lock for none, and no names for every field", () => {
    expect(lockOp({ action: "none", fields: [] })).toEqual({ lock: null });
    expect(lockOp({ action: "all", fields: ["x"] })).toEqual({ lock: { action: "all" } });
    expect(lockOp({ action: "include", fields: ["x"] })).toEqual({ lock: { action: "include", fields: ["x"] } });
  });
});

describe("what is shown", () => {
  it("names each widget and its kind for a screen reader, and marks locked and signed ones", () => {
    const fields = [field("a", "text"), field("sig", "signature", { signed: true })];
    const items = designItems(fields, new Map([["f-a", "Locked"]]), WORDS);
    expect(items.map((i) => [i.label, i.locked])).toEqual([
      ["a, kind:text", true],
      ["sig, kind:signature", true],
    ]);
  });

  it("leaves out a widget no page shows", () => {
    const hidden = field("h", "text", { widgets: [{ id: "w", flags: 0 }] } as Partial<FormField>);
    expect(designItems([hidden], new Map(), WORDS)).toEqual([]);
    expect(designRows([hidden], new Map())).toEqual([]);
  });

  it("lists one row per field, at its first widget", () => {
    expect(designRows([field("a", "text")], new Map())).toEqual([
      { field: "f-a", widget: "w-a", page: 0, name: "a", kind: "text", locked: false },
    ]);
  });

  it("reads a field's position and a signature field's lock for the inspector", () => {
    const sig = field("s", "signature", { lock: { action: "include", fields: ["a"] } } as Partial<FormField>);
    const view = inspectorField(sig, [sig, field("a", "text")], new Map(), WORDS);
    expect(view?.geometry).toEqual({ x: 10, y: 20, width: 100, height: 20 });
    expect(view?.lock).toEqual({ action: "include", fields: ["a"] });
    expect(view?.others).toEqual(["a"]);
  });
});
