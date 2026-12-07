// What form design's Format, Validation and Calculation sections show of a field's behaviour, and
// the `setFieldBehaviour` edit a change in them makes. The reader names a style it doesn't know
// `unknown` and a script that isn't a helper call `other`: the sections show neither, and say a
// change replaces it.

import type { FieldBehaviour, FieldHelper, FormField, Op } from "@laminapdf/sdk";
import type { DesignBehaviourView, DesignCalculation, DesignFormat, DesignRange } from "@laminapdf/ui/editing";

/** The format `helper` shows, or undefined when it shows none the sections can. */
function formatOf(helper: FieldHelper | null | undefined): DesignFormat | undefined {
  switch (helper?.type) {
    case "number":
      if (helper.separator === "unknown" || helper.negative === "unknown") return undefined;
      return { ...helper, separator: helper.separator, negative: helper.negative };
    case "percent":
      if (helper.separator === "unknown") return undefined;
      return { type: "percent", decimals: helper.decimals, separator: helper.separator };
    case "date":
    case "time":
      return { type: helper.type, pattern: helper.pattern };
    case "special":
      return helper.kind === "unknown" ? undefined : { type: "special", kind: helper.kind };
    default:
      return undefined;
  }
}

/** Whether `helper` is a script the sections can't show; the reader gives a trigger without one as null. */
function unshown(helper: FieldHelper | null | undefined, shown: unknown): boolean {
  return helper !== undefined && helper !== null && shown === undefined;
}

/** What the sections show of field behaviour `b` (undefined: the field has none). */
export function behaviourView(b: FieldBehaviour | undefined): DesignBehaviourView {
  if (b === undefined) return {};
  const format = formatOf(b.format);
  // An open end comes from the reader as null; the section takes it as undefined.
  const validate: DesignRange | undefined =
    b.validate?.type === "range" ? { min: b.validate.min ?? undefined, max: b.validate.max ?? undefined } : undefined;
  const calculate: DesignCalculation | undefined =
    b.calculate?.type === "calculate" && b.calculate.function !== "unknown"
      ? { function: b.calculate.function, fields: b.calculate.fields }
      : undefined;
  const script =
    b.notHandled.length > 0 ||
    unshown(b.format, format) ||
    unshown(b.validate, validate) ||
    unshown(b.calculate, calculate);
  return { format, validate, calculate, ...(script ? { script } : {}) };
}

/** The `setFieldBehaviour` edit's arguments. */
type BehaviourArgs = Extract<Op, { op: "setFieldBehaviour" }>["args"];

/** The edit's form of `format`: a currency only when there is one. */
function formatSpec(format: DesignFormat): NonNullable<BehaviourArgs["format"]> {
  if (format.type !== "number") return format;
  const { currency, prepend, ...rest } = format;
  return currency === "" ? rest : { ...rest, currency, prepend };
}

/** The edit's form of `range`: only the ends it has. */
function rangeSpec(range: DesignRange): NonNullable<BehaviourArgs["validate"]> {
  return {
    ...(range.min === undefined ? {} : { min: range.min }),
    ...(range.max === undefined ? {} : { max: range.max }),
  };
}

/** One change the sections make: a format, a range or a calculation, `null` taking it away. */
export type BehaviourChange =
  | { readonly format: DesignFormat | null }
  | { readonly validate: DesignRange | null }
  | { readonly calculate: DesignCalculation | null };

/** The `setFieldBehaviour` edit that makes `change` to field `field`. */
export function behaviourOp(field: string, change: BehaviourChange): Op {
  const args: BehaviourArgs = { field };
  if ("format" in change) args.format = change.format === null ? null : formatSpec(change.format);
  if ("validate" in change) args.validate = change.validate === null ? null : rangeSpec(change.validate);
  if ("calculate" in change) {
    const c = change.calculate;
    args.calculate = c === null ? null : { function: c.function, fields: [...c.fields] };
  }
  return { op: "setFieldBehaviour", args };
}

/** Which part of a field's behaviour `change` sets, for the step's name. */
export function changePart(change: BehaviourChange): "format" | "validate" | "calculate" {
  if ("format" in change) return "format";
  return "validate" in change ? "validate" : "calculate";
}

/** The calculated fields in `order` (field IDs), as the Calculation order dialog lists them. */
export function calculatedRows(
  order: readonly string[],
  fields: readonly FormField[],
): { readonly id: string; readonly name: string }[] {
  const byId = new Map(fields.map((f) => [f.id, f.name]));
  return order.flatMap((id) => {
    const name = byId.get(id);
    return name === undefined ? [] : [{ id, name }];
  });
}
