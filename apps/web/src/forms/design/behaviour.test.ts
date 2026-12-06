import type { FieldBehaviour, FormField } from "@laminapdf/sdk";
import { describe, expect, it } from "vitest";
import { behaviourOp, behaviourView, calculatedRows, changePart } from "./behaviour.ts";

/** A behaviour with nothing but `parts`. */
function behaviour(parts: Partial<FieldBehaviour>): FieldBehaviour {
  return { notHandled: [], ...parts } as FieldBehaviour;
}

describe("behaviourView", () => {
  it("shows a field without behaviour as having none", () => {
    expect(behaviourView(undefined)).toEqual({});
  });

  it("shows a currency format, a range and a sum as the sections edit them", () => {
    const view = behaviourView(
      behaviour({
        format: { type: "number", decimals: 2, separator: "commaDot", negative: "minus", currency: "$", prepend: true },
        validate: { type: "range", min: 0 },
        calculate: { type: "calculate", function: "sum", fields: ["rent", "deposit"] },
      }),
    );
    expect(view).toEqual({
      format: { type: "number", decimals: 2, separator: "commaDot", negative: "minus", currency: "$", prepend: true },
      validate: { min: 0, max: undefined },
      calculate: { function: "sum", fields: ["rent", "deposit"] },
    });
  });

  it("says a format in a style the reader doesn't know is a script, and shows no format", () => {
    const view = behaviourView(
      behaviour({
        format: { type: "number", decimals: 2, separator: "unknown", negative: "minus", currency: "", prepend: false },
      }),
    );
    expect(view).toEqual({ format: undefined, validate: undefined, calculate: undefined, script: true });
  });

  it("says nothing of a script when the reader gives the triggers without one as null", () => {
    const view = behaviourView(
      behaviour({
        keystroke: null,
        validate: null,
        calculate: { type: "calculate", function: "sum", fields: ["a"] },
      } as unknown as Partial<FieldBehaviour>),
    );
    expect(view.script).toBeUndefined();
  });

  it("shows a range's open end, which the reader gives as null, as empty", () => {
    const view = behaviourView(
      behaviour({ validate: { type: "range", min: 5, max: null } } as unknown as Partial<FieldBehaviour>),
    );
    expect(view.validate).toEqual({ min: 5, max: undefined });
  });

  it("says a trigger that isn't a helper call is a script", () => {
    expect(behaviourView(behaviour({ notHandled: ["keystroke"] } as Partial<FieldBehaviour>)).script).toBe(true);
  });
});

describe("behaviourOp", () => {
  it("leaves a plain number's currency out", () => {
    const op = behaviourOp("f1.0", {
      format: { type: "number", decimals: 0, separator: "dot", negative: "minus", currency: "", prepend: true },
    });
    expect(op).toEqual({
      op: "setFieldBehaviour",
      args: { field: "f1.0", format: { type: "number", decimals: 0, separator: "dot", negative: "minus" } },
    });
  });

  it("writes only the ends a range has", () => {
    expect(behaviourOp("f1.0", { validate: { max: 10 } })).toEqual({
      op: "setFieldBehaviour",
      args: { field: "f1.0", validate: { max: 10 } },
    });
  });

  it("takes a calculation away with null", () => {
    expect(behaviourOp("f1.0", { calculate: null })).toEqual({
      op: "setFieldBehaviour",
      args: { field: "f1.0", calculate: null },
    });
  });

  it("names the part a change sets", () => {
    expect(changePart({ validate: null })).toBe("validate");
  });
});

describe("calculatedRows", () => {
  it("names the calculated fields in order and drops an ID no field has", () => {
    const fields = [
      { id: "f1.0", name: "subtotal" },
      { id: "f2.0", name: "total" },
    ] as FormField[];
    expect(calculatedRows(["f2.0", "f9.0", "f1.0"], fields)).toEqual([
      { id: "f2.0", name: "total" },
      { id: "f1.0", name: "subtotal" },
    ]);
  });
});
