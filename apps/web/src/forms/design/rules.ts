// Form design's rules, with nothing to draw (Paper P05): the field tools' sizes and names, the ops
// one tool, key or inspector change makes, a field's name checked against the form's, and what the
// layer and the inspector are given. They import no package value but the page frame's arithmetic
// and the Format section's date patterns, and run in Node with the app's tests.

import type { FormField, Op } from "@laminapdf/sdk";
import {
  DATE_PATTERNS,
  type DesignFieldView,
  type DesignKind,
  type DesignLock,
  type DesignOption,
  type DesignRow,
  type DesignSeed,
  type DesignTool,
} from "@laminapdf/ui/editing";
import type { DesignItem, DesignRect } from "@laminapdf/viewer";

/** The `/Ff` bits form design changes, and the ones that make a field's kind (which an update must not give). */
export const FLAGS = {
  readOnly: 1 << 0,
  required: 1 << 1,
  multiline: 1 << 12,
  noToggleToOff: 1 << 14,
  radio: 1 << 15,
  pushButton: 1 << 16,
  combo: 1 << 17,
  edit: 1 << 18,
  multiSelect: 1 << 21,
} as const;

const KIND_BITS = FLAGS.radio | FLAGS.pushButton | FLAGS.combo;

/** The words the rules put into the document and the layer: the controller gives them from the catalogue. */
export interface FieldWords {
  /** A new choice's `n`th option, or a radio button's export value: "Option 2". */
  readonly option: (n: number) => string;
  /** A new push button's caption. */
  readonly button: string;
  /** A kind of field as a screen reader says it: "dropdown". */
  readonly kind: (kind: DesignKind) => string;
  /** Why a signed signature field asks first. */
  readonly signed: string;
  /** The name of an undo step (`form.design.step.*`) with its values filled. */
  readonly step: (id: StepId, values?: Readonly<Record<string, string | number>>) => string;
}

/** The undo steps form design names. */
type StepId =
  | "add"
  | "move"
  | "resize"
  | "moveMany"
  | "rename"
  | "label"
  | "options"
  | "flags"
  | "flagsMany"
  | "lock"
  | "duplicate"
  | "delete"
  | "deleteMany"
  | "format"
  | "validate"
  | "calculate"
  | "calculationOrder"
  | "tabOrder"
  | "print"
  | "caption"
  | "seed";

/** A rectangle in the page's user space, as the ops take it. */
export interface UserRect {
  readonly x0: number;
  readonly y0: number;
  readonly x1: number;
  readonly y1: number;
}

/** What each tool makes: the size a click places in points, the name its first field gets (`text_1`) and its kind. */
const TOOLS: Readonly<
  Record<DesignTool, { readonly size: readonly [number, number]; readonly base: string; readonly kind: DesignKind }>
> = {
  text: { size: [150, 20], base: "text", kind: "text" },
  check: { size: [14, 14], base: "check_box", kind: "checkBox" },
  radio: { size: [14, 14], base: "radio_group", kind: "radioGroup" },
  dropdown: { size: [150, 20], base: "dropdown", kind: "comboBox" },
  list: { size: [150, 60], base: "list_box", kind: "listBox" },
  button: { size: [90, 24], base: "button", kind: "pushButton" },
  signature: { size: [180, 48], base: "signature", kind: "signature" },
  date: { size: [150, 20], base: "date", kind: "text" },
};

/** How far a radio group's buttons sit from each other, and how many a new group has. */
const RADIO_STEP = 22;
const RADIO_COUNT = 2;
/** How far a copy sits from what it copies, in points. */
const COPY_OFFSET = 12;
/** The smallest field a drag makes, in points: anything smaller is a click. */
const SMALLEST = 6;

/** The name a tool's first field gets, before its number. */
export function baseName(tool: DesignTool): string {
  return TOOLS[tool].base;
}

/** The size a click places `tool`'s field at, in points. */
export function defaultSize(tool: DesignTool): readonly [number, number] {
  return TOOLS[tool].size;
}

/** The kind of field `tool` makes. */
export function kindOf(tool: DesignTool): DesignKind {
  return TOOLS[tool].kind;
}

/** `base_1`, `base_2`… the first that no field has, nor is a part of another's name or has one as its part. */
export function freeName(base: string, taken: readonly string[]): string {
  for (let n = 1; ; n++) {
    const name = `${base}_${n}`;
    if (!clashes(name, taken)) return name;
  }
}

/** The first name `${name}_2`, `${name}_3`… that is free, for a copy of a field. */
export function copyName(name: string, taken: readonly string[]): string {
  const stem = name.replace(/_\d+$/, "");
  for (let n = 2; ; n++) {
    const candidate = `${stem}_${n}`;
    if (!clashes(candidate, taken)) return candidate;
  }
}

