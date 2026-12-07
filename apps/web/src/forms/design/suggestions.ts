// The review of suggested fields (Paper P07): what Detect fields found on each page, as the person
// accepts, edits, rejects or groups it. A suggestion is data, never an op, until it is accepted:
// then `acceptOp` makes the `createField` that adds it. These are the rules; the controller holds
// the state and applies the ops.

import type { FieldSuggestion, Op } from "@laminapdf/sdk";
import { DATE_PATTERNS } from "@laminapdf/ui/editing";
import type { DesignRect } from "@laminapdf/viewer";
import { type FieldWords, FLAGS, freeName, type NewWidget } from "./rules.ts";

/** The field types a suggestion can become, as the inspector's Field type offers them (P07). */
export const SUGGESTION_TYPES = ["text", "date", "check", "radio", "dropdown", "signature"] as const;

/** One of the field types a suggestion can become. */
export type SuggestionType = (typeof SUGGESTION_TYPES)[number];

/** Where a suggestion is in its review. */
export type SuggestionStatus = "pending" | "accepted" | "rejected";

/** One box of a suggestion: a radio group has one per option, with the option's label. */
export interface SuggestionBox {
  /** Where it would go, in page space. */
  readonly rect: DesignRect;
  readonly label: string | undefined;
}

/** One suggestion under review. */
export interface Suggestion {
  /** Unique in the review: the page and the suggestion's place on it. */
  readonly id: string;
  /** The 0-based page it is on. */
  readonly page: number;
  readonly type: SuggestionType;
  /** One box, or one per option of a radio group. */
  readonly boxes: readonly SuggestionBox[];
  /** The text it was found beside; for a radio group, the question. */
  readonly label: string | undefined;
  /** What the detector saw (`FieldSuggestion.reason`). */
  readonly reason: string;
  /** Tall enough for several lines of text. */
  readonly multiline: boolean;
  /** The name the field gets. */
  readonly name: string;
  /** The accessible label it gets (`/TU`); empty for none. */
  readonly tooltip: string;
  /** A date field's pattern. */
  readonly pattern: string;
  readonly status: SuggestionStatus;
}

/** The type each detected kind starts as; a kind a newer module adds starts as text. */
const TYPE_OF: Readonly<Record<string, SuggestionType>> = {
  text: "text",
  date: "date",
  checkBox: "check",
  radio: "radio",
  signature: "signature",
};

/** The name each type falls back to when the label gives none, as the field tools name theirs. */
const BASE_OF: Readonly<Record<SuggestionType, string>> = {
  text: "text",
  date: "date",
  check: "check_box",
  radio: "radio_group",
  dropdown: "dropdown",
  signature: "signature",
};

/** The longest name a label gives, in characters. */
const NAME_LENGTH = 40;

/**
 * A field name from `label`: its words in lower case joined by underscores ("Date first noticed"
 * gives `date_first_noticed`). Periods would make groups, so they go too. Undefined when the label
 * has no letter or digit.
 */
export function nameFrom(label: string | undefined): string | undefined {
  const words = (label ?? "")
    .toLowerCase()
    .normalize("NFKD")
    .replace(/[̀-ͯ]/g, "")
    .match(/[\p{L}\p{N}]+/gu);
  if (words === null) return undefined;
  return words.join("_").slice(0, NAME_LENGTH).replace(/_+$/, "");
}

/** `base`, or the first `base_2`, `base_3`… no field or other suggestion has. */
function uniqueName(base: string | undefined, type: SuggestionType, taken: readonly string[]): string {
  if (base === undefined) return freeName(BASE_OF[type], taken);
  const clash = (name: string) =>
    taken.some((other) => other === name || other.startsWith(`${name}.`) || name.startsWith(`${other}.`));
  if (!clash(base)) return base;
  for (let n = 2; ; n++) if (!clash(`${base}_${n}`)) return `${base}_${n}`;
}

/** A suggestion's top-left page box `[x, y, width, height]` as a rectangle in page space. */
function rectOf([x, y, width, height]: readonly [number, number, number, number]): DesignRect {
  return [x, y, x + width, y + height];
}

/**
 * The suggestions of `page` from what the detector `found` there, pending, in its order. The
 * buttons of one radio group become one suggestion with a box per option. Each is named from its
 * label, apart from every name in `taken` (the form's fields and the other pages' suggestions).
 */
