import type { FieldBehaviour } from "@laminapdf/sdk";
import { describe, expect, it } from "vitest";
import { acceptsTyping, inputModeOf } from "../src/layers/form-rules.js";

const none = { notHandled: [] as string[] };
const number = (extra: Partial<FieldBehaviour> = {}): FieldBehaviour => ({
  ...none,
  keystroke: { type: "number", decimals: 2, separator: "commaDot", negative: "minus", currency: "$", prepend: true },
  ...extra,
});

describe("a field's helper calls and its controls", () => {
  it("asks for a numeric keyboard for numbers and a dial pad for a phone", () => {
    expect(inputModeOf(number())).toBe("decimal");
    expect(inputModeOf({ ...none, format: { type: "special", kind: "phone" } })).toBe("tel");
    expect(inputModeOf({ ...none, format: { type: "special", kind: "zip" } })).toBe("numeric");
    expect(inputModeOf({ ...none, format: { type: "date", pattern: "mm/dd/yyyy" } })).toBeUndefined();
    expect(inputModeOf(undefined)).toBeUndefined();
  });

  it("lets a number take digits and its separators, and refuses letters", () => {
    expect([
      acceptsTyping(number(), "12."),
      acceptsTyping(number(), "$1,234.5"),
      acceptsTyping(number(), "12a"),
    ]).toEqual([true, true, false]);
  });

  it("lets a currency with letters in it through", () => {
    const euros = number({
      keystroke: {
        type: "number",
        decimals: 2,
        separator: "comma",
        negative: "minus",
        currency: " EUR",
        prepend: false,
      },
    });
    expect([acceptsTyping(euros, "12,50 EUR"), acceptsTyping(euros, "12,50 USD")]).toEqual([true, false]);
  });

  it("lets a date take month names and separators only", () => {
    const date: FieldBehaviour = { ...none, keystroke: { type: "date", pattern: "mmmm d, yyyy" } };
    expect([acceptsTyping(date, "March 3, 2026"), acceptsTyping(date, "3/3/2026"), acceptsTyping(date, "3#3")]).toEqual(
      [true, true, false],
    );
  });

  it("keeps each special format to its own characters", () => {
    const special = (kind: string): FieldBehaviour => ({ ...none, keystroke: { type: "special", kind } });
    expect([
      acceptsTyping(special("zip"), "12345-67"),
      acceptsTyping(special("zip"), "12a"),
      acceptsTyping(special("phone"), "(555) 123-4567"),
      acceptsTyping(special("ssn"), "123-45-6789"),
    ]).toEqual([true, false, true, true]);
  });

  it("takes anything from a field with no keystroke check", () => {
    expect(acceptsTyping({ ...none, format: { type: "date", pattern: "mm/dd/yyyy" } }, "anything")).toBe(true);
    expect(acceptsTyping(undefined, "anything")).toBe(true);
  });
});
