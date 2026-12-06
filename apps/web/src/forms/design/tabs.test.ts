import type { FormField, TabOrder } from "@laminapdf/sdk";
import { describe, expect, it } from "vitest";
import {
  badgesOf,
  movedBy,
  nearbyText,
  nextUnlabelled,
  orderName,
  type PageText,
  pickedOrder,
  placedAt,
  spokenOf,
  stopsOf,
  tabOp,
} from "./tabs.ts";

const STATES = { checked: "checked", notChecked: "not checked", blank: "blank" };

/** A field on page 0 with one widget, `w` plus its ID's number. */
function field(id: string, name: string, extra: Partial<FormField> = {}): FormField {
  return {
    id,
    name,
    kind: "text",
    widgets: [{ id: `w${id}`, page: 0, rect: [0, 0, 10, 10] }],
    ...extra,
  } as unknown as FormField;
}

/** A run of `text` on `line` with box `bounds`. */
const run = (text: string, bounds: [number, number, number, number], line = 0): PageText => ({ text, bounds, line });

describe("the tab order list", () => {
  it("names a page without /Tabs a custom order", () => {
    expect([orderName("row"), orderName("column"), orderName("structure"), orderName(undefined)]).toEqual([
      "rows",
      "columns",
      "structure",
      "custom",
    ]);
  });

  it("lists each stop with its field's name and label, and drops a widget of no field", () => {
    const order = {
      widgets: [
        { widget: "w2", field: "2" },
        { widget: "w9", field: "9" },
        { widget: "w1", field: "1" },
      ],
    } as TabOrder;
    const fields = [field("1", "first", { tooltip: "First name" }), field("2", "second")];
    expect(stopsOf(order, fields)).toEqual([
      { widget: "w2", field: "2", name: "second", label: "" },
      { widget: "w1", field: "1", name: "first", label: "First name" },
    ]);
  });

  it("numbers the badges from 1 and notes the stops without a label", () => {
    const stops = [
      { widget: "a", field: "1", name: "x", label: "X" },
      { widget: "b", field: "2", name: "y", label: "" },
    ];
    expect([...badgesOf(stops, "No label")]).toEqual([
      ["a", { stop: 1 }],
      ["b", { stop: 2, note: "No label" }],
    ]);
  });
});

describe("custom orders", () => {
  it("moves a stop down one place, and leaves the order as it is past either end", () => {
    expect(movedBy(["a", "b", "c"], "a", 1)).toEqual(["b", "a", "c"]);
    expect(movedBy(["a", "b", "c"], "a", -1)).toEqual(["a", "b", "c"]);
  });

  it("puts a stop at a place typed beyond the last as the last", () => {
    expect(placedAt(["a", "b", "c"], "a", 9)).toEqual(["b", "c", "a"]);
  });

  it("puts the widgets clicked first, in the order clicked, and keeps the rest's order", () => {
    expect(pickedOrder(["a", "b", "c", "d"], ["c", "a"])).toEqual(["c", "a", "b", "d"]);
  });

  it("makes a custom setTabOrder of the widgets, and a named one of an order", () => {
    expect(tabOp("p1", ["b", "a"])).toEqual({
      op: "setTabOrder",
      args: { page: "p1", order: { type: "custom", widgets: ["b", "a"] } },
    });
    expect(tabOp("p1", "rows")).toEqual({ op: "setTabOrder", args: { page: "p1", order: { type: "rows" } } });
  });
});

describe("nearbyText", () => {
  it("takes the words before a field on its line, without the colon", () => {
    const runs = [
      run("Your", [10, 100, 40, 112]),
      run("name:", [42, 100, 80, 112]),
      run("Other", [300, 100, 340, 112]),
    ];
    expect(nearbyText(runs, [90, 98, 250, 114])).toBe("Your name");
  });

  it("takes the line above a field when nothing is beside it", () => {
    const runs = [run("You may enter with a key", [100, 80, 260, 92], 3)];
    expect(nearbyText(runs, [100, 96, 112, 108])).toBe("You may enter with a key");
  });

  it("finds nothing more than an inch away, and skips the text inside the field", () => {
    const runs = [run("Far away", [400, 400, 450, 412]), run("42", [92, 100, 100, 112])];
    expect(nearbyText(runs, [90, 98, 250, 114])).toBeUndefined();
  });
});

describe("what a screen reader says", () => {
  it("says a check box that is off is not checked", () => {
    const box = field("1", "key", { kind: "checkBox", value: { type: "button", value: "Off" } } as Partial<FormField>);
    expect(spokenOf(box, "check box", STATES)).toBe("check box, not checked");
  });

  it("says an empty text field is blank", () => {
    expect(spokenOf(field("1", "name"), "text field", STATES)).toBe("text field, blank");
  });
});

describe("nextUnlabelled", () => {
  it("goes to the next field without a label after the current one, round to the first", () => {
    const fields = [field("1", "a"), field("2", "b", { tooltip: "B" }), field("3", "c")];
    expect(nextUnlabelled(fields, "1")?.id).toBe("3");
    expect(nextUnlabelled(fields, "3")?.id).toBe("1");
  });
});
