// Form design's Format, Validation and Calculation sections (Paper P05): the declarative settings a
// text field or dropdown keeps as Acrobat's helper calls, which Lamina PDF reads without running a
// script (ADR 0021). Each choice is one edit the app makes; `null` takes a setting away.

import { type ReactNode, useState } from "react";
import { Button } from "../components/button.js";
import { Checkbox, Switch } from "../components/choice.js";
import { Select } from "../components/field.js";
import { Notice } from "../components/notice.js";
import { NumberField } from "../content/inspector.js";
import { laterMessage } from "../later-messages.js";
import { CommittedText } from "./committed-text.js";

/** How a number groups its thousands and marks its decimals. */
export type DesignSeparator = "commaDot" | "dot" | "dotComma" | "comma" | "apostropheDot";
/** How a negative number looks. */
export type DesignNegative = "minus" | "red" | "parentheses" | "redParentheses";
/** What a calculation computes. */
export type DesignFunction = "sum" | "average" | "product" | "minimum" | "maximum";
/** The postcode, phone and social security formats. */
export type DesignSpecial = "zip" | "zipPlus4" | "phone" | "ssn";

/** A field's format, as the inspector edits it. */
export type DesignFormat =
  | {
      readonly type: "number";
      readonly decimals: number;
      readonly separator: DesignSeparator;
      readonly negative: DesignNegative;
      /** The currency symbol; empty for none. */
      readonly currency: string;
      /** The symbol goes before the number. */
      readonly prepend: boolean;
    }
  | { readonly type: "percent"; readonly decimals: number; readonly separator: DesignSeparator }
  | { readonly type: "date"; readonly pattern: string }
  | { readonly type: "time"; readonly pattern: string }
  | { readonly type: "special"; readonly kind: DesignSpecial };

/** A range a value must fall in; either end may be open. */
export interface DesignRange {
  readonly min?: number | undefined;
  readonly max?: number | undefined;
}

/** A value computed from other fields'. */
export interface DesignCalculation {
  readonly function: DesignFunction;
  /** The fields it reads, by fully qualified name. */
  readonly fields: readonly string[];
}

/** What a field does with its value, as far as the inspector can show it. */
export interface DesignBehaviourView {
  readonly format?: DesignFormat | undefined;
  readonly validate?: DesignRange | undefined;
  readonly calculate?: DesignCalculation | undefined;
  /** The field has a script these sections can't show; a choice here replaces it. */
  readonly script?: boolean;
}

/** Props of `DesignBehaviour`. */
export interface DesignBehaviourProps {
  /** A text field shows all three sections; a dropdown, Validation only. */
  readonly kind: "text" | "comboBox";
  readonly behaviour: DesignBehaviourView;
  /** The names of the fields a calculation can read: the form's others. */
  readonly sources: readonly string[];
  /** Why the sections can't change anything (a PDF/A file); undefined when they can. */
  readonly disabled?: string | undefined;
  /** Sets the format, or takes it away (`null`). */
  readonly onFormat: (format: DesignFormat | null) => void;
  /** Sets the range, or takes it away (`null`) when both ends are empty. */
  readonly onValidate: (range: DesignRange | null) => void;
  /** Sets the calculation, or takes it away (`null`) when its last field is unticked. */
  readonly onCalculate: (calculation: DesignCalculation | null) => void;
  /** Opens the Calculation order dialog; the button shows while the field has a calculation. */
  readonly onCalculationOrder?: (() => void) | undefined;
}

/** The Format select's choices: the special formats are listed flat. */
type FormatChoice = "none" | "number" | "percent" | "date" | "time" | DesignSpecial;

const FORMAT_CHOICES: readonly FormatChoice[] = [
  "none",
  "number",
  "percent",
  "date",
  "time",
  "zip",
  "zipPlus4",
  "phone",
  "ssn",
];
const SEPARATORS: readonly DesignSeparator[] = ["commaDot", "dot", "dotComma", "comma", "apostropheDot"];
const NEGATIVES: readonly DesignNegative[] = ["minus", "red", "parentheses", "redParentheses"];
const FUNCTIONS: readonly DesignFunction[] = ["sum", "average", "product", "minimum", "maximum"];
/** Acrobat's date and time patterns, as its own Format tab offers them; the Date tool uses the first. */
export const DATE_PATTERNS: readonly string[] = [
  "mm/dd/yyyy",
  "dd/mm/yyyy",
  "yyyy-mm-dd",
  "d mmm yyyy",
  "mmmm d, yyyy",
];
const TIME_PATTERNS = ["HH:MM", "h:MM tt", "HH:MM:ss", "h:MM:ss tt"];

/** What the Format select shows for `format`. */
function choiceOf(format: DesignFormat | undefined): FormatChoice {
  if (format === undefined) return "none";
  return format.type === "special" ? format.kind : format.type;
}

