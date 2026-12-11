// Text fields and the select (§7.19): the label above, help or error text below, wired with
// `aria-describedby` and `aria-invalid`. React Aria's TextField and Select do the wiring; the
// select's list is a popover drawn like a menu (§7.26).

import { Icon } from "@laminapdf/icons/react";
import { Fragment, type ReactNode } from "react";
import {
  Popover as AriaPopover,
  Select as AriaSelect,
  type SelectProps as AriaSelectProps,
  TextArea as AriaTextArea,
  TextField as AriaTextField,
  type TextFieldProps as AriaTextFieldProps,
  Button,
  FieldError,
  Header,
  Input,
  type Key,
  Label,
  ListBox,
  ListBoxItem,
  ListBoxSection,
  SelectValue,
  Text,
} from "react-aria-components";
import { POPOVER_LAYER, POPOVER_OFFSET, PopoverLayer } from "../overlays/popover.js";

/** What every field shows around its control. */
export interface FieldText {
  /** The visible label, above the control. Never a placeholder instead. */
  label: string;
  /** Help text below the control. */
  description?: string;
  /** An error, shown below in `danger` in place of the help text, and marking the field invalid. */
  errorMessage?: string;
}

type TextFieldBase = Omit<AriaTextFieldProps, "className" | "style" | "children" | "isInvalid"> & FieldText;

/** Props of `TextInput` and `TextArea`. */
export interface TextInputProps extends TextFieldBase {
  /** A hint shown while the field is empty; the label still names it. */
  placeholder?: string;
}

/** Under a field: its help text, or in its place the error, which also marks the field invalid. */
function FieldBelow({
  description,
  errorMessage,
}: {
  description: string | undefined;
  errorMessage: string | undefined;
}): ReactNode {
  return (
    <>
      {errorMessage === undefined && description !== undefined ? (
        <Text slot="description" className="paper-field-help">
          {description}
        </Text>
      ) : null}
      <FieldError className="paper-field-error">{errorMessage}</FieldError>
    </>
  );
}

function FieldShell({ label, description, errorMessage, children, ...rest }: TextFieldBase & { children: ReactNode }) {
  return (
    <AriaTextField {...rest} isInvalid={errorMessage !== undefined} className="paper-field">
      <Label className="paper-field-label">{label}</Label>
      {children}
      <FieldBelow description={description} errorMessage={errorMessage} />
    </AriaTextField>
  );
}

/** A one-line text field: 32 px high on desktop, 44 px with 16 px text on touch. */
export function TextInput({ placeholder, ...rest }: TextInputProps): ReactNode {
  return (
    <FieldShell {...rest}>
      <Input className="paper-input" {...(placeholder === undefined ? {} : { placeholder })} />
    </FieldShell>
  );
}

/** A multi-line text field that grows only vertically. */
export function TextArea({ placeholder, ...rest }: TextInputProps): ReactNode {
  return (
    <FieldShell {...rest}>
      <AriaTextArea className="paper-input paper-textarea" {...(placeholder === undefined ? {} : { placeholder })} />
    </FieldShell>
  );
}

/** One choice in a `Select`. */
export interface SelectOption<Value extends string> {
  /** The value `onChange` receives. */
  value: Value;
  /** The visible text, which is also the option's name and its type-ahead text. */
  label: string;
  /** A line under the label, such as what choosing it costs ("Downloads 100.3 KB the first time"). */
  description?: string;
  /** Whether the choice is listed but can't be chosen. */
  isDisabled?: boolean;
  /** The heading of the group it is listed under ("On this Mac"); choices of one group come together. */
  group?: string;
}

/** What every select takes, labelled or not. */
interface SelectChoices<Value extends string> {
  /** The choices, in order. */
  options: readonly SelectOption<Value>[];
  /** The chosen value. */
  value: Value;
  /** Called with the value the user chose. */
  onChange: (value: Value) => void;
  /** Whether the select can't be used. */
  isDisabled?: boolean;
}

/** Props of `Select`. */
export interface SelectProps<Value extends string> extends FieldText, SelectChoices<Value> {}

/** Props of `CellSelect`. */
export interface CellSelectProps<Value extends string> extends SelectChoices<Value> {
  /** Its name, as its column header shows it for the row: "Range 2, style". */
  "aria-label": string;
  /** Whether it takes the focus when it first shows. */
  autoFocus?: boolean;
  /** Called when it takes the focus. */
  onFocus?: () => void;
}

