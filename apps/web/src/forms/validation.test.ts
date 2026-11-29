import type { FieldBehaviour } from "@laminapdf/sdk";
import { describe, expect, it } from "vitest";
import { countScripts, reportOf } from "./scripts.ts";
import { exampleOfPattern, entryProblem as problemOf, type Separators } from "./validation.ts";

/** The separator table the viewer passes, as far as these tests need it. */
const SEPARATORS: Separators = { commaDot: { point: "." }, dotComma: { point: "," } };
const entryProblem = (b: FieldBehaviour | undefined, refused: "format" | "range") => problemOf(b, refused, SEPARATORS);

const none = { notHandled: [] as string[] };

describe("what a refused entry says", () => {
  it("writes the example date in the field's own pattern", () => {
    expect([
      exampleOfPattern("mm/dd/yyyy"),
      exampleOfPattern("dd/mm/yy"),
      exampleOfPattern("mmmm d, yyyy"),
      exampleOfPattern("h:MM tt"),
    ]).toEqual(["11/03/2026", "03/11/26", "November 3, 2026", "2:05 pm"]);
  });

  it("names the format a refused date, number or phone should have", () => {
    const date: FieldBehaviour = { ...none, format: { type: "date", pattern: "mmmm d, yyyy" } };
    const phone: FieldBehaviour = { ...none, format: { type: "special", kind: "phone" } };
    const number: FieldBehaviour = {
      ...none,
      format: { type: "number", decimals: 2, separator: "dotComma", negative: "minus", currency: "", prepend: false },
    };
    expect([
      entryProblem(date, "format"),
      entryProblem(phone, "format").message,
      entryProblem(number, "format").message,
    ]).toEqual([
      { message: "Enter a date, like November 3, 2026.", state: "Check date" },
      "Enter a phone number, like 555-123-4567.",
      "Enter a number, like 1234,56.",
    ]);
  });

  it("states a range by the bounds it has", () => {
    const range = (min?: number, max?: number): FieldBehaviour => ({
      ...none,
      validate: { type: "range", ...(min === undefined ? {} : { min }), ...(max === undefined ? {} : { max }) },
    });
    expect([
      entryProblem(range(0, 10000), "range").message,
      entryProblem(range(1), "range").message,
      entryProblem(range(undefined, 5), "range").message,
    ]).toEqual([
      "Enter a number from 0 to 10000.",
      "Enter a number that is at least 1.",
      "Enter a number that is at most 5.",
    ]);
  });
});

describe("the script report", () => {
  const script = (state: "handled" | "not handled", name: string, trigger = "F") =>
    ({ owner: "field", name, trigger, bytes: 10, state }) as never;

  it("has no notice when every script is handled, and counts them for the status bar", () => {
    const all = [script("handled", "a"), script("handled", "b")];
    expect([reportOf(all), countScripts(all)]).toEqual([undefined, { handled: 2, skipped: 0 }]);
  });

  it("lists the skipped scripts first, and each field to check once", () => {
    const report = reportOf([
      script("handled", "total", "C"),
      script("not handled", "ref"),
      script("not handled", "ref", "K"),
      { owner: "document", trigger: "named:hello", bytes: 5, state: "not handled" } as never,
    ]);
    expect([
      report?.handled,
      report?.skipped,
      report?.fields,
      report?.rows.map((r) => [r.where, r.what, r.state]),
    ]).toEqual([
      1,
      3,
      ["ref"],
      [
        ["ref", "Format", "skipped"],
        ["ref", "Keystroke", "skipped"],
        ["The document", "Named script hello", "skipped"],
        ["total", "Calculation", "handled"],
      ],
    ]);
  });
});
