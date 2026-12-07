// Form design's inspector (Paper P05): the selected field's name, accessible label, a button's
// text, options, flags, format, validation and calculation, position and a signature field's lock
// and seed values, then Duplicate and Delete. Position is the typed way to every drag (WCAG 2.5.7). Each commit, a name on Enter or blur, a toggle, an option, is one edit
// the app makes; this draws what it is given and says what a person changed.

import { type ReactNode, useId } from "react";
import { Button, IconButton } from "../components/button.js";
import { Checkbox, Radio, RadioGroup, Switch } from "../components/choice.js";
import { Notice } from "../components/notice.js";
import { NumberField } from "../content/inspector.js";
import { laterMessage } from "../later-messages.js";
import { CommittedText } from "./committed-text.js";
import {
  DesignBehaviour,
  type DesignBehaviourView,
  type DesignCalculation,
  type DesignFormat,
  type DesignRange,
} from "./design-behaviour.js";

/** The kinds of field the inspector knows. */
export type DesignKind = "text" | "checkBox" | "radioGroup" | "comboBox" | "listBox" | "pushButton" | "signature";

/** One option of a dropdown or list box. */
export interface DesignOption {
  readonly export: string;
  readonly display?: string | undefined;
}

/** A signature field's lock, as the inspector edits it. */
export interface DesignLock {
  readonly action: "none" | "all" | "include" | "exclude";
  /** The fully qualified names the lock names, for `include` and `exclude`. */
  readonly fields: readonly string[];
}

/** What a signature field asks its signer for, as the inspector edits it. */
export interface DesignSeed {
  /** The reasons the signer may give, in the order offered. */
  readonly reasons: readonly string[];
  /** The signer must give one of `reasons`. */
  readonly reasonsRequired: boolean;
}

/** A field's position and size, in points from the page's top-left. */
export interface DesignGeometry {
  readonly x: number;
  readonly y: number;
  readonly width: number;
  readonly height: number;
}

/** The field the inspector shows. */
export interface DesignFieldView {
  readonly kind: DesignKind;
  readonly name: string;
  /** `/TU`; empty when it has none. */
  readonly label: string;
  /** A dropdown's or list box's options. */
  readonly options: readonly DesignOption[];
  /** A dropdown takes typed answers. */
  readonly editable: boolean;
  /** A text field takes several lines. */
  readonly multiline: boolean;
  readonly required: boolean;
  readonly readOnly: boolean;
  /** Its widgets print. */
  readonly printed: boolean;
  /** A push button's text; undefined for other kinds. */
  readonly caption?: string;
  /** Where its first widget is. */
  readonly geometry: DesignGeometry;
  /** A signature field's lock; undefined for other kinds. */
  readonly lock?: DesignLock;
  /** A signature field's seed values; undefined for other kinds. */
  readonly seed?: DesignSeed;
  /** The names of the form's other fields, which a lock can name. */
  readonly others: readonly string[];
  /** Why a change asks first (a signature locks it, or it is signed). */
  readonly locked?: string;
  /** 0-based page of the first widget. */
  readonly page: number;
}

/** Props of `DesignInspector`. */
export interface DesignInspectorProps {
  /** The field selected; undefined when several are. */
  readonly field?: DesignFieldView;
  /** How many fields are selected. */
  readonly count: number;
  /** For several fields: the flags they share. */
  readonly shared?: { readonly required: boolean; readonly readOnly: boolean };
  /** What is wrong with the name last typed ("Another field is called …"). */
  readonly nameError?: string | undefined;
  /** Renames the field. */
  readonly onName: (name: string) => void;
  /** Sets the accessible label. */
  readonly onLabel: (label: string) => void;
  /** Replaces the options. */
  readonly onOptions: (options: readonly DesignOption[]) => void;
  /** Lets people type their own answer, or not. */
  readonly onEditable: (editable: boolean) => void;
  /** Several lines on or off. */
  readonly onMultiline: (multiline: boolean) => void;
  /** Makes the field (or every selected one) required, or not. */
  readonly onRequired: (required: boolean) => void;
  /** Makes the field (or every selected one) read-only, or not. */
  readonly onReadOnly: (readOnly: boolean) => void;
  /** Prints the field, or hides it when the page is printed. */
  readonly onPrinted?: (printed: boolean) => void;
  /** Why Hidden when printed can't change (a PDF/A file); undefined when it can. */
  readonly printDisabled?: string | undefined;
  /** Sets a push button's text. */
  readonly onCaption?: (caption: string) => void;
  /** Sets what a signature field asks its signer for. */
  readonly onSeed?: (change: Partial<DesignSeed>) => void;
  /** Moves or resizes the first widget: only what changed. */
  readonly onGeometry: (change: Partial<DesignGeometry>) => void;
  /** Sets what signing the field locks. */
  readonly onLock: (lock: DesignLock) => void;
  /** A text field's or dropdown's format, validation and calculation; undefined while unread. */
  readonly behaviour?: DesignBehaviourView | undefined;
  /** Why the behaviour can't change (a PDF/A file); undefined when it can. */
  readonly behaviourDisabled?: string | undefined;
  /** Sets or (`null`) removes the format. */
  readonly onFormat?: (format: DesignFormat | null) => void;
  /** Sets or (`null`) removes the validation. */
  readonly onValidate?: (range: DesignRange | null) => void;
  /** Sets or (`null`) removes the calculation. */
  readonly onCalculate?: (calculation: DesignCalculation | null) => void;
  /** Opens the Calculation order dialog. */
  readonly onCalculationOrder?: () => void;
  /** Copies the field under a new name. */
  readonly onDuplicate: () => void;
  /** Deletes the field, or every selected one. */
  readonly onDelete: () => void;
}