/** Whether `name` is `other`, or one is the other's group (`address` and `address.city`). */
function clashes(name: string, taken: readonly string[]): boolean {
  return taken.some((other) => other === name || other.startsWith(`${name}.`) || name.startsWith(`${other}.`));
}

/** What is wrong with `name` as the name of field `field` among `fields`: it is invalid, or another field has it (or is its group). */
export function nameProblem(
  name: string,
  field: FormField,
  fields: readonly FormField[],
): { readonly kind: "invalid" } | { readonly kind: "taken"; readonly other: string } | undefined {
  // biome-ignore lint/suspicious/noControlCharactersInRegex: a name holds none
  if (name === "" || name.split(".").some((p) => p === "") || /[\u0000-\u001f\u007f]/.test(name)) {
    return { kind: "invalid" };
  }
  const other = fields.filter((f) => f.id !== field.id).find((f) => clashes(name, [f.name]));
  return other === undefined ? undefined : { kind: "taken", other: other.name };
}

/**
 * What a tool draws, in page space, kept on the page by `fit`: a click's default size at the
 * point, or the box dragged out (a side under `SMALLEST` is the default's). A radio group's
 * buttons are stacked below the first, and all stay on the page.
 */
export function widgetRects(
  tool: DesignTool,
  at: { readonly point: readonly [number, number] } | { readonly rect: DesignRect },
  fit: (rect: DesignRect) => DesignRect,
): DesignRect[] {
  const [w, h] = TOOLS[tool].size;
  const [x0, y0, x1, y1] = "rect" in at ? at.rect : [...at.point, at.point[0] + w, at.point[1] + h];
  const first: DesignRect = [x0, y0, x0 + (x1 - x0 < SMALLEST ? w : x1 - x0), y0 + (y1 - y0 < SMALLEST ? h : y1 - y0)];
  const count = tool === "radio" ? RADIO_COUNT : 1;
  const tall = (count - 1) * RADIO_STEP;
  const [fx0, fy0, fx1, fy1] = fit([first[0], first[1], first[2], first[3] + tall]);
  return Array.from({ length: count }, (_, i) => [fx0, fy0 + i * RADIO_STEP, fx1, fy1 - tall + i * RADIO_STEP]);
}

/** A rectangle in page space as the ops take it, in user space, by the page frame's `toUser` mapping. */
export function userRect(
  toUser: (point: readonly [number, number]) => { readonly x: number; readonly y: number },
  [x0, y0, x1, y1]: DesignRect,
): UserRect {
  const a = toUser([x0, y0]);
  const b = toUser([x1, y1]);
  return { x0: Math.min(a.x, b.x), y0: Math.min(a.y, b.y), x1: Math.max(a.x, b.x), y1: Math.max(a.y, b.y) };
}

/** The options a new dropdown or list box starts with. */
function startOptions(words: FieldWords): DesignOption[] {
  return [1, 2, 3].map((n) => ({ export: words.option(n) }));
}

/** The `kind` entry of `createField` for a new field of `tool`. */
function specOf(tool: DesignTool, words: FieldWords): Record<string, unknown> {
  switch (tool) {
    case "check":
      return { type: "checkBox" };
    case "radio":
      return { type: "radioGroup" };
    case "dropdown":
      return { type: "comboBox", options: startOptions(words) };
    case "list":
      return { type: "listBox", options: startOptions(words) };
    case "button":
      return { type: "pushButton", caption: words.button };
    case "signature":
      return { type: "signature" };
    default:
      return { type: "text" };
  }
}

/** One new widget: its page, its place in user space and, for a radio button, what it exports. */
export interface NewWidget {
  readonly page: string;
  readonly rect: UserRect;
  readonly export?: string;
}

/**
 * The `createField` op for a new field of `tool` called `name`. A tagged file tags it unless
 * `tagged` is false.
 */
export function createOp(
  tool: DesignTool,
  name: string,
  widgets: readonly NewWidget[],
  words: FieldWords,
  tagged = true,
): Op {
  const radio = tool === "radio";
  return {
    op: "createField",
    args: {
      name,
      ...(tagged ? {} : { tagged: false }),
      kind: specOf(tool, words),
      // A date field is a text field with a date format, made in the same op so it is one step.
      ...(tool === "date" ? { format: { type: "date", pattern: DATE_PATTERNS[0] } } : {}),
      widgets: widgets.map((w, i) => ({
        page: w.page,
        rect: w.rect,
        ...(radio ? { export: w.export ?? words.option(i + 1) } : {}),
      })),
    },
  } as Op;
}

