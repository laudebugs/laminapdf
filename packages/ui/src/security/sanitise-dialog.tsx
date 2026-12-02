// The Sanitise dialog (Paper G07): what the file holds, category by category, before anything goes.
// A summary with the total found, the Preset select, the checklist (a fieldset) with what each
// category holds in plain words, its count and a button that lists its items, "Earlier versions"
// always ticked, and the button whose count follows the ticks. Scanning shows skeleton rows,
// nothing found an empty state, a signed file the signatures the rewrite removes, a category that
// can't be read its reason. One status region says each phase. A pure view over `SanitiseFlow`'s
// state; on a phone, Dialog makes it a sheet at the large detent.

import { type ReactNode, useId, useState } from "react";
import { Button, IconButton } from "../components/button.js";
import { Checkbox } from "../components/choice.js";
import { EmptyState } from "../components/empty-state.js";
import { Select } from "../components/field.js";
import { Notice } from "../components/notice.js";
import { laterCountMessage, laterMessage } from "../later-messages.js";
import { Dialog } from "../overlays/dialog.js";
import {
  capped,
  categoryDetail,
  categoryName,
  itemCount,
  itemsOf,
  itemText,
  rowWarning,
  SANITISE_PRESETS,
  SANITISE_ROWS,
  type SanitiseCategoryName,
  type SanitisePreset,
  type SanitiseReportData,
  totalFound,
} from "./sanitise.js";
import { removeCount, type SanitiseState } from "./sanitise-flow.js";

/** Props of `SanitiseDialog`. */
export interface SanitiseDialogProps {
  /** The flow's state. */
  readonly state: SanitiseState;
  /** The file's name, for the summary. */
  readonly fileName: string;
  /** A preset was chosen. */
  readonly onPreset: (preset: SanitisePreset) => void;
  /** A category was ticked (`on`) or unticked. */
  readonly onTick: (category: SanitiseCategoryName, on: boolean) => void;
  /** The confirm button: remove what is ticked. */
  readonly onRemove: () => void;
  /** Cancel, Close, Escape or the scrim. */
  readonly onClose: () => void;
}

/** A list of item lines, the first few hundred, with how many more. */
function ItemList(props: {
  readonly id: string;
  readonly name: string;
  readonly lines: readonly string[];
  readonly hidden: boolean;
}): ReactNode {
  const { shown, more } = capped(props.lines);
  return (
    <ul id={props.id} className="paper-sanitise-items" aria-label={props.name} hidden={props.hidden}>
      {shown.map((line, i) => (
        // Items have no id of their own; their order is the report's and never changes.
        // biome-ignore lint/suspicious/noArrayIndexKey: the list is fixed while it shows
        <li key={i}>{line}</li>
      ))}
      {more === 0 ? null : <li>{laterMessage("sanitise.more", { count: more })}</li>}
    </ul>
  );
}

/** What a row says under its name: why it can't be ticked, or what it found. */
function rowDetail(
  category: SanitiseCategoryName,
  found: SanitiseReportData,
  kept: boolean,
  why: string | undefined,
): string {
  if (why !== undefined) return laterMessage("sanitise.unavailable", { reason: why });
  const detail = categoryDetail(found, category);
  return kept ? laterMessage("sanitise.keptInPreset", { detail }) : detail;
}