/** The options: a row each with Move up and Remove, then Add option. */
function OptionsFields({
  options,
  onChange,
}: {
  options: readonly DesignOption[];
  onChange: (options: readonly DesignOption[]) => void;
}): ReactNode {
  const replaced = (at: number, text: string) =>
    options.map((o, i) => (i !== at ? o : o.display === undefined ? { export: text } : { ...o, display: text }));
  return (
    <fieldset className="paper-design-options">
      <legend className="paper-field-label">{laterMessage("form.design.options")}</legend>
      {options.map((option, at) => {
        const n = at + 1;
        return (
          // biome-ignore lint/suspicious/noArrayIndexKey: an option's place is its identity; its text is what is edited
          <div key={at} className="paper-design-option">
            <CommittedText
              label={laterMessage("form.design.option", { n })}
              value={option.display ?? option.export}
              onCommit={(text) => onChange(replaced(at, text))}
            />
            <IconButton
              label={laterMessage("form.design.optionUp", { n })}
              icon="chevron-up"
              size={28}
              isDisabled={at === 0}
              onPress={() =>
                onChange(options.map((_, i) => options[i === at ? at - 1 : i === at - 1 ? at : i] as DesignOption))
              }
            />
            <IconButton
              label={laterMessage("form.design.optionRemove", { n })}
              icon="delete"
              size={28}
              isDisabled={options.length <= 1}
              onPress={() => onChange(options.filter((_, i) => i !== at))}
            />
          </div>
        );
      })}
      <Button
        size={26}
        onPress={() =>
          onChange([...options, { export: laterMessage("form.design.option", { n: options.length + 1 }) }])
        }
      >
        {laterMessage("form.design.addOption")}
      </Button>
    </fieldset>
  );
}

/** X, Y, W and H, each committed on its own. */
function PositionFields({
  geometry,
  onChange,
}: {
  geometry: DesignGeometry;
  onChange: (change: Partial<DesignGeometry>) => void;
}): ReactNode {
  return (
    <fieldset className="paper-content-geometry" data-design-field="position">
      <legend className="paper-field-label">{laterMessage("form.design.position")}</legend>
      <div className="paper-content-geometry-grid">
        <NumberField
          label={laterMessage("content.x")}
          value={geometry.x}
          disabled={false}
          onCommit={(x) => onChange({ x })}
        />
        <NumberField
          label={laterMessage("content.y")}
          value={geometry.y}
          disabled={false}
          onCommit={(y) => onChange({ y })}
        />
        <NumberField
          label={laterMessage("content.width")}
          value={geometry.width}
          min={4}
          disabled={false}
          onCommit={(width) => onChange({ width })}
        />
        <NumberField
          label={laterMessage("content.height")}
          value={geometry.height}
          min={4}
          disabled={false}
          onCommit={(height) => onChange({ height })}
        />
      </div>
    </fieldset>
  );
}

