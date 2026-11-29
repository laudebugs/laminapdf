// What a form's helper calls ask of its controls, with nothing to draw: the on-screen keyboard a
// field wants, and which text a keystroke filter lets through while it is typed. The form layer
// applies them; the engine's own check (`validateField`) decides what is stored when the visit ends.
//
// The names the library sends as plain strings (separator styles, special formats, calculation
// functions) are listed once here; a test pins each list to the Rust side's.

import type { FieldBehaviour } from "@laminapdf/sdk";

/** One helper call of a field's behaviour. */
export type Helper = NonNullable<FieldBehaviour["format"]>;

/** What a formatted field shows for its value, and whether its negative style draws it red. */
export interface ShownText {
  readonly shown: string;
  readonly red: boolean;
}

/** `sepStyle`'s names, with each style's decimal point and thousands separators. */
export const SEPARATORS = {
  commaDot: { point: ".", group: "," },
  dot: { point: ".", group: "" },
  dotComma: { point: ",", group: "." },
  comma: { point: ",", group: "" },
  apostropheDot: { point: ".", group: "'’" },
} as const;

/** The special formats' names. */
export const SPECIAL_KINDS = ["zip", "zipPlus4", "phone", "ssn"] as const;

/** The calculation functions' names. */
export const CALC_FUNCTIONS = ["sum", "average", "product", "minimum", "maximum"] as const;

/** The helper that says what a field takes: its keystroke check, else its format. */
export function helperOf(behaviour: FieldBehaviour | undefined): Helper | undefined {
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

/** A date's characters: digits and letters (month names), spaces and the usual separators. */
const DATE_KEYS = /^[\p{L}\d\s./,\-:]*$/u;
/** A time's: digits, the separators and am or pm. */
const TIME_KEYS = /^[\p{L}\d\s:.]*$/u;

/** The text a special format's keystroke check lets through. */
const SPECIAL_KEYS: Record<(typeof SPECIAL_KINDS)[number], RegExp> = {
  zip: /^[\d\s-]*$/,
  zipPlus4: /^[\d\s-]*$/,
  phone: /^[\d\s().+-]*$/,
  ssn: /^[\d\s-]*$/,
};

/**
 * `text` without `mark` (a currency or a %) where it stands as typed so far: a whole mark at the start,
 * or the start of one at the end ("12 E" for " EUR"), so a mark can be typed one key at a time.
 */
function withoutMark(text: string, mark: string, first: boolean): string {
  if (mark === "") return text;
  if (first) {
    for (let k = Math.min(mark.length, text.length); k > 0; k--) {
      if (text.startsWith(mark.slice(0, k))) return text.slice(k);
    }
    return text;
  }
  for (let i = 0; i < text.length; i++) if (mark.startsWith(text.slice(i))) return text.slice(0, i);
  return text;
}

/** `text` without one leading sign, and which it was ("" for none). */
function withoutSign(text: string): [string, string] {
  const sign = text.startsWith("-") || text.startsWith("(") ? text.charAt(0) : "";
  return [sign === "" ? text : text.slice(1), sign];
}

/** `chars` as a regular expression class, or one that matches nothing when there are none. */
function classOf(chars: string): string {
  return chars === "" ? "(?!)" : `[${chars.replace(/[\\\]^-]/g, "\\$&")}]`;
}

/**
 * Whether `next` can still become a number in the style: one sign (before or after the mark), digits,
 * grouping only between digits, one point, and the mark typed so far.
 */
function acceptsNumber(next: string, style: string, mark: string, markFirst: boolean): boolean {
  const { point, group } = SEPARATORS[style as keyof typeof SEPARATORS] ?? SEPARATORS.commaDot;
  let [rest, sign] = withoutSign(next);
  rest = withoutMark(rest, mark, markFirst);
  if (sign === "") [rest, sign] = withoutSign(rest);
  if (sign === "(" && rest.endsWith(")")) rest = rest.slice(0, -1);
  const [g, p] = [classOf(group), classOf(point)];
  return new RegExp(`^(?:\\d+(?:${g}\\d+)*(?:${g}|${p}\\d*)?|${p}\\d*)?$`).test(rest);
}

/** Whether `next`, the field's text with a keystroke in it, can still become a value its keystroke check takes. */
export function acceptsTyping(behaviour: FieldBehaviour | undefined, next: string): boolean {
  const helper = behaviour?.keystroke;
  switch (helper?.type) {
    case "number":
      return acceptsNumber(next, helper.separator, helper.currency, helper.prepend);
    case "percent":
      return acceptsNumber(next, helper.separator, "%", helper.prepend);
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
