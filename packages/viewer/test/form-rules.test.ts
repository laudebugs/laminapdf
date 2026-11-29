// biome-ignore-all lint/correctness/noNodejsModules: this Node-only test reads the Rust source whose lists it pins.
import { readFileSync } from "node:fs";
import type { FieldBehaviour } from "@laminapdf/sdk";
import { describe, expect, it } from "vitest";
import { acceptsTyping, CALC_FUNCTIONS, inputModeOf, SEPARATORS, SPECIAL_KINDS } from "../src/layers/form-rules.js";

const none = { notHandled: [] as string[] };
const number = (extra: Record<string, unknown> = {}): FieldBehaviour => ({
  ...none,
  keystroke: {
    type: "number",
    decimals: 2,
    separator: "commaDot",
    negative: "minus",
    currency: "$",
    prepend: true,
    ...extra,
  },
});

/** Whether every prefix of `text`, typed one key at a time, is taken. */
function typed(behaviour: FieldBehaviour, text: string): boolean {
  return [...text].every((_, i) => acceptsTyping(behaviour, text.slice(0, i + 1)));
}

describe("a field's helper calls and its controls", () => {
  it("asks for a numeric keyboard for numbers and a dial pad for a phone", () => {
    expect(inputModeOf(number())).toBe("decimal");
    expect(inputModeOf({ ...none, format: { type: "special", kind: "phone" } })).toBe("tel");
    expect(inputModeOf({ ...none, format: { type: "special", kind: "zip" } })).toBe("numeric");
    expect(inputModeOf({ ...none, format: { type: "date", pattern: "mm/dd/yyyy" } })).toBeUndefined();
    expect(inputModeOf(undefined)).toBeUndefined();
  });

  it("takes a number typed one key at a time, with its currency first", () => {
    expect([typed(number(), "$1,234.50"), typed(number(), "-12.5"), typed(number(), "(12)")]).toEqual([
      true,
      true,
      true,
    ]);
  });

  it("refuses letters, symbols, a second point and a stray currency in a number", () => {
    const refused = ["12a", "1#", "1!", "1*", "1😀", "1.2.3", "12$4", ",", "1,,,2", "1 2", "(-(", "--1", "1,.5"];
    expect(refused.map((text) => acceptsTyping(number(), text))).toEqual(refused.map(() => false));
  });

  it("takes the minus before or after the currency, and a number written with parentheses", () => {
    expect([typed(number(), "-$12.5"), typed(number(), "$-12.5"), typed(number(), "($12.5)")]).toEqual([
      true,
      true,
      true,
    ]);
  });

  it("takes a currency written after the number a key at a time, like ' EUR'", () => {
    const euros = number({ separator: "dotComma", currency: " EUR", prepend: false });
    expect([
      typed(euros, "1.234,50 EUR"),
      acceptsTyping(euros, "12,50 USD"),
      acceptsTyping(euros, "12,50 EURO"),
    ]).toEqual([true, false, false]);
  });

  it("takes a percentage with its sign, and groups by the separator style", () => {
    const percent: FieldBehaviour = {
      ...none,
      keystroke: { type: "percent", decimals: 1, separator: "commaDot", prepend: false },
    };
    expect([
      typed(percent, "12.5%"),
      acceptsTyping(percent, "12.5%%"),
      typed(number({ separator: "apostropheDot" }), "$1'234.5"),
    ]).toEqual([true, false, true]);
  });

  it("lets a date take month names and separators only", () => {
    const date: FieldBehaviour = { ...none, keystroke: { type: "date", pattern: "mmmm d, yyyy" } };
    expect([typed(date, "March 3, 2026"), typed(date, "3/3/2026"), acceptsTyping(date, "3#3")]).toEqual([
      true,
      true,
      false,
    ]);
  });

  it("keeps each special format to its own characters", () => {
    const special = (kind: string): FieldBehaviour => ({ ...none, keystroke: { type: "special", kind } });
    expect([
      typed(special("zip"), "12345-67"),
      acceptsTyping(special("zip"), "12a"),
      typed(special("phone"), "(555) 123-4567"),
      typed(special("ssn"), "123-45-6789"),
    ]).toEqual([true, false, true, true]);
  });

  it("takes anything from a field with no keystroke check", () => {
    expect(acceptsTyping({ ...none, format: { type: "date", pattern: "mm/dd/yyyy" } }, "anything")).toBe(true);
    expect(acceptsTyping(undefined, "anything")).toBe(true);
  });
});

/** The strings `fn`'s match arms in the Rust source return, in order. */
function rustNames(fn: string): string[] {
  const path = new URL("../../../crates/laminapdf-wasm/src/form_behaviour.rs", import.meta.url);
  const source = readFileSync(path, "utf8");
  const start = source.indexOf(`const fn ${fn}(`);
  const body = source.slice(start, source.indexOf("\n}\n", start));
  return [...body.matchAll(/=> "(\w+)"/g)].map((m) => m[1] ?? "").filter((name) => name !== "unknown");
}

/** Whether `fn`'s match ends in a wildcard that says "unknown", so a variant added later isn't sent as another's name. */
function rustSaysUnknown(fn: string): boolean {
  const path = new URL("../../../crates/laminapdf-wasm/src/form_behaviour.rs", import.meta.url);
  const source = readFileSync(path, "utf8");
  const start = source.indexOf(`const fn ${fn}(`);
  return source.slice(start, source.indexOf("\n}\n", start)).includes('_ => "unknown"');
}

describe("the names the library sends as strings", () => {
  it('are the ones the viewer lists, as far as Rust names them; a variant Rust sends as "unknown" is the reader\'s fallback', () => {
    expect([Object.keys(SEPARATORS).sort(), [...SPECIAL_KINDS].sort(), [...CALC_FUNCTIONS].sort()]).toEqual([
      rustNames("separator").sort(),
      rustNames("special").sort(),
      rustNames("function").sort(),
    ]);
  });

  it("end each Rust match in an unknown arm, so a variant added later isn't sent as the last name", () => {
    expect(["separator", "special", "function"].map(rustSaysUnknown)).toEqual([true, true, true]);
  });
});