/** What signing a signature field locks. */
function LockFields({
  lock,
  others,
  onChange,
}: {
  lock: DesignLock;
  others: readonly string[];
  onChange: (lock: DesignLock) => void;
}): ReactNode {
  const on = lock.action !== "none";
  const chosen = new Set(lock.fields);
  const toggled = (name: string, yes: boolean) =>
    onChange({ ...lock, fields: others.filter((o) => (o === name ? yes : chosen.has(o))) });
  return (
    <fieldset className="paper-design-lock">
      <Switch isSelected={on} onChange={(yes) => onChange({ action: yes ? "all" : "none", fields: [] })}>
        {laterMessage("form.design.lock")}
      </Switch>
      {on ? (
        <>
          <p className="paper-field-help">{laterMessage("form.design.lockHelp")}</p>
          <RadioGroup
            label={laterMessage("form.design.lock")}
            value={lock.action}
            onChange={(action) =>
              onChange({ action: action as DesignLock["action"], fields: action === "all" ? [] : lock.fields })
            }
          >
            <Radio value="all">{laterMessage("form.design.lock.all")}</Radio>
            <Radio value="include">{laterMessage("form.design.lock.include")}</Radio>
            <Radio value="exclude">{laterMessage("form.design.lock.exclude")}</Radio>
          </RadioGroup>
          {lock.action === "all" ? null : (
            <fieldset className="paper-design-lock-fields">
              <legend className="paper-field-label">{laterMessage("form.design.lockFields")}</legend>
              {others.map((name) => (
                <Checkbox key={name} isSelected={chosen.has(name)} onChange={(yes) => toggled(name, yes)}>
                  {name}
                </Checkbox>
              ))}
            </fieldset>
          )}
        </>
      ) : null}
    </fieldset>
  );
}

/**
 * Required and Read-only for a field that takes a value, Several lines for text, and Hidden when
 * printed for every kind.
 */
function FlagFields({ field, props }: { field: DesignFieldView; props: DesignInspectorProps }): ReactNode {
  const takesValue = field.kind !== "signature" && field.kind !== "pushButton";
  if (!takesValue) return null;
  return (
    <fieldset className="paper-design-flags">
      <legend className="paper-field-label">{laterMessage("form.design.when")}</legend>
      <Switch isSelected={field.required} onChange={props.onRequired}>
        {laterMessage("form.design.required")}
      </Switch>
      <Switch isSelected={field.readOnly} onChange={props.onReadOnly}>
        {laterMessage("form.design.readOnly")}
      </Switch>
      {field.kind === "text" ? (
        <Switch isSelected={field.multiline} onChange={props.onMultiline}>
          {laterMessage("form.design.multiline")}
        </Switch>
      ) : null}
    </fieldset>
  );
}

/**
 * Whether the field prints. On a file that prints every field the switch only makes a hidden field
 * print, so it is off once the field prints, and the note says why.
 */
function PrintFields({ field, props }: { field: DesignFieldView; props: DesignInspectorProps }): ReactNode {
  const note = useId();
  if (props.onPrinted === undefined) return null;
  const locked = props.printDisabled !== undefined && field.printed;
  return (
    <fieldset className="paper-design-flags">
      <legend className="paper-field-label">{laterMessage("form.design.printing")}</legend>
      <Switch
        isSelected={!field.printed}
        isDisabled={locked}
        onChange={(hidden) => props.onPrinted?.(!hidden)}
        {...(props.printDisabled === undefined ? {} : { "aria-describedby": note })}
      >
        {laterMessage("form.design.hiddenWhenPrinted")}
      </Switch>
      {props.printDisabled === undefined ? null : (
        <p id={note} className="paper-field-help">
          {props.printDisabled}
        </p>
      )}
    </fieldset>
  );
}

/** What a signature field asks its signer for: the reasons offered, and whether one must be given. */
function SeedFields({
  seed,
  onChange,
}: {
  seed: DesignSeed;
  onChange: (change: Partial<DesignSeed>) => void;
}): ReactNode {
  return (
    <fieldset className="paper-design-seed">
      <legend className="paper-field-label">{laterMessage("form.design.seed")}</legend>
      <CommittedText
        area
        label={laterMessage("form.design.reasons")}
        value={seed.reasons.join("\n")}
        description={laterMessage("form.design.reasonsHelp")}
        onCommit={(text) => {
          const reasons = text
            .split("\n")
            .map((r) => r.trim())
            .filter((r) => r !== "");
          // Spaces and empty lines alone change nothing, so they make no undo step.
          if (reasons.join("\n") !== seed.reasons.join("\n")) onChange({ reasons });
        }}
      />
      <Switch
        isSelected={seed.reasonsRequired}
        isDisabled={seed.reasons.length === 0}
        onChange={(reasonsRequired) => onChange({ reasonsRequired })}
      >
        {laterMessage("form.design.reasonsRequired")}
      </Switch>
    </fieldset>
  );
}

