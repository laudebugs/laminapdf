// Fill & Sign's toolbar (Paper P01), under the top bar while the mode is on: the field stepper
// ("Field 3 of 12" between Previous field and Next field), Highlight, the flat-form tools, Sign ▾,
// then at the end the required count and Form data ▾ (import, export, reset and flatten). Each
// command's control is its command's view, so it is disabled, with the reason, when the command
// can't run; the stepper is also off, and says why, on a file without fields.

import type { ReactNode } from "react";
import { commandEntry } from "../commands/menu-entry.js";
import { type CommandView, useCommand } from "../commands/react.js";
import { Button } from "../components/button.js";
import { Stepper, type StepperPlace } from "../components/stepper.js";
import { ToolToggle } from "../components/toggle.js";
import { laterCountMessage, laterMessage } from "../later-messages.js";
import { Menu, type MenuEntry, MenuTrigger } from "../overlays/popover.js";

/** Flat-form placement tools in Fill & Sign's toolbar (Paper P01). */
export type FlatFormTool = "text" | "check" | "date";

/** Props of `FormToolbar`. */
export interface FormToolbarProps {
  /** Whether the fields are tinted. */
  readonly highlight: boolean;
  /** Which flat-form placement tool is active, if any. */
  readonly tool?: FlatFormTool | undefined;
  /** Required fields filled and in all; undefined while the form is read. */
  readonly required: { readonly filled: number; readonly total: number } | undefined;
  /** Whether the form has fields: without them the stepper and the Form data menu are off. */
  readonly hasFields?: boolean;
  /** How many fields hold an entry the form refused: the note counts them in the danger colour. */
  readonly attention?: number;
  /**
   * Where the focus is in the form's tab order: the focused stop's number and how many stops
   * there are. Left out, the stepper names no place.
   */
  readonly place?: StepperPlace;
}

/** The three flat-form placement tools in toolbar order. */
const FLAT_TOOLS = [
  { tool: "text", command: "form.add-text", icon: "add-text", label: "form.addText" },
  { tool: "check", command: "form.add-check", icon: "check", label: "form.addCheck" },
  { tool: "date", command: "form.add-date", icon: "date", label: "form.addDate" },
] as const;

/** A single flat-form placement toggle bound to its command. */
function FlatToolToggle({
  item,
  active,
}: {
  item: (typeof FLAT_TOOLS)[number];
  active: FlatFormTool | undefined;
}): ReactNode {
  const view = useCommand(item.command);
  return (
    <ToolToggle
      icon={item.icon}
      isSelected={active === item.tool}
      isDisabled={view.availability.state !== "available"}
      onChange={() => view.run()}
    >
      {laterMessage(item.label)}
    </ToolToggle>
  );
}

/** The Form data menu's commands in menu order; reset and flatten change the form, so they come last. */
const DATA_ITEMS = [
  { id: "form.import-data", icon: "download" },
  { id: "form.export-data", icon: "upload" },
  { id: "form.reset-fields", icon: "reset" },
  { id: "form.flatten-fields", icon: "flatten" },
] as const;

type DataId = (typeof DATA_ITEMS)[number]["id"];

/** The Form data ▾ menu: import, export, reset and flatten, with its note under the items. */
function FormDataMenu({ hasFields }: { hasFields: boolean }): ReactNode {
  const views: Record<DataId, CommandView> = {
    "form.import-data": useCommand("form.import-data"),
    "form.export-data": useCommand("form.export-data"),
    "form.reset-fields": useCommand("form.reset-fields"),
    "form.flatten-fields": useCommand("form.flatten-fields"),
  };
  const items: MenuEntry<DataId>[] = DATA_ITEMS.map(({ id, icon }) => {
    const { availability, title } = views[id];
    const noForm = !hasFields;
    const reason = availability.state === "disabled" ? availability.reason : undefined;
    return {
      id,
      label: title,
      icon,
      ...(reason !== undefined || noForm
        ? { isDisabled: true, disabledReason: reason ?? laterMessage("form.data.noForm") }
        : {}),
    };
  });
  return (
    <MenuTrigger>
      <Button size={30}>{laterMessage("form.data")}</Button>
      <Menu
        aria-label={laterMessage("form.data")}
        items={items}
        platform="other"
        note={laterMessage("form.data.note")}
        onAction={(id) => views[id].run()}
      />
    </MenuTrigger>
  );
}