/** `options` in runs of one group each, in order; options with no group make runs of their own. */
function groupsOf<Value extends string>(
  options: readonly SelectOption<Value>[],
): { group: string | undefined; options: SelectOption<Value>[] }[] {
  const runs: { group: string | undefined; options: SelectOption<Value>[] }[] = [];
  for (const option of options) {
    const last = runs.at(-1);
    if (last !== undefined && last.group === option.group) last.options.push(option);
    else runs.push({ group: option.group, options: [option] });
  }
  return runs;
}

/** React Aria `Select` props derived from a select's choices. */
function ariaSelectProps<Value extends string>({
  options,
  value,
  onChange,
  isDisabled = false,
}: SelectChoices<Value>): Pick<
  AriaSelectProps<SelectOption<Value>>,
  "value" | "onChange" | "isDisabled" | "disabledKeys"
> {
  return {
    value,
    // A single select only ever reports one of its own keys, never none.
    onChange: (key: Key | null) => onChange(key as Value),
    isDisabled,
    disabledKeys: options.filter((option) => option.isDisabled === true).map((option) => option.value),
  };
}

/** One option: a check when chosen, the label, and the description under it. */
function SelectItem<Value extends string>({ option }: { option: SelectOption<Value> }): ReactNode {
  return (
    <ListBoxItem id={option.value} textValue={option.label} className="paper-menu-item paper-select-item">
      {({ isSelected }) => (
        <>
          {isSelected ? <Icon name="check" /> : <span className="paper-menu-icon" />}
          <Text slot="label">{option.label}</Text>
          {option.description === undefined ? null : (
            <Text slot="description" className="paper-menu-reason">
              {option.description}
            </Text>
          )}
        </>
      )}
    </ListBoxItem>
  );
}

/** The button that shows the chosen option, and the list it opens, drawn like a menu. */
function SelectControl<Value extends string>({ options }: { options: readonly SelectOption<Value>[] }): ReactNode {
  return (
    <>
      <Button className="paper-input paper-select-button">
        {/* The chosen option's name alone: not its description, and none of React Aria's own
            (English) placeholder for a value that isn't one of the options. */}
        <SelectValue<SelectOption<Value>> className="paper-select-value">
          {({ selectedText, isPlaceholder }) => (isPlaceholder ? "" : selectedText)}
        </SelectValue>
        <Icon name="chevron-down" size={16} className="paper-select-chevron" />
      </Button>
      <AriaPopover className="paper-popover paper-select-popover" offset={POPOVER_OFFSET} style={POPOVER_LAYER}>
        <PopoverLayer>
          <ListBox className="paper-menu paper-select-list">
            {groupsOf(options).map(({ group, options: grouped }) => {
              const items = grouped.map((option) => <SelectItem key={option.value} option={option} />);
              const key = `${group ?? ""}:${grouped[0]?.value ?? ""}`;
              return group === undefined ? (
                <Fragment key={key}>{items}</Fragment>
              ) : (
                <ListBoxSection key={key} className="paper-select-section">
                  <Header className="paper-select-header">{group}</Header>
                  {items}
                </ListBoxSection>
              );
            })}
          </ListBox>
        </PopoverLayer>
      </AriaPopover>
    </>
  );
}

/**
 * A select with the Paper look: the field shows the chosen option and a chevron, and opens a list
 * drawn like Lamina's menus, with a check on the chosen option, a header for each group and a
 * line under an option that has a description. Lamina draws it, not the browser, so it follows
 * the theme and palette. A click, Enter, Space, Alt+Down or the arrows open it; letters jump to an
 * option, and Escape closes it with the value unchanged.
 */
export function Select<Value extends string>({
  label,
  description,
  errorMessage,
  ...choices
}: SelectProps<Value>): ReactNode {
  return (
    <AriaSelect {...ariaSelectProps(choices)} isInvalid={errorMessage !== undefined} className="paper-field">
      <Label className="paper-field-label">{label}</Label>
      <SelectControl options={choices.options} />
      <FieldBelow description={description} errorMessage={errorMessage} />
    </AriaSelect>
  );
}

/** A `Select` with no label of its own, for a table cell whose column header names it. */
export function CellSelect<Value extends string>({
  "aria-label": name,
  autoFocus = false,
  onFocus,
  ...choices
}: CellSelectProps<Value>): ReactNode {
  return (
    <AriaSelect
      {...ariaSelectProps(choices)}
      aria-label={name}
      autoFocus={autoFocus}
      {...(onFocus === undefined ? {} : { onFocus })}
      className="paper-cell-select"
    >
      <SelectControl options={choices.options} />
    </AriaSelect>
  );
}