export function fromDetected(page: number, found: readonly FieldSuggestion[], taken: readonly string[]): Suggestion[] {
  const names = [...taken];
  const made: Suggestion[] = [];
  // Where each radio group's suggestion is in `made`, by the detector's group number.
  const groups = new Map<number, number>();
  found.forEach((s, i) => {
    const type = TYPE_OF[s.kind] ?? "text";
    const box: SuggestionBox = { rect: rectOf(s.bbox), label: s.label };
    const at = type === "radio" && s.group !== undefined ? groups.get(s.group) : undefined;
    const joined = at === undefined ? undefined : made[at];
    if (at !== undefined && joined !== undefined) {
      made[at] = { ...joined, boxes: [...joined.boxes, box] };
      return;
    }
    if (type === "radio" && s.group !== undefined) groups.set(s.group, made.length);
    const next = pending(`${page}-${i}`, page, type, box, s, names);
    names.push(next.name);
    made.push(next);
  });
  return made;
}

/** A new pending suggestion of `type` from what the detector found (`s`), named apart from `names`. */
function pending(
  id: string,
  page: number,
  type: SuggestionType,
  box: SuggestionBox,
  s: FieldSuggestion,
  names: readonly string[],
): Suggestion {
  const label = type === "radio" ? (s.question ?? s.label) : s.label;
  return {
    id,
    page,
    type,
    boxes: [box],
    label,
    reason: s.reason,
    multiline: s.multiline,
    name: uniqueName(nameFrom(label), type, names),
    tooltip: label ?? "",
    pattern: DATE_PATTERNS[0] ?? "mm/dd/yyyy",
    status: "pending",
  };
}

/** How far apart two check boxes of one choice may be, in points: across a line, or down a list. */
const CHOICE_ACROSS = 220;
const CHOICE_DOWN = 28;

/** Whether check boxes `a` and `b` sit close enough on one line or one under the other to be one choice. */
function near(a: DesignRect, b: DesignRect): boolean {
  const sameLine = Math.abs(a[1] - b[1]) < a[3] - a[1] && Math.abs(a[0] - b[0]) <= CHOICE_ACROSS;
  const sameColumn = Math.abs(a[0] - b[0]) < a[2] - a[0] && Math.abs(a[1] - b[1]) <= CHOICE_DOWN;
  return sameLine || sameColumn;
}

/**
 * The runs of pending check boxes that look like one choice: two or more one after another on a
 * page, each near the last. P07's hint offers Group as one radio group for each.
 */
export function choiceHints(items: readonly Suggestion[]): Suggestion[][] {
  const runs: Suggestion[][] = [];
  let run: Suggestion[] = [];
  const close = () => {
    if (run.length > 1) runs.push(run);
    run = [];
  };
  for (const item of items) {
    const box = item.boxes[0];
    const last = run.at(-1);
    const fits = item.status === "pending" && item.type === "check" && box !== undefined && item.boxes.length === 1;
    if (!fits) {
      close();
      continue;
    }
    const lastBox = last?.boxes[0];
    if (last !== undefined && (last.page !== item.page || lastBox === undefined || !near(lastBox.rect, box.rect))) {
      close();
    }
    run.push(item);
  }
  close();
  return runs;
}

/**
 * `items` with the check box suggestions `ids` merged into one radio group in the place of the
 * first, a box per option labelled as each was; the others of `ids` are left as they are. Its name and label come from what the labels share before a
 * colon ("Contact: Phone" and "Contact: Letter" give "Contact"), else the first's. Fewer than two
 * pending check boxes on one page change nothing.
 */
export function grouped(items: readonly Suggestion[], ids: readonly string[], taken: readonly string[]): Suggestion[] {
  const chosen = items.filter((s) => ids.includes(s.id) && s.status === "pending" && boxLike(s));
  const [first] = chosen;
  if (first === undefined || chosen.length < 2 || chosen.some((s) => s.page !== first.page)) return [...items];
  const boxes = chosen.flatMap((s) => s.boxes.map((b) => ({ rect: b.rect, label: optionOf(b.label ?? s.label) })));
  const label = sharedLabel(chosen.map((s) => s.label)) ?? first.label;
  const others = items.filter((s) => !chosen.includes(s)).map((s) => s.name);
  const name = uniqueName(nameFrom(label), "radio", [...taken, ...others]);
  const group: Suggestion = { ...first, type: "radio", boxes, label, name, tooltip: label ?? "" };
  return items.flatMap((s) => (s === first ? [group] : chosen.includes(s) ? [] : [s]));
}

