// What a form's helper calls ask of its controls, with nothing to draw: the on-screen keyboard a
// field wants, and which text a keystroke filter lets through while it is typed. The form layer
// applies them; the engine's own check (`validateField`) decides what is stored when the visit ends.

import type { FieldBehaviour } from "@laminapdf/sdk";

/** One helper call of a field's behaviour. */
type Helper = NonNullable<FieldBehaviour["format"]>;

/** The helper that says what a field takes: its keystroke check, else its format. */
function helperOf(behaviour: FieldBehaviour | undefined): Helper | undefined {
  return behaviour?.keystroke ?? behaviour?.format;
}

/** The `inputmode` a field's format asks for: a numeric keyboard for numbers, a dial pad for a phone. */
export function inputModeOf(behaviour: FieldBehaviour | undefined): "decimal" | "numeric" | "tel" | undefined {
  const helper = helperOf(behaviour) ?? behaviour?.validate;
  switch (helper?.type) {
    case "number":
    case "percent":
    case "range":
      return "decimal";
    case "special":
      return helper.kind === "phone" ? "tel" : "numeric";
    default:
      return undefined;
  }
}

/** Whether the helper makes its field's value a number: it draws right-aligned, in tabular figures. */
export function isNumeric(behaviour: FieldBehaviour | undefined): boolean {
  const type = (helperOf(behaviour) ?? behaviour?.validate)?.type;
  return type === "number" || type === "percent" || type === "range" || type === "calculate";
}

/** Characters a number may hold while it is typed: digits, separators, a sign, a currency and a percent. */
const NUMBER_KEYS = /^[^\p{L}]*$/u;
/** A date's: digits and letters (month names), spaces and the usual separators. */
const DATE_KEYS = /^[\p{L}\d\s./,\-:]*$/u;
/** A time's: digits, the separators and am or pm. */
const TIME_KEYS = /^[\p{L}\d\s:.]*$/u;

/** The text a special format's keystroke check lets through. */
const SPECIAL_KEYS = {
  zip: /^[\d\s-]*$/,
  zipPlus4: /^[\d\s-]*$/,
  phone: /^[\d\s().+-]*$/,
  ssn: /^[\d\s-]*$/,
} as const;

/** Whether `next`, the field's text with a keystroke in it, can still become a value its keystroke check takes. */
export function acceptsTyping(behaviour: FieldBehaviour | undefined, next: string): boolean {
  const helper = behaviour?.keystroke;
  switch (helper?.type) {
    case "number":
    case "percent": {
      const own = helper.type === "number" ? helper.currency : "";
      // A currency symbol may hold letters ("EUR"): it is taken out before the letters are refused.
      const bare = own === "" ? next : next.split(own).join("");
      return NUMBER_KEYS.test(bare);
    }
    case "date":
      return DATE_KEYS.test(next);
    case "time":
      return TIME_KEYS.test(next);
    case "special":
      return (SPECIAL_KEYS[helper.kind as keyof typeof SPECIAL_KEYS] ?? /^.*$/).test(next);
    default:
      return true;
  }
}