/** The inspector for one selected field. */
function OneField({ field, props }: { field: DesignFieldView; props: DesignInspectorProps }): ReactNode {
  const choice = field.kind === "comboBox" || field.kind === "listBox";
  return (
    <>
      <header className="paper-comment-inspector-head">
        <h2 className="paper-comment-inspector-title">{laterMessage(`form.design.type.${field.kind}`)}</h2>
        <p className="paper-comment-inspector-context">
          {laterMessage("form.design.context", {
            page: field.page + 1,
            type: laterMessage(`form.design.kind.${field.kind}`),
          })}
        </p>
      </header>
      {field.locked === undefined ? null : <Notice tone="warning" title={field.locked} />}
      <div data-design-field="name">
        <CommittedText
          label={laterMessage("form.design.name")}
          value={field.name}
          description={laterMessage("form.design.nameHelp")}
          errorMessage={props.nameError}
          onCommit={props.onName}
        />
      </div>
      <div data-design-field="label">
        <CommittedText
          label={laterMessage("form.design.label")}
          value={field.label}
          description={laterMessage("form.design.labelHelp")}
          onCommit={props.onLabel}
        />
      </div>
      {field.caption === undefined || props.onCaption === undefined ? null : (
        <div data-design-field="caption">
          <CommittedText label={laterMessage("form.design.caption")} value={field.caption} onCommit={props.onCaption} />
        </div>
      )}
      {choice ? <OptionsFields options={field.options} onChange={props.onOptions} /> : null}
      {field.kind === "comboBox" ? (
        <Switch isSelected={field.editable} onChange={props.onEditable}>
          {laterMessage("form.design.editable")}
        </Switch>
      ) : null}
      <FlagFields field={field} props={props} />
      <PrintFields field={field} props={props} />
      {(field.kind === "text" || field.kind === "comboBox") && props.behaviour !== undefined ? (
        <DesignBehaviour
          // A function chosen and waiting for its fields belongs to this field, not the next one selected.
          key={field.name}
          kind={field.kind}
          behaviour={props.behaviour}
          sources={field.others}
          disabled={props.behaviourDisabled}
          onFormat={(format) => props.onFormat?.(format)}
          onValidate={(range) => props.onValidate?.(range)}
          onCalculate={(calculation) => props.onCalculate?.(calculation)}
          onCalculationOrder={props.onCalculationOrder}
        />
      ) : null}
      <PositionFields geometry={field.geometry} onChange={props.onGeometry} />
      {field.lock === undefined ? null : <LockFields lock={field.lock} others={field.others} onChange={props.onLock} />}
      {field.seed === undefined || props.onSeed === undefined ? null : (
        <SeedFields seed={field.seed} onChange={props.onSeed} />
      )}
    </>
  );
}

/** The inspector for several selected fields: the flags they share. */
function SeveralFields({ props }: { props: DesignInspectorProps }): ReactNode {
  return (
    <>
      <header className="paper-comment-inspector-head">
        <h2 className="paper-comment-inspector-title">{laterMessage("form.design.several", { count: props.count })}</h2>
        <p className="paper-comment-inspector-context">{laterMessage("form.design.severalHelp")}</p>
      </header>
      <fieldset className="paper-design-flags">
        <legend className="paper-field-label">{laterMessage("form.design.when")}</legend>
        <Switch isSelected={props.shared?.required ?? false} onChange={props.onRequired}>
          {laterMessage("form.design.required")}
        </Switch>
        <Switch isSelected={props.shared?.readOnly ?? false} onChange={props.onReadOnly}>
          {laterMessage("form.design.readOnly")}
        </Switch>
      </fieldset>
    </>
  );
}

/** Form design's inspector. */
export function DesignInspector(props: DesignInspectorProps): ReactNode {
  return (
    <div className="paper-comment-inspector paper-content-inspector paper-design-inspector">
      {props.field === undefined ? <SeveralFields props={props} /> : <OneField field={props.field} props={props} />}
      <div className="paper-comment-inspector-actions">
        {props.field === undefined ? null : (
          <Button size={30} icon="copy" onPress={props.onDuplicate}>
            {laterMessage("form.design.duplicate")}
          </Button>
        )}
        <Button size={30} variant="danger" icon="delete" onPress={props.onDelete}>
          {laterMessage(props.field === undefined ? "form.design.deleteMany" : "form.design.delete")}
        </Button>
      </div>
    </div>
  );
}
