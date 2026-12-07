// The Header & footer tab (Paper A03): a grid of six slots, the tokens that go into the slot being
// typed in, the size, the margins at the top and the bottom, and how the date is written. Tokens
// are shown in square brackets ("[Page] of [Pages]") and written as braces when the mark is added.

import { type ReactNode, useRef } from "react";
import { Button } from "../components/button.js";
import { Select, TextInput } from "../components/field.js";
import { laterMessage } from "../later-messages.js";
import { LookRow, type MarkFont, NumberField } from "./fields.js";
import {
  DATE_FORMATS,
  type DateFormat,
  formatDate,
  type HeaderFooterValues,
  MARK_SLOTS,
  MARK_TOKENS,
  type MarkSlot,
} from "./model.js";

/** Props of `HeaderFooterTab`. */
export interface HeaderFooterTabProps {
  readonly values: HeaderFooterValues;
  readonly onChange: (change: Partial<HeaderFooterValues>) => void;
  readonly fonts: readonly MarkFont[];
  readonly missing: readonly string[];
  /** Today, for the date formats' examples. */
  readonly today: Date;
  /** The slot the overlap notice describes. */
  readonly overlapping: MarkSlot | undefined;
}

/** Where the caret was in the slot last typed in. */
interface Caret {
  readonly slot: MarkSlot;
  readonly start: number;
  readonly end: number;
}

/** The Header & footer tab's form. */
export function HeaderFooterTab(props: HeaderFooterTabProps): ReactNode {
  const { values, onChange } = props;
  const grid = useRef<HTMLFieldSetElement>(null);
  const caret = useRef<Caret>({ slot: "bottomRight", start: values.slots[5].length, end: values.slots[5].length });
  const setSlot = (slot: MarkSlot, text: string) => {
    const at = MARK_SLOTS.indexOf(slot);
    const slots = values.slots.map((was, i) => (i === at ? text : was)) as unknown as HeaderFooterValues["slots"];
    onChange({ slots });
  };
  const remember = (slot: MarkSlot, input: HTMLInputElement) => {
    caret.current = { slot, start: input.selectionStart ?? 0, end: input.selectionEnd ?? 0 };
  };
  const insert = (token: string) => {
    // A slot that still has the focus says where its caret is now: a press that doesn't take the
    // focus (WebKitGTK's under WebDriver) leaves it there, and moving the caret there fired nothing.
    const inputs = Array.from(grid.current?.querySelectorAll("input") ?? []);
    const focused = inputs.indexOf(grid.current?.ownerDocument.activeElement as HTMLInputElement);
    const focusedSlot = MARK_SLOTS[focused];
    const focusedInput = inputs[focused];
    if (focusedSlot !== undefined && focusedInput !== undefined) remember(focusedSlot, focusedInput);
    const { slot, start, end } = caret.current;
    const text = values.slots[MARK_SLOTS.indexOf(slot)] ?? "";
    setSlot(slot, text.slice(0, start) + token + text.slice(end));
    const at = start + token.length;
    caret.current = { slot, start: at, end: at };
    // The slot's input is back in focus, with the caret after the token.
    requestAnimationFrame(() => {
      const input = grid.current?.querySelectorAll("input")[MARK_SLOTS.indexOf(slot)];
      input?.focus();
      input?.setSelectionRange(at, at);
    });
  };
  return (
    <div className="paper-marks-fields">
      <fieldset className="paper-marks-slots" ref={grid}>
        <legend className="paper-visually-hidden">{laterMessage("pagemarks.slots")}</legend>
        {MARK_SLOTS.map((slot, i) => (
          <TextInput
            key={slot}
            label={laterMessage(`pagemarks.slot.${slot}`)}
            value={values.slots[i] ?? ""}
            // Kept as the text changes and the caret moves, not only when the slot loses the focus:
            // a press on a token button doesn't always take the focus from the slot first
            // (WebKitGTK's doesn't under WebDriver), and the token then went to the slot that last
            // lost it.
            onChange={(text) => {
              setSlot(slot, text);
              const input = grid.current?.querySelectorAll("input")[i];
              if (input !== undefined) remember(slot, input);
            }}
            onSelect={(event) => remember(slot, event.target as HTMLInputElement)}
            onBlur={(event) => remember(slot, event.target as HTMLInputElement)}
            {...(props.overlapping === slot ? { description: laterMessage("pagemarks.slot.overlap") } : {})}
          />
        ))}
      </fieldset>
      <fieldset className="paper-marks-tokens">
        <legend className="paper-visually-hidden">{laterMessage("pagemarks.tokens")}</legend>
        <span className="paper-marks-tokens-label" aria-hidden="true">
          {laterMessage("pagemarks.tokens")}
        </span>
        {MARK_TOKENS.map((token) => (
          <Button
            key={token.id}
            size={30}
            aria-label={laterMessage(`pagemarks.token.${token.id}.name`)}
            onPress={() => insert(token.typed)}
          >
            {laterMessage(`pagemarks.token.${token.id}`)}
          </Button>
        ))}
      </fieldset>
      <p className="paper-marks-help">{laterMessage("pagemarks.tokens.help")}</p>
      <LookFields {...props} />
    </div>
  );
}

/** Font, size, the two margins and how the date is written. */
function LookFields({ values, onChange, fonts, missing, today }: HeaderFooterTabProps): ReactNode {
  return (
    <>
      <LookRow fonts={fonts} missing={missing} values={values} onChange={onChange} />
      <div className="paper-marks-row">
        <NumberField
          label={laterMessage("pagemarks.margin.top")}
          value={values.top}
          min={0}
          max={500}
          onChange={(top) => onChange({ top })}
        />
        <NumberField
          label={laterMessage("pagemarks.margin.bottom")}
          value={values.bottom}
          min={0}
          max={500}
          onChange={(bottom) => onChange({ bottom })}
        />
      </div>
      <Select
        label={laterMessage("pagemarks.date")}
        value={values.dateFormat}
        onChange={(dateFormat: DateFormat | "stored") => onChange({ dateFormat })}
        options={[
          ...(values.storedDate === undefined
            ? []
            : [
                { value: "stored" as const, label: laterMessage("pagemarks.date.stored", { date: values.storedDate }) },
              ]),
          ...DATE_FORMATS.map((format) => ({ value: format, label: formatDate(today, format) })),
        ]}
      />
    </>
  );
}
