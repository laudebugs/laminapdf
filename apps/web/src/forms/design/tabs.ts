// Tab order and accessible labels in form design (Paper P06): what the list and the badges show of a
// page's tab stops, the custom orders a move or a run of clicks makes, the `setTabOrder` edit, the
// text nearest a field for Use nearby text, and what a screen reader says of a field.

import type { FormField, Op, TabOrder } from "@laminapdf/sdk";
import type { DesignTabOrder, DesignTabStop } from "@laminapdf/ui/editing";
import type { DesignBadge, DesignRect } from "@laminapdf/viewer";

/** The order the page asks for, as the select names it: no `/Tabs` the reader knows is a custom order. */
export function orderName(tabs: TabOrder["tabs"]): DesignTabOrder {
  switch (tabs) {
    case "row":
      return "rows";
    case "column":
      return "columns";
    case "structure":
      return "structure";
    default:
      return "custom";
  }
}

/** The page's stops as the list shows them: each widget with its field's name and label. */
export function stopsOf(order: TabOrder, fields: readonly FormField[]): DesignTabStop[] {
  const byId = new Map(fields.map((f) => [f.id, f]));
  return order.widgets.flatMap(({ widget, field }) => {
    const f = byId.get(field);
    return f === undefined ? [] : [{ widget, field, name: f.name, label: f.tooltip ?? "" }];
  });
}

/** Each stop's badge: its number, and `noLabel` beside it when its field has no label. */
export function badgesOf(stops: readonly DesignTabStop[], noLabel: string): Map<string, DesignBadge> {
  return new Map(
    stops.map((s, i) => [s.widget, { stop: i + 1, ...(s.label === "" ? { note: noLabel } : {}) }] as const),
  );
}

/** `widgets` with `widget` moved to index `to` (clamped). */
export function placedAt(widgets: readonly string[], widget: string, to: number): string[] {
  const rest = widgets.filter((w) => w !== widget);
  if (rest.length === widgets.length) return [...widgets];
  const at = Math.min(rest.length, Math.max(0, to));
  return [...rest.slice(0, at), widget, ...rest.slice(at)];
}

/** `widgets` with `widget` moved `by` places. */
export function movedBy(widgets: readonly string[], widget: string, by: number): string[] {
  return placedAt(widgets, widget, widgets.indexOf(widget) + by);
}

/** The order a run of clicks makes: the widgets clicked first, in the order clicked, then the rest as they were. */
export function pickedOrder(widgets: readonly string[], picked: readonly string[]): string[] {
  const chosen = picked.filter((w) => widgets.includes(w));
  return [...chosen, ...widgets.filter((w) => !chosen.includes(w))];
}

/** The `setTabOrder` edit for page `page` (its ID): a named order, or `widgets` in this order. */
export function tabOp(page: string, order: Exclude<DesignTabOrder, "custom"> | readonly string[]): Op {
  if (typeof order === "string") return { op: "setTabOrder", args: { page, order: { type: order } } };
  return { op: "setTabOrder", args: { page, order: { type: "custom", widgets: [...order] } } };
}

/** A run of text on the page, with its box in page space (top-left origin, points). */
export interface PageText {
  readonly text: string;
  readonly bounds: readonly [number, number, number, number];
  /** The line the run is on: runs on one line join. */
  readonly line: number;
}

/** How far text may be from a field and still be its label, in points. */
const NEARBY = 72;

/** The gap between boxes `a` and `b`, 0 when they touch or overlap. */
function gap(a: readonly [number, number, number, number], b: DesignRect): number {
  const dx = Math.max(0, b[0] - a[2], a[0] - b[2]);
  const dy = Math.max(0, b[1] - a[3], a[1] - b[3]);
  return Math.hypot(dx, dy);
}

/**
 * The text nearest field box `rect` that could be its label, or undefined when nothing is within an
 * inch: the nearest run's whole line, the part of it before the field when the field is on that
 * line, without a closing colon. Text inside the box is the field's own and is skipped.
 */
export function nearbyText(runs: readonly PageText[], rect: DesignRect): string | undefined {
  const outside = runs.filter((r) => r.text.trim() !== "" && gap(r.bounds, rect) > 0);
  let nearest: PageText | undefined;
  for (const run of outside)
    if (nearest === undefined || gap(run.bounds, rect) < gap(nearest.bounds, rect)) nearest = run;
  if (nearest === undefined || gap(nearest.bounds, rect) > NEARBY) return undefined;
  const line = nearest.line;
  const before = nearest.bounds[2] <= rect[0];
  const words = outside
    .filter((r) => r.line === line && (!before || r.bounds[2] <= rect[0]))
    .sort((a, b) => a.bounds[0] - b.bounds[0])
    .map((r) => r.text.trim());
  const text = words
    .join(" ")
    .replace(/\s+/g, " ")
    .replace(/[:：]\s*$/, "")
    .trim();
  return text === "" ? undefined : text;
}

/** The words of a field's state as a screen reader says them. */
export interface StateWords {
  readonly checked: string;
  readonly notChecked: string;
  readonly blank: string;
}

/** What a screen reader says of `field` after its label: its kind, then its state ("check box, not checked"). */
export function spokenOf(field: FormField, kind: string, words: StateWords): string {
  const value = field.value;
  if (field.kind === "checkBox" || field.kind === "radioGroup") {
    const on = value?.type === "button" && value.value !== "Off";
    return `${kind}, ${on ? words.checked : words.notChecked}`;
  }
  const empty =
    value === undefined ||
    (value.type === "text" && value.value === "") ||
    (value.type === "choice" && value.value.length === 0);
  return empty && field.kind !== "pushButton" && field.kind !== "signature" ? `${kind}, ${words.blank}` : kind;
}

/** The fields without an accessible label, in the form's order. */
export function unlabelled(fields: readonly FormField[]): FormField[] {
  return fields.filter((f) => (f.tooltip ?? "").trim() === "" && f.widgets.some((w) => w.page !== undefined));
}

/** The next field without a label after `current` (a field ID), wrapping round; undefined when every field has one. */
export function nextUnlabelled(fields: readonly FormField[], current: string | undefined): FormField | undefined {
  const missing = unlabelled(fields);
  const at = fields.findIndex((f) => f.id === current);
  return missing.find((f) => fields.indexOf(f) > at) ?? missing[0];
}
