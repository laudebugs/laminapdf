import type { FieldSuggestion } from "@laminapdf/sdk";
import { describe, expect, it } from "vitest";
import type { FieldWords } from "./rules.ts";
import {
  acceptOp,
  choiceHints,
  fromDetected,
  grouped,
  nameFrom,
  restored,
  type Suggestion,
  tally,
} from "./suggestions.ts";

const WORDS: FieldWords = {
  option: (n) => `Option ${n}`,
  button: "Button",
  kind: (kind) => `kind:${kind}`,
  signed: "signed",
  step: (id) => id,
};

/** What the detector reports for a box of `kind` at `bbox` beside `label`. */
function found(
  kind: FieldSuggestion["kind"],
  bbox: [number, number, number, number],
  label?: string,
  extra: Partial<FieldSuggestion> = {},
): FieldSuggestion {
  return {
    kind,
    bbox,
    reason: "underline",
    multiline: false,
    ...(label === undefined ? {} : { label }),
    ...extra,
  } as FieldSuggestion;
}

/** The args of the op `acceptOp` makes for `s`, with one widget per box on page "p". */
function accepted(s: Suggestion): Record<string, unknown> {
  const widgets = s.boxes.map(() => ({ page: "p", rect: { x0: 0, y0: 0, x1: 10, y1: 10 } }));
  return (acceptOp(s, widgets, WORDS) as unknown as { args: Record<string, unknown> }).args;
}

describe("nameFrom", () => {
  it("joins a label's words in lower case with underscores", () => {
    expect(nameFrom("Date first noticed:")).toBe("date_first_noticed");
  });

  it("drops accents and periods, so the name makes no groups", () => {
    expect(nameFrom("Café No. 2")).toBe("cafe_no_2");
  });

  it("gives nothing for a label without letters or digits", () => {
    expect(nameFrom("— : —")).toBeUndefined();
  });
});

describe("fromDetected", () => {
  it("makes one pending suggestion a box, in the detector's order, named from its label", () => {
    const items = fromDetected(
      0,
      [found("text", [72, 100, 200, 18], "Name"), found("date", [72, 130, 100, 18], "Date")],
      [],
    );
    expect(items.map((s) => [s.id, s.type, s.name, s.status])).toEqual([
      ["0-0", "text", "name", "pending"],
      ["0-1", "date", "date", "pending"],
    ]);
  });

  it("names a suggestion apart from the form's fields and the suggestions before it", () => {
    const items = fromDetected(
      1,
      [found("text", [0, 0, 10, 10], "Name"), found("text", [0, 20, 10, 10], "Name")],
      ["name"],
    );
    expect(items.map((s) => s.name)).toEqual(["name_2", "name_3"]);
  });

  it("names a suggestion without a label as the field tools do", () => {
    expect(fromDetected(0, [found("checkBox", [0, 0, 10, 10])], [])[0]?.name).toBe("check_box_1");
  });

  it("joins the buttons of one radio group into one suggestion named from its question", () => {
    const group = { group: 0, question: "Contact by" };
    const [radio] = fromDetected(
      0,
      [found("radio", [0, 0, 10, 10], "Phone", group), found("radio", [0, 20, 10, 10], "Letter", group)],
      [],
    );
    expect([radio?.name, radio?.boxes.map((b) => b.label)]).toEqual(["contact_by", ["Phone", "Letter"]]);
  });

  it("keeps a box in top-left page space, as [x0, y0, x1, y1]", () => {
    expect(fromDetected(0, [found("text", [72, 100, 200, 18], "Name")], [])[0]?.boxes[0]?.rect).toEqual([
      72, 100, 272, 118,
    ]);
  });
});

