// What a refused entry says (Paper P02): which kind of answer the field takes, with an example in its
// own format, and the word the Fields tab shows beside it. The format comes from the field's helper
// calls; nothing here runs a script. No package value is imported (the caller passes the viewer's separator table in), so the tests run in Node.

import type { FieldBehaviour } from "@laminapdf/sdk";
import { laterMessage } from "@laminapdf/ui/editing";
import type { Helper, SPECIAL_KINDS } from "@laminapdf/viewer";

/** A field's entry that was refused: the message under the field, and the Fields tab's word for it. */
export interface EntryProblem {
  readonly message: string;
  readonly state: string;
}

/** Where each separator style puts its decimal point: the viewer's `SEPARATORS`, which the caller passes in. */
export type Separators = Readonly<Record<string, { readonly point: string }>>;

/** The names the library gives a number's separator style and a special format; the viewer lists each once. */
type SpecialName = (typeof SPECIAL_KINDS)[number];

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
function exampleOfNumber(whole: string, decimals: number, point: string): string {
  const digits = "5678".slice(0, Math.min(decimals, 4));
  return `${whole}${digits === "" ? "" : point + digits}`;
}

const SPECIAL = {
  zip: { id: "form.check.zip", example: "12345" },
  zipPlus4: { id: "form.check.zip", example: "12345-6789" },
  phone: { id: "form.check.phone", example: "555-123-4567" },
  ssn: { id: "form.check.ssn", example: "123-45-6789" },
} as const satisfies Record<SpecialName, { id: string; example: string }>;

/** The message for a text its field's `helper` refused. */
function formatMessage(helper: Helper | undefined, separators: Separators): EntryProblem {
  const point = (name: string) => separators[name]?.point ?? ".";
  switch (helper?.type) {
    case "date":
      return problem("form.check.date", "date", exampleOfPattern(helper.pattern));
    case "time":
      return problem("form.check.time", "time", exampleOfPattern(helper.pattern));
    case "number":
      return problem("form.check.number", "number", exampleOfNumber("1234", helper.decimals, point(helper.separator)));
    case "percent":
      return problem(
        "form.check.percent",
        "number",
        exampleOfNumber("12", Math.max(helper.decimals, 1), point(helper.separator)),
      );
    case "special": {
      const special = SPECIAL[helper.kind as SpecialName] ?? SPECIAL.zip;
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
export function entryProblem(
  behaviour: FieldBehaviour | undefined,
  refused: "format" | "range",
  separators: Separators,
): EntryProblem {
  return refused === "range"
    ? rangeMessage(behaviour?.validate)
    : formatMessage(behaviour?.keystroke ?? behaviour?.format, separators);
}