/** What the field stepper says: the focused stop's number, how many stops there are, or that there are none. */
function stepperText(place: StepperPlace | undefined, noFields: boolean): string | undefined {
  if (noFields) return laterMessage("form.stepper.none");
  if (place === undefined) return undefined;
  if (place.number === undefined) {
    return laterCountMessage(place.total, { one: "form.stepper.count.one", many: "form.stepper.count.many" });
  }
  return laterMessage("form.stepper.place", { number: place.number, total: place.total });
}

/** Previous field and Next field around the focused field's place, as Shift+Tab and Tab move; off on a file without fields. */
function FieldStepper({ place, noFields }: { place: StepperPlace | undefined; noFields: boolean }): ReactNode {
  return (
    <Stepper
      label={laterMessage("form.stepper")}
      previous={useCommand("form.focus-previous-field")}
      next={useCommand("form.focus-next-field")}
      text={stepperText(place, noFields)}
      offReason={noFields ? laterMessage("form.stepper.none") : undefined}
    />
  );
}

/** Sign ▾: Add a signature image, with what an image does and doesn't prove under it. */
function SignMenu(): ReactNode {
  const signature = useCommand("sign.add-signature-image");
  if (signature.availability.state === "hidden") return null;
  const items = [
    commandEntry("add-image", signature, { label: laterMessage("sign.toolbar.add"), icon: "signature-image" }),
  ];
  return (
    <MenuTrigger>
      <Button size={30} icon="signature-image">
        {laterMessage("sign.toolbar")}
      </Button>
      <Menu
        aria-label={laterMessage("sign.toolbar")}
        items={items}
        platform="other"
        note={laterMessage("sign.toolbar.proof")}
        onAction={() => signature.run()}
      />
    </MenuTrigger>
  );
}

/** The required count and the count of refused entries, when there are any. */
function RequiredNote({
  required,
  attention,
}: {
  required: FormToolbarProps["required"];
  attention: number;
}): ReactNode {
  const hasRequired = required !== undefined && required.total > 0;
  if (!hasRequired && attention === 0) return null;
  return (
    <span className="paper-form-required" role="status">
      {hasRequired ? laterMessage("form.required.count", required) : null}
      {attention === 0 ? null : (
        <>
          {hasRequired ? " · " : null}
          <span className="paper-form-attention">
            {laterCountMessage(attention, { one: "form.attention.one", many: "form.attention.many" })}
          </span>
        </>
      )}
    </span>
  );
}

/** Fill & Sign's toolbar. */
export function FormToolbar({
  highlight,
  tool,
  required,
  hasFields = true,
  attention = 0,
  place,
}: FormToolbarProps): ReactNode {
  const tint = useCommand("form.toggle-field-highlight");
  return (
    <div className="paper-form-toolbar" role="toolbar" aria-label={laterMessage("form.toolbar")}>
      <FieldStepper place={place} noFields={!hasFields || place?.total === 0} />
      <ToolToggle
        icon="eye"
        isSelected={highlight}
        isDisabled={tint.availability.state !== "available"}
        onChange={() => tint.run()}
      >
        {laterMessage("form.highlight")}
      </ToolToggle>
      <span className="paper-form-toolbar-sep" aria-hidden="true" />
      {FLAT_TOOLS.map((item) => (
        <FlatToolToggle key={item.tool} item={item} active={tool} />
      ))}
      <span className="paper-form-toolbar-sep" aria-hidden="true" />
      <SignMenu />
      <span className="paper-form-toolbar-end">
        <RequiredNote required={required} attention={attention} />
        <FormDataMenu hasFields={hasFields} />
      </span>
    </div>
  );
}