/** The `kind` entry that makes a copy of `field`. */
function copySpec(field: FormField, words: FieldWords): Record<string, unknown> {
  const options = field.options.map((o) => ({
    export: o.export,
    ...(o.display === o.export ? {} : { display: o.display }),
  }));
  switch (field.kind) {
    case "checkBox":
      return { type: "checkBox" };
    case "radioGroup":
      return { type: "radioGroup", ...((field.flags & FLAGS.noToggleToOff) === 0 ? { toggleOff: true } : {}) };
    case "comboBox":
      return { type: "comboBox", options, ...((field.flags & FLAGS.edit) === 0 ? {} : { editable: true }) };
    case "listBox":
      return { type: "listBox", options, ...((field.flags & FLAGS.multiSelect) === 0 ? {} : { multiSelect: true }) };
    case "pushButton":
      return { type: "pushButton", caption: field.widgets[0]?.caption ?? words.button };
    case "signature":
      return {
        type: "signature",
        ...(field.lock === undefined ? {} : { lock: field.lock }),
        ...(field.seed === undefined ? {} : { seed: field.seed }),
      };
    default:
      return { type: "text", ...(field.maxLen === undefined ? {} : { maxLen: field.maxLen }) };
  }
}

/** The `createField` op that copies `field` under `name`, its widgets at `widgets`. */
export function copyOp(field: FormField, name: string, widgets: readonly NewWidget[], words: FieldWords): Op {
  return {
    op: "createField",
    args: {
      name,
      kind: copySpec(field, words),
      widgets: widgets.map((w, i) => ({
        page: w.page,
        rect: w.rect,
        ...(field.kind === "radioGroup"
          ? { export: w.export ?? field.widgets[i]?.onState ?? words.option(i + 1) }
          : {}),
        ...(printed(field) ? {} : { print: false }),
      })),
      ...(field.tooltip === undefined ? {} : { tooltip: field.tooltip }),
      flags: field.flags & ~KIND_BITS,
    },
  } as Op;
}

/** A copy's rectangle: beside the original, kept on the page. */
export function copiedRect(rect: DesignRect, page: { readonly width: number; readonly height: number }): DesignRect {
  const [x0, y0, x1, y1] = rect;
  const dx = Math.min(COPY_OFFSET, Math.max(0, page.width - x1));
  const dy = Math.min(COPY_OFFSET, Math.max(0, page.height - y1));
  return [x0 + dx, y0 + dy, x1 + dx, y1 + dy];
}

/** `updateFieldDef` for `field` with `change`. */
export function updateOp(field: string, change: Record<string, unknown>): Op {
  return { op: "updateFieldDef", args: { field, ...change } } as Op;
}

/** `field`'s flags with `bit` set or cleared, without the bits that make its kind. */
export function flagsWith(field: FormField, bit: number, on: boolean): number {
  const flags = field.flags & ~KIND_BITS;
  return on ? flags | bit : flags & ~bit;
}

/** The option list as `updateFieldDef` takes it. */
export function optionsOp(options: readonly DesignOption[]): { options: { export: string; display?: string }[] } {
  return {
    options: options.map((o) => ({ export: o.export, ...(o.display === undefined ? {} : { display: o.display }) })),
  };
}

/** The lock as `updateFieldDef` takes it: `null` removes it. */
export function lockOp(lock: DesignLock): { lock: Record<string, unknown> | null } {
  if (lock.action === "none") return { lock: null };
  return { lock: { action: lock.action, ...(lock.action === "all" ? {} : { fields: lock.fields }) } };
}

/** Annotation flag Print (`/F` bit 3, ISO 32000-2 Table 167). */
const PRINT = 1 << 2;

/** Whether every widget of `field` prints. */
export function printed(field: FormField): boolean {
  return field.widgets.every((w) => (w.flags & PRINT) !== 0);
}

/** A signature field's seed values as the inspector edits them. */
function seedView(seed: FormField["seed"]): DesignSeed {
  return { reasons: seed?.reasons ?? [], reasonsRequired: seed?.required?.includes("reasons") ?? false };
}

/**
 * The seed values as `updateFieldDef` takes them: `change` over what `field` asks already, so the
 * entries the inspector doesn't show stay, and a change to the reasons and one to whether one is
 * required, made in quick succession, don't undo each other. `null` removes the seed values once
 * they ask for nothing.
 */
export function seedOp(field: FormField, change: Partial<DesignSeed>): { seed: Record<string, unknown> | null } {
  const seed = { ...seedView(field.seed), ...change };
  const was = field.seed ?? {};
  const required: string[] = (was.required ?? []).filter((r) => r !== "reasons");
  if (seed.reasonsRequired && seed.reasons.length > 0) required.push("reasons");
  const next: Record<string, unknown> = { ...was, reasons: [...seed.reasons], required };
  const empty =
    seed.reasons.length === 0 &&
    required.length === 0 &&
    was.filter === undefined &&
    (was.subFilters ?? []).length === 0 &&
    was.mdp === undefined;
  return { seed: empty ? null : next };
}