/** One category's row: its checkbox with what it found, its count, and the list of its items. */
function Row(props: {
  readonly category: SanitiseCategoryName;
  /** What the category holds: Earlier versions' from the preview of the ticks, the rest from the first. */
  readonly found: SanitiseReportData;
  readonly selected: boolean;
  readonly keptByPreset: boolean;
  /** Why the category can't be removed, when its preview failed. */
  readonly unavailable: string | undefined;
  readonly onTick: (on: boolean) => void;
}): ReactNode {
  const { category, found, selected, unavailable } = props;
  const [open, setOpen] = useState(false);
  const id = useId();
  const items = unavailable === undefined ? itemsOf(found, category) : [];
  const name = categoryName(category);
  const warning = unavailable === undefined ? rowWarning(found, category) : undefined;
  const locked = category === "history";
  return (
    <li className="paper-sanitise-row">
      <div className="paper-sanitise-row-main">
        <div className="paper-sanitise-check">
          <Checkbox
            isSelected={(locked || selected) && unavailable === undefined}
            isDisabled={locked || unavailable !== undefined}
            onChange={props.onTick}
            aria-describedby={`${id}-detail ${id}-count${warning === undefined ? "" : ` ${id}-warning`}`}
          >
            <span className="paper-sanitise-name">{name}</span>
          </Checkbox>
          <span id={`${id}-detail`} className="paper-sanitise-detail">
            {rowDetail(category, found, props.keptByPreset, unavailable)}
          </span>
          {warning === undefined ? null : (
            <span id={`${id}-warning`} className="paper-sanitise-warning">
              {warning}
            </span>
          )}
        </div>
        <span id={`${id}-count`} className="paper-sanitise-count">
          {unavailable === undefined ? itemCount(items.length) : ""}
        </span>
        {items.length === 0 ? (
          <span className="paper-sanitise-expand-space" />
        ) : (
          <IconButton
            icon={open ? "chevron-up" : "chevron-down"}
            label={laterMessage("sanitise.show", { name: name.toLowerCase() })}
            size={28}
            aria-expanded={open}
            aria-controls={`${id}-items`}
            onPress={() => setOpen(!open)}
          />
        )}
      </div>
      {items.length === 0 ? null : (
        <ItemList id={`${id}-items`} name={name} lines={items.map(itemText)} hidden={!open} />
      )}
    </li>
  );
}

/** The checklist while the file is read: skeleton rows. */
function Scanning(): ReactNode {
  return (
    <ul className="paper-sanitise-list" aria-hidden="true">
      {SANITISE_ROWS.map((category) => (
        <li key={category} className="paper-sanitise-row paper-sanitise-skeleton">
          <span />
        </li>
      ))}
    </ul>
  );
}

/** The confirm button's words: plain while the count is read or nothing is ticked, else the count or the signatures. */
function goLabel(count: number | undefined, signatures: number, busy: boolean): string {
  if (busy) return laterMessage("sanitise.go.busy");
  if (count === undefined || count === 0) return laterMessage("sanitise.go.plain");
  if (signatures > 0) return laterMessage("sanitise.go.signed");
  return laterCountMessage(count, { one: "sanitise.go.one", many: "sanitise.go" });
}

/** What the file holds: the preset, the checklist, the note, a signed file's notice and a failed removal's reason. */
function Found(props: {
  readonly preview: SanitiseReportData;
  readonly signatures: number;
  readonly unavailable: ReadonlyMap<SanitiseCategoryName, string>;
  readonly state: SanitiseState;
  readonly onPreset: (preset: SanitisePreset) => void;
  readonly onTick: (category: SanitiseCategoryName, on: boolean) => void;
}): ReactNode {
  const { preview, signatures, onPreset, onTick } = props;
  const { selection, preset, error, chosen } = props.state;
  return (
    <>
      <Select
        label={laterMessage("sanitise.preset")}
        value={preset}
        onChange={onPreset}
        options={SANITISE_PRESETS.map((value) => ({ value, label: laterMessage(`sanitise.preset.${value}`) }))}
      />
      <fieldset className="paper-sanitise-fieldset">
        <legend className="paper-field-label">{laterMessage("sanitise.remove")}</legend>
        <ul className="paper-sanitise-list">
          {SANITISE_ROWS.map((category) => (
            <Row
              key={category}
              category={category}
              // What the rewrite drops depends on what else goes: the ticks' own preview says.
              found={category === "history" && chosen !== undefined ? chosen : preview}
              selected={selection.has(category)}
              keptByPreset={preset !== "custom" && !selection.has(category)}
              unavailable={props.unavailable.get(category)}
              onTick={(on) => onTick(category, on)}
            />
          ))}
        </ul>
      </fieldset>
      <p className="paper-sanitise-note">{laterMessage("sanitise.note")}</p>
      {signatures > 0 ? (
        <Notice
          tone="warning"
          title={laterCountMessage(signatures, { one: "sanitise.signed.title.one", many: "sanitise.signed.title" })}
        >
          {laterMessage("sanitise.signed")}
        </Notice>
      ) : null}
      {error === undefined ? null : (
        <div role="alert">
          <Notice tone="danger" title={laterMessage("sanitise.applyFailed", { reason: error })} />
        </div>
      )}
    </>
  );
}