describe("choiceHints and grouped", () => {
  const items = fromDetected(
    0,
    [
      found("checkBox", [72, 100, 10, 10], "Contact: Phone"),
      found("checkBox", [160, 100, 10, 10], "Contact: Letter"),
      found("text", [72, 140, 200, 18], "Name"),
    ],
    [],
  );

  it("hints that check boxes side by side are one choice", () => {
    expect(choiceHints(items).map((run) => run.map((s) => s.id))).toEqual([["0-0", "0-1"]]);
  });

  it("makes them one radio group named from what their labels share, an option each", () => {
    const merged = grouped(items, ["0-0", "0-1"], []);
    const radio = merged[0];
    expect([merged.length, radio?.type, radio?.name, radio?.boxes.map((b) => b.label)]).toEqual([
      2,
      "radio",
      "contact",
      ["Phone", "Letter"],
    ]);
  });

  it("changes nothing for one suggestion", () => {
    expect(grouped(items, ["0-0"], [])).toEqual(items);
  });

  it("leaves out a text suggestion among the ones chosen", () => {
    expect(grouped(items, ["0-0", "0-2"], [])).toEqual(items);
  });

  it("gives no hint for check boxes far apart", () => {
    const apart = fromDetected(0, [found("checkBox", [72, 100, 10, 10]), found("checkBox", [72, 400, 10, 10])], []);
    expect(choiceHints(apart)).toEqual([]);
  });
});

describe("acceptOp", () => {
  it("makes a date field a text field with its pattern, in one op", () => {
    const [date] = fromDetected(0, [found("date", [0, 0, 100, 18], "Date of visit")], []);
    expect(date === undefined ? undefined : accepted(date)).toMatchObject({
      name: "date_of_visit",
      kind: { type: "text" },
      format: { type: "date", pattern: "mm/dd/yyyy" },
      tooltip: "Date of visit",
    });
  });

  it("makes a radio group's buttons export their option labels", () => {
    const group = { group: 0, question: "Size" };
    const [radio] = fromDetected(
      0,
      [found("radio", [0, 0, 10, 10], "Small", group), found("radio", [0, 20, 10, 10], "Large", group)],
      [],
    );
    const widgets = (radio === undefined ? {} : accepted(radio)).widgets as { export?: string }[];
    expect(widgets.map((w) => w.export)).toEqual(["Small", "Large"]);
  });

  it("makes one box of a radio group whose type was changed to text", () => {
    const group = { group: 0, question: "Size" };
    const [radio] = fromDetected(
      0,
      [found("radio", [0, 0, 10, 10], "Small", group), found("radio", [0, 20, 10, 10], "Large", group)],
      [],
    );
    const args = radio === undefined ? {} : accepted({ ...radio, type: "text" });
    expect((args.widgets as unknown[]).length).toBe(1);
  });

  it("gives a tall text field several lines", () => {
    const [tall] = fromDetected(0, [found("text", [0, 0, 200, 60], "Notes", { multiline: true })], []);
    expect(tall === undefined ? undefined : accepted(tall).flags).toBe(1 << 12);
  });

  it("makes a dropdown of a group's options on its first box", () => {
    const group = { group: 0, question: "Size" };
    const [radio] = fromDetected(
      0,
      [found("radio", [0, 0, 10, 10], "Small", group), found("radio", [0, 20, 10, 10], "Large", group)],
      [],
    );
    const args = radio === undefined ? {} : accepted({ ...radio, type: "dropdown" });
    expect([args.kind, (args.widgets as unknown[]).length]).toEqual([
      { type: "comboBox", options: [{ export: "Small" }, { export: "Large" }] },
      1,
    ]);
  });
});

describe("restored", () => {
  it("renames a suggestion whose name another took while it was rejected", () => {
    const items = fromDetected(0, [found("text", [0, 0, 1, 1], "Date"), found("text", [0, 2, 1, 1], "Name")], []);
    const reviewed = items.map((s, i) => (i === 0 ? { ...s, status: "rejected" as const } : { ...s, name: "date" }));
    expect(restored(reviewed, "0-0", []).map((s) => [s.name, s.status])).toEqual([
      ["date_2", "pending"],
      ["date", "pending"],
    ]);
  });
});

describe("tally", () => {
  it("counts each status", () => {
    const items = fromDetected(
      0,
      [found("text", [0, 0, 1, 1]), found("text", [0, 2, 1, 1]), found("text", [0, 4, 1, 1])],
      [],
    );
    const reviewed = items.map((s, i) => ({
      ...s,
      status: (["pending", "accepted", "rejected"] as const)[i] ?? "pending",
    }));
    expect(tally(reviewed)).toEqual({ pending: 1, accepted: 1, rejected: 1 });
  });
});