/** The format a choice starts with, before its details are set. */
function formatFor(choice: FormatChoice): DesignFormat | null {
  switch (choice) {
    case "none":
      return null;
    case "number":
      return { type: "number", decimals: 2, separator: "commaDot", negative: "minus", currency: "", prepend: true };
    case "percent":
      return { type: "percent", decimals: 0, separator: "commaDot" };
    case "date":
      return { type: "date", pattern: DATE_PATTERNS[0] as string };
    case "time":
      return { type: "time", pattern: TIME_PATTERNS[0] as string };
    default:
      return { type: "special", kind: choice };
  }
}

/** A pattern select that keeps a pattern the file has but the list doesn't. */
function PatternSelect({
  label,
  patterns,
  value,
  disabled,
  onChange,
}: {
  label: string;
  patterns: readonly string[];
  value: string;
  disabled: boolean;
  onChange: (pattern: string) => void;
}): ReactNode {
  const all = patterns.includes(value) ? patterns : [value, ...patterns];
  return (
    <Select
      label={label}
      value={value}
      isDisabled={disabled}
      options={all.map((p) => ({ value: p, label: p }))}
      onChange={onChange}
    />
  );
}

/** The details of a number or percent format. */
function NumberDetails({
  format,
  disabled,
  onFormat,
}: {
  format: Extract<DesignFormat, { type: "number" | "percent" }>;
  disabled: boolean;
  onFormat: (format: DesignFormat) => void;
}): ReactNode {
  return (
    <>
      <NumberField
        label={laterMessage("form.design.decimals")}
        value={format.decimals}
        min={0}
        max={10}
        disabled={disabled}
        onCommit={(decimals) => onFormat({ ...format, decimals: Math.round(decimals) })}
      />
      <Select
        label={laterMessage("form.design.separator")}
        value={format.separator}
        isDisabled={disabled}
        options={SEPARATORS.map((s) => ({ value: s, label: laterMessage(`form.design.separator.${s}`) }))}
        onChange={(separator) => onFormat({ ...format, separator })}
      />
      {format.type === "number" ? (
        <>
          <Select
            label={laterMessage("form.design.negative")}
            value={format.negative}
            isDisabled={disabled}
            options={NEGATIVES.map((n) => ({ value: n, label: laterMessage(`form.design.negative.${n}`) }))}
            onChange={(negative) => onFormat({ ...format, negative })}
          />
          <CommittedText
            label={laterMessage("form.design.currency")}
            value={format.currency}
            description={laterMessage("form.design.currencyHelp")}
            onCommit={(currency) => onFormat({ ...format, currency: currency.trim() })}
          />
          {format.currency === "" ? null : (
            <Switch
              isSelected={format.prepend}
              isDisabled={disabled}
              onChange={(prepend) => onFormat({ ...format, prepend })}
            >
              {laterMessage("form.design.prepend")}
            </Switch>
          )}
        </>
      ) : null}
    </>
  );
}

/** Format: how the field shows its value, and what it lets people type. */
function FormatSection({
  format,
  disabled,
  onFormat,
}: {
  format: DesignFormat | undefined;
  disabled: boolean;
  onFormat: (format: DesignFormat | null) => void;
}): ReactNode {
  return (
    <fieldset className="paper-design-behaviour" data-design-field="format" disabled={disabled}>
      <legend className="paper-field-label">{laterMessage("form.design.format")}</legend>
      <Select
        label={laterMessage("form.design.formatKind")}
        value={choiceOf(format)}
        isDisabled={disabled}
        options={FORMAT_CHOICES.map((c) => ({ value: c, label: laterMessage(`form.design.format.${c}`) }))}
        onChange={(choice) => onFormat(formatFor(choice))}
      />
      {format?.type === "number" || format?.type === "percent" ? (
        <NumberDetails format={format} disabled={disabled} onFormat={onFormat} />
      ) : null}
      {format?.type === "date" || format?.type === "time" ? (
        <PatternSelect
          label={laterMessage("form.design.pattern")}
          patterns={format.type === "date" ? DATE_PATTERNS : TIME_PATTERNS}
          value={format.pattern}
          disabled={disabled}
          onChange={(pattern) => onFormat({ ...format, pattern })}
        />
      ) : null}
    </fieldset>
  );
}

/**
 * `text` as a range's end: undefined when empty, the old end when it isn't a number. Commas group
 * thousands ("1,000", "1,234.5"), except a lone comma not followed by a group of three, which is
 * a decimal mark ("1,5").
 */
export function endOf(text: string, old: number | undefined): number | undefined {
  const t = text.replace(/\s/g, "");
  if (t === "") return undefined;
  const grouped = t.includes(".") || /^[-+]?\d{1,3}(,\d{3})+$/.test(t);
  const n = Number(grouped ? t.replaceAll(",", "") : t.replace(",", "."));
  return Number.isFinite(n) ? n : old;
}