/** Whether `s` is one box a radio group can take as an option: a check box, or a lone radio button. */
function boxLike(s: Suggestion): boolean {
  return s.type === "check" || (s.type === "radio" && s.boxes.length === 1);
}

/** What labels `labels` share before a colon, when every one has the same. */
function sharedLabel(labels: readonly (string | undefined)[]): string | undefined {
  const heads = labels.map((l) => l?.split(":")[0]?.trim());
  const [head] = heads;
  return head !== undefined && head !== "" && heads.every((h) => h === head) && labels[0]?.includes(":")
    ? head
    : undefined;
}

/** An option's label: what follows the colon of "Contact: Phone". */
function optionOf(label: string | undefined): string | undefined {
  const option = label?.includes(":") ? label.slice(label.indexOf(":") + 1).trim() : label?.trim();
  return option === "" ? undefined : option;
}

/**
 * `items` with rejected suggestion `id` pending again. A name another suggestion was given while
 * it was rejected stays theirs, so it is renamed apart from them and from `taken`.
 */
export function restored(items: readonly Suggestion[], id: string, taken: readonly string[]): Suggestion[] {
  const item = items.find((s) => s.id === id && s.status === "rejected");
  if (item === undefined) return [...items];
  const others = items.filter((s) => s !== item && s.status !== "rejected").map((s) => s.name);
  const name = uniqueName(item.name, item.type, [...taken, ...others]);
  return items.map((s) => (s === item ? { ...s, name, status: "pending" } : s));
}

/** How many of `items` are pending, accepted and rejected. */
export function tally(items: readonly Suggestion[]): Readonly<Record<SuggestionStatus, number>> {
  const count = { pending: 0, accepted: 0, rejected: 0 };
  for (const item of items) count[item.status] += 1;
  return count;
}

/** The `kind` entry of `createField` for `s`, its options from its boxes' labels. */
function kindOf(s: Suggestion, words: FieldWords): Record<string, unknown> {
  switch (s.type) {
    case "check":
      return { type: "checkBox" };
    case "radio":
      return { type: "radioGroup" };
    case "dropdown":
      return { type: "comboBox", options: optionsOf(s, words).map((o) => ({ export: o })) };
    case "signature":
      return { type: "signature" };
    default:
      return { type: "text" };
  }
}

/** `s`'s options, one per box: each box's label, else "Option n"; a repeat gets its number. */
function optionsOf(s: Suggestion, words: FieldWords): string[] {
  const seen = new Set<string>();
  return s.boxes.map((b, i) => {
    let option = b.label ?? words.option(i + 1);
    if (seen.has(option)) option = `${option} ${i + 1}`;
    seen.add(option);
    return option;
  });
}

/**
 * The `createField` op that accepts `s` with `widgets`, its boxes on their pages in user space (only
 * a radio group has more than the first). A radio group's buttons export their labels; a date field gets its
 * format in the same op, a tall text field several lines, and the field its accessible label. A
 * tagged file tags it unless `tagged` is false.
 */
export function acceptOp(s: Suggestion, widgets: readonly NewWidget[], words: FieldWords, tagged = true): Op {
  const options = optionsOf(s, words);
  // A radio group has a button a box; any other type is one box, the first, even when the
  // suggestion was a group whose type was changed.
  const used = s.type === "radio" ? widgets : widgets.slice(0, 1);
  const tooltip = s.tooltip.trim();
  return {
    op: "createField",
    args: {
      name: s.name,
      ...(tagged ? {} : { tagged: false }),
      kind: kindOf(s, words),
      ...(s.type === "text" && s.multiline ? { flags: FLAGS.multiline } : {}),
      ...(s.type === "date" ? { format: { type: "date", pattern: s.pattern } } : {}),
      ...(tooltip === "" ? {} : { tooltip }),
      widgets: used.map((w, i) => ({
        page: w.page,
        rect: w.rect,
        ...(s.type === "radio" ? { export: options[i] ?? words.option(i + 1) } : {}),
      })),
    },
  } as Op;
}