/** The dialog's buttons: Close when nothing was found or the file couldn't be read, else Cancel and Remove. */
function Actions(props: {
  readonly state: SanitiseState;
  readonly closeOnly: boolean;
  readonly onRemove: () => void;
  readonly onClose: () => void;
}): ReactNode {
  const { state, closeOnly } = props;
  if (closeOnly) {
    return (
      <Button variant="primary" onPress={props.onClose}>
        {laterMessage("sanitise.close")}
      </Button>
    );
  }
  const count = state.dialog.phase === "ready" ? removeCount(state) : undefined;
  const signatures = state.dialog.phase === "ready" ? state.dialog.signatures : 0;
  return (
    <>
      <Button onPress={props.onClose}>{laterMessage("sanitise.cancel")}</Button>
      <Button variant="primary" isDisabled={count === undefined || count === 0 || state.busy} onPress={props.onRemove}>
        {goLabel(count, signatures, state.busy)}
      </Button>
    </>
  );
}

/** What the one status region says in each phase. */
function statusOf(state: SanitiseState, found: number): string {
  switch (state.dialog.phase) {
    case "scanning":
      return laterMessage("sanitise.scanning");
    case "failed":
      return laterMessage("sanitise.failed", { reason: state.dialog.reason });
    case "ready":
      return found === 0
        ? laterMessage("sanitise.nothing.title")
        : laterMessage("sanitise.status.found", { count: itemCount(found) });
    default:
      return "";
  }
}

/** The dialog. Each opening starts at the default preset. */
export function SanitiseDialog(props: SanitiseDialogProps): ReactNode {
  const { state, fileName, onClose } = props;
  const { dialog } = state;
  const ready = dialog.phase === "ready" ? dialog : undefined;
  // Earlier versions count from the preview of the ticks, as their row does.
  const found =
    ready === undefined
      ? 0
      : totalFound(ready.preview) - ready.preview.history.length + (state.chosen ?? ready.preview).history.length;
  const nothing = ready !== undefined && found === 0;
  const description =
    ready === undefined || nothing
      ? laterMessage("sanitise.summary.scanning")
      : laterMessage("sanitise.summary", { count: itemCount(found), file: fileName });
  return (
    <Dialog
      isOpen={dialog.phase !== "closed"}
      onOpenChange={(isOpen) => {
        if (!isOpen) onClose();
      }}
      title={laterMessage("sanitise.title")}
      description={description}
      closeLabel={laterMessage("sanitise.close")}
      size="form"
      actions={
        <Actions
          state={state}
          closeOnly={nothing || dialog.phase === "failed"}
          onRemove={props.onRemove}
          onClose={onClose}
        />
      }
    >
      {/* One region for the dialog's life, so each phase's words are announced. */}
      <p
        role="status"
        className={ready === undefined ? "paper-sanitise-status" : "paper-visually-hidden"}
        data-failed={dialog.phase === "failed" || undefined}
      >
        {statusOf(state, found)}
      </p>
      {dialog.phase === "scanning" ? <Scanning /> : null}
      {nothing ? (
        <EmptyState title={laterMessage("sanitise.nothing.title")} headingLevel={3}>
          {laterMessage("sanitise.nothing")}
        </EmptyState>
      ) : null}
      {ready === undefined || nothing ? null : (
        <Found
          preview={ready.preview}
          signatures={ready.signatures}
          unavailable={ready.unavailable}
          state={state}
          onPreset={props.onPreset}
          onTick={props.onTick}
        />
      )}
    </Dialog>
  );
}