/** Validation: the least and greatest value accepted, each optional. */
function ValidationSection({
  range,
  disabled,
  onValidate,
}: {
  range: DesignRange | undefined;
  disabled: boolean;
  onValidate: (range: DesignRange | null) => void;
}): ReactNode {
  const commit = (next: DesignRange) => onValidate(next.min === undefined && next.max === undefined ? null : next);
  const min = range?.min;
  const max = range?.max;
  const wrong = min !== undefined && max !== undefined && min > max;
  return (
    <fieldset className="paper-design-behaviour" data-design-field="validate" disabled={disabled}>
      <legend className="paper-field-label">{laterMessage("form.design.validate")}</legend>
      <p className="paper-field-help">{laterMessage("form.design.validateHelp")}</p>
      <CommittedText
        label={laterMessage("form.design.min")}
        value={min === undefined ? "" : String(min)}
        errorMessage={wrong ? laterMessage("form.design.rangeWrong") : undefined}
        onCommit={(text) => commit({ min: endOf(text, min), max })}
      />
      <CommittedText
        label={laterMessage("form.design.max")}
        value={max === undefined ? "" : String(max)}
        onCommit={(text) => commit({ min, max: endOf(text, max) })}
      />
    </fieldset>
  );
}

/** Calculation: what the value is computed from. A function waits for its first field to be ticked. */
function CalculationSection({
  calculation,
  sources,
  disabled,
  onCalculate,
  onOrder,
}: {
  calculation: DesignCalculation | undefined;
  sources: readonly string[];
  disabled: boolean;
  onCalculate: (calculation: DesignCalculation | null) => void;
  onOrder: (() => void) | undefined;
}): ReactNode {
  const [chosen, setChosen] = useState<DesignFunction | "none">(calculation?.function ?? "none");
  // The file's calculation wins over a choice still waiting for its fields.
  const shown = calculation?.function ?? chosen;
  const fields = new Set(calculation?.fields ?? []);
  // A calculation can read a name that isn't another field's own, such as a parent's that sums its
  // children: it is listed, ticked, so a change to the others keeps it.
  const listed = [...(calculation?.fields ?? []).filter((f) => !sources.includes(f)), ...sources];
  const toggled = (name: string, yes: boolean) => {
    if (shown === "none") return;
    const next = listed.filter((s) => (s === name ? yes : fields.has(s)));
    onCalculate(next.length === 0 ? null : { function: shown, fields: next });
  };
  return (
    <fieldset className="paper-design-behaviour" data-design-field="calculate" disabled={disabled}>
      <legend className="paper-field-label">{laterMessage("form.design.calculate")}</legend>
      <Select
        label={laterMessage("form.design.calculateKind")}
        value={shown}
        isDisabled={disabled}
        options={(["none", ...FUNCTIONS] as const).map((f) => ({
          value: f,
          label: laterMessage(`form.design.calculate.${f}`),
        }))}
        onChange={(next) => {
          setChosen(next);
          if (next === "none") onCalculate(null);
          else if (calculation !== undefined) onCalculate({ ...calculation, function: next });
        }}
      />
      {shown === "none" ? null : (
        <fieldset className="paper-design-lock-fields">
          <legend className="paper-field-label">{laterMessage("form.design.calculateFields")}</legend>
          {listed.length === 0 ? (
            <p className="paper-field-help">{laterMessage("form.design.calculateNone")}</p>
          ) : (
            listed.map((name) => (
              <Checkbox key={name} isSelected={fields.has(name)} onChange={(yes) => toggled(name, yes)}>
                {name}
              </Checkbox>
            ))
          )}
        </fieldset>
      )}
      {calculation === undefined || onOrder === undefined ? null : (
        <Button size={26} onPress={onOrder}>
          {laterMessage("form.design.calculationOrderButton")}
        </Button>
      )}
    </fieldset>
  );
}

/** The Format, Validation and Calculation sections of a text field or dropdown. */
export function DesignBehaviour(props: DesignBehaviourProps): ReactNode {
  const off = props.disabled !== undefined;
  const { behaviour } = props;
  return (
    <div className="paper-design-behaviours">
      {props.disabled === undefined ? null : <Notice tone="neutral" title={props.disabled} />}
      {behaviour.script === true && !off ? (
        <Notice tone="warning" title={laterMessage("form.design.scriptReplaced")} />
      ) : null}
      {props.kind === "text" ? (
        <FormatSection format={behaviour.format} disabled={off} onFormat={props.onFormat} />
      ) : null}
      <ValidationSection range={behaviour.validate} disabled={off} onValidate={props.onValidate} />
      {props.kind === "text" ? (
        <CalculationSection
          calculation={behaviour.calculate}
          sources={props.sources}
          disabled={off}
          onCalculate={props.onCalculate}
          onOrder={props.onCalculationOrder}
        />
      ) : null}
    </div>
  );
}
