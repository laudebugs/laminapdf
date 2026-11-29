// What a refused entry says (Paper P02): which kind of answer the field takes, with an example in its
// own format, and the word the Fields tab shows beside it. The format comes from the field's helper
// calls (E8f); nothing here runs a script. No package value is imported, so the tests run in Node.

import type { FieldBehaviour } from "@laminapdf/sdk";
import { laterMessage } from "@laminapdf/ui/editing";

/** A field's entry that was refused: the message under the field, and the Fields tab's word for it. */
export interface EntryProblem {
  readonly message: string;
  readonly state: string;
}

/** One helper call of a field's behaviour. */
type Helper = NonNullable<FieldBehaviour["format"]>;

/** The date the examples show: 3 November 2026, a Tuesday. */
const SAMPLE = { year: 2026, month: 11, day: 3, hour: 14, minute: 5, second: 9 } as const;
const MONTHS = [
  "January",
  "February",
  "March",
  "April",
  "May",
  "June",
  "July",
  "August",
  "September",
  "October",
  "November",
  "December",
] as const;
const DAYS = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"] as const;

const two = (n: number): string => String(n).padStart(2, "0");

/** The sample date written in `pattern` (Acrobat's `mmmm d, yyyy`, `dd/mm/yy`, …); a time's `HH:MM tt` too. */
export function exampleOfPattern(pattern: string): string {
  const { year, month, day, hour, minute, second } = SAMPLE;
  const weekday = 2;
  const tokens: Record<string, string> = {
    yyyy: String(year),
    yy: two(year % 100),
    mmmm: MONTHS[month - 1] ?? "",
    mmm: (MONTHS[month - 1] ?? "").slice(0, 3),
    mm: two(month),
    m: String(month),
    dddd: DAYS[weekday] ?? "",
    ddd: (DAYS[weekday] ?? "").slice(0, 3),
    dd: two(day),
    d: String(day),
    HH: two(hour),
    H: String(hour),
    hh: two(hour - 12),
    h: String(hour - 12),
    MM: two(minute),
    M: String(minute),
    ss: two(second),
    s: String(second),
    tt: "pm",
  };
  return pattern.replace(/yyyy|yy|mmmm|mmm|mm|m|dddd|ddd|dd|d|HH|H|hh|h|MM|M|ss|s|tt/g, (t) => tokens[t] ?? t);
}

/** A number with `decimals` places as the helper's separators write it: `1234.56`, `1.234,56`. */
function exampleOfNumber(decimals: number, separator: string): string {
  const point = separator === "dotComma" || separator === "comma" ? "," : ".";
  const digits = "5678".slice(0, Math.min(decimals, 4));
  return `1234${digits === "" ? "" : point + digits}`;
}

const SPECIAL = {
  zip: { id: "form.check.zip", example: "12345" },
  zipPlus4: { id: "form.check.zip", example: "12345-6789" },
  phone: { id: "form.check.phone", example: "555-123-4567" },
  ssn: { id: "form.check.ssn", example: "123-45-6789" },
} as const;

/** The helper that decides what a field takes, for a refusal by its format. */
function formatOf(b: FieldBehaviour | undefined): Helper | undefined {
  return b?.format ?? b?.keystroke;
}

/** The message for a text its field's `helper` refused. */
function formatMessage(helper: Helper | undefined): EntryProblem {
  switch (helper?.type) {
    case "date":
      return problem("form.check.date", "date", exampleOfPattern(helper.pattern));
    case "time":
      return problem("form.check.time", "time", exampleOfPattern(helper.pattern));
    case "number":
      return problem("form.check.number", "number", exampleOfNumber(helper.decimals, helper.separator));
    case "percent":
      return problem("form.check.percent", "number", exampleOfNumber(helper.decimals, helper.separator));
    case "special": {
      const special = SPECIAL[helper.kind as keyof typeof SPECIAL] ?? SPECIAL.zip;
      return problem(special.id, "value", special.example);
    }
    default:
      return { message: laterMessage("form.check.other"), state: laterMessage("form.state.check.value") };
  }
}

/** A message for `id` with `example`, and the Fields tab's word for `state`. */
function problem(
  id:
    | "form.check.date"
    | "form.check.time"
    | "form.check.number"
    | "form.check.percent"
    | "form.check.zip"
    | "form.check.phone"
    | "form.check.ssn",
  state: "date" | "time" | "number" | "value",
  example: string,
): EntryProblem {
  return {
    message: laterMessage(id, { example }),
    state: laterMessage(`form.state.check.${state}`),
  };
}

/** The message for a text outside the field's range. */
function rangeMessage(helper: Helper | undefined): EntryProblem {
  const state = laterMessage("form.state.check.value");
  if (helper?.type !== "range") return { message: laterMessage("form.check.other"), state };
  // A bound the form doesn't set comes as absent or null.
  const { min, max } = helper;
  if (typeof min === "number" && typeof max === "number") {
    return { message: laterMessage("form.check.range.between", { min, max }), state };
  }
  if (typeof min === "number") return { message: laterMessage("form.check.range.least", { min }), state };
  if (typeof max === "number") return { message: laterMessage("form.check.range.most", { max }), state };
  return { message: laterMessage("form.check.other"), state };
}

/** What a refusal (`format` or `range`) of an entry in a field with `behaviour` says. */
export function entryProblem(behaviour: FieldBehaviour | undefined, refused: string): EntryProblem {
  return refused === "range" ? rangeMessage(behaviour?.validate) : formatMessage(formatOf(behaviour));
}