/** The widgets the layer draws: every field's, off-page and hidden ones left out. */
export function designItems(
  fields: readonly FormField[],
  locks: ReadonlyMap<string, string>,
  words: FieldWords,
): DesignItem[] {
  return fields.flatMap((field) =>
    field.widgets.flatMap((widget) =>
      widget.page === undefined || widget.rect === undefined
        ? []
        : [
            {
              widget: widget.id,
              field: field.id,
              page: widget.page,
              rect: widget.rect as DesignRect,
              name: field.name,
              label: `${field.name}, ${words.kind(field.kind)}`,
              locked: locks.has(field.id) || (field.kind === "signature" && field.signed),
            },
          ],
    ),
  );
}

/** One Fields-tab row per field: its first widget on a page. */
export function designRows(fields: readonly FormField[], locks: ReadonlyMap<string, string>): DesignRow[] {
  return fields.flatMap((field) => {
    const widget = field.widgets.find((w) => w.page !== undefined && w.rect !== undefined);
    if (widget?.page === undefined) return [];
    return [
      {
        field: field.id,
        widget: widget.id,
        page: widget.page,
        name: field.name,
        kind: field.kind,
        locked: locks.has(field.id),
      },
    ];
  });
}

/** What the inspector shows of `field`: undefined when none of its widgets is on a page. */
export function inspectorField(
  field: FormField,
  fields: readonly FormField[],
  locks: ReadonlyMap<string, string>,
  words: FieldWords,
): DesignFieldView | undefined {
  const widget = field.widgets.find((w) => w.page !== undefined && w.rect !== undefined);
  const [x0 = 0, y0 = 0, x1 = 0, y1 = 0] = widget?.rect ?? [];
  if (widget?.page === undefined) return undefined;
  const lock = field.lock;
  const held = locks.get(field.id);
  return {
    kind: field.kind,
    name: field.name,
    label: field.tooltip ?? "",
    options: field.options.map((o) => ({ export: o.export, display: o.display === o.export ? undefined : o.display })),
    editable: (field.flags & FLAGS.edit) !== 0,
    multiline: (field.flags & FLAGS.multiline) !== 0,
    required: field.required,
    readOnly: field.readOnly,
    printed: printed(field),
    ...(field.kind === "pushButton" ? { caption: widget.caption ?? "" } : {}),
    geometry: { x: x0, y: y0, width: x1 - x0, height: y1 - y0 },
    ...(field.kind === "signature" ? { lock: lockView(lock), seed: seedView(field.seed) } : {}),
    others: fields.filter((f) => f.id !== field.id).map((f) => f.name),
    ...(held === undefined ? (field.signed ? { locked: words.signed } : {}) : { locked: held }),
    page: widget.page,
  };
}

/** A signature field's lock as the inspector edits it. */
function lockView(lock: { action: string; fields?: string[] } | undefined): DesignLock {
  if (lock === undefined) return { action: "none", fields: [] };
  return { action: lock.action as DesignLock["action"], fields: lock.fields ?? [] };
}

/** The flags every one of `fields` shares: on only when all have it. */
export function sharedFlags(fields: readonly FormField[]): { required: boolean; readOnly: boolean } {
  return { required: fields.every((f) => f.required), readOnly: fields.every((f) => f.readOnly) };
}

/** The undo step's name for moving or resizing the fields named `names`. */
export function moveLabel(words: FieldWords, names: readonly string[], resized: boolean): string {
  if (names.length > 1) return words.step("moveMany", { count: names.length });
  return words.step(resized ? "resize" : "move", { name: names[0] ?? "" });
}

/** The undo step's name for changing a flag of the fields named `names`. */
export function flagLabel(words: FieldWords, names: readonly string[]): string {
  if (names.length > 1) return words.step("flagsMany", { count: names.length });
  return words.step("flags", { name: names[0] ?? "" });
}

/** The undo step's name for deleting the fields named `names`. */
export function deleteLabel(words: FieldWords, names: readonly string[]): string {
  if (names.length > 1) return words.step("deleteMany", { count: names.length });
  return words.step("delete", { name: names[0] ?? "" });
}

/** A widget's new place. */
export interface Place {
  readonly widget: string;
  readonly page: number;
  readonly rect: DesignRect;
}

/** `pending` with `more` on top: a later place of a widget replaces its earlier one, so a burst of key presses is one move. */
export function mergePlaces(pending: ReadonlyMap<string, Place>, more: readonly Place[]): Map<string, Place> {
  const merged = new Map(pending);
  for (const place of more) merged.set(place.widget, place);
  return merged;
}

/** The ids of `selected` that some field of `fields` still has as a widget. */
export function stillThere(selected: readonly string[], fields: readonly FormField[]): string[] {
  const ids = new Set(fields.flatMap((f) => f.widgets.map((w) => w.id)));
  return selected.filter((id) => ids.has(id));
}
