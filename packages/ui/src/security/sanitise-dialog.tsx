// The Sanitise dialog (Paper G07): what the file holds, category by category, before anything goes.
// A summary with the total found, the Preset select, the checklist (a fieldset) with what each
// category holds in plain words, its count and a button that lists its items, "Earlier versions"
// always ticked, and the button whose count follows the ticks. Scanning shows skeleton rows,
// nothing found an empty state, a signed file the signatures the rewrite removes. A pure view over
// `SanitiseFlow`'s state; on a phone, Dialog makes it a sheet at the large detent.

import { type ReactNode, useId, useState } from "react";
import { Button, IconButton } from "../components/button.js";
import { Checkbox } from "../components/choice.js";
import { EmptyState } from "../components/empty-state.js";
import { Select } from "../components/field.js";
import { Notice } from "../components/notice.js";
import { laterCountMessage, laterMessage } from "../later-messages.js";
import { Dialog } from "../overlays/dialog.js";
import {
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
  selectedCount,
  totalFound,
} from "./sanitise.js";
import type { SanitiseState } from "./sanitise-flow.js";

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

/** One category's row: its checkbox with what it found, its count, and the list of its items. */
function Row(props: {
  readonly category: SanitiseCategoryName;
  readonly preview: SanitiseReportData;
  readonly selected: boolean;
  readonly keptByPreset: boolean;
  readonly onTick: (on: boolean) => void;
}): ReactNode {
  const { category, preview, selected } = props;
  const [open, setOpen] = useState(false);
  const id = useId();
  const items = itemsOf(preview, category);
  const name = categoryName(category);
  const detail = categoryDetail(preview, category);
  const warning = rowWarning(preview, category);
  const locked = category === "history";
  return (
    <li className="paper-sanitise-row">
      <div className="paper-sanitise-row-main">
        <div className="paper-sanitise-check">
          <Checkbox
            isSelected={locked || selected}
            isDisabled={locked}
            onChange={props.onTick}
            aria-describedby={`${id}-detail ${id}-count${warning === undefined ? "" : ` ${id}-warning`}`}
          >
            <span className="paper-sanitise-name">{name}</span>
          </Checkbox>
          <span id={`${id}-detail`} className="paper-sanitise-detail">
            {props.keptByPreset ? laterMessage("sanitise.keptInPreset", { detail }) : detail}
          </span>
          {warning === undefined ? null : (
            <span id={`${id}-warning`} className="paper-sanitise-warning">
              {warning}
            </span>
          )}
        </div>
        <span id={`${id}-count`} className="paper-sanitise-count">
          {itemCount(items.length)}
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
      {open ? (
        <ul id={`${id}-items`} className="paper-sanitise-items" aria-label={name}>
          {items.map((item, i) => (
            // Items have no id of their own; their order is the report's and never changes.
            // biome-ignore lint/suspicious/noArrayIndexKey: the list is fixed while it shows
            <li key={i}>{itemText(item)}</li>
          ))}
        </ul>
      ) : null}
    </li>
  );
}

/** The checklist while the file is read: skeleton rows under "Looking through the file…". */
function Scanning(): ReactNode {
  return (
    <div className="paper-sanitise-scanning">
      <p role="status" className="paper-sanitise-status">
        {laterMessage("sanitise.scanning")}
      </p>
      <ul className="paper-sanitise-list" aria-hidden="true">
        {SANITISE_ROWS.map((category) => (
          <li key={category} className="paper-sanitise-row paper-sanitise-skeleton">
            <span />
          </li>
        ))}
      </ul>
    </div>
  );
}

/** The confirm button's words: the count it removes, or that it removes signatures too. */
function goLabel(count: number, signatures: number, busy: boolean): string {
  if (busy) return laterMessage("sanitise.go.busy");
  if (signatures > 0) return laterMessage("sanitise.go.signed");
  return laterCountMessage(count, { one: "sanitise.go.one", many: "sanitise.go" });
}

/** What the file holds: the preset, the checklist, the note, a signed file's notice and a failed removal's reason. */
function Found(props: {
  readonly preview: SanitiseReportData;
  readonly signatures: number;
  readonly state: SanitiseState;
  readonly onPreset: (preset: SanitisePreset) => void;
  readonly onTick: (category: SanitiseCategoryName, on: boolean) => void;
}): ReactNode {
  const { preview, signatures, onPreset, onTick } = props;
  const { selection, preset, error } = props.state;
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
              preview={preview}
              selected={selection.has(category)}
              keptByPreset={preset !== "custom" && !selection.has(category)}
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

/** The dialog's buttons: Close when nothing was found, else Cancel and the count it removes. */
function Actions(props: {
  readonly nothing: boolean;
  readonly count: number | undefined;
  readonly signatures: number;
  readonly busy: boolean;
  readonly onRemove: () => void;
  readonly onClose: () => void;
}): ReactNode {
  const { nothing, count, busy } = props;
  if (nothing) {
    return (
      <Button variant="primary" onPress={props.onClose}>
        {laterMessage("sanitise.close")}
      </Button>
    );
  }
  return (
    <>
      <Button onPress={props.onClose}>{laterMessage("sanitise.cancel")}</Button>
      <Button variant="primary" isDisabled={count === undefined || count === 0 || busy} onPress={props.onRemove}>
        {goLabel(count ?? 0, props.signatures, busy)}
      </Button>
    </>
  );
}

/** The dialog. Each opening starts at the default preset. */
export function SanitiseDialog(props: SanitiseDialogProps): ReactNode {
  const { state, fileName, onClose } = props;
  const { dialog } = state;
  const ready = dialog.phase === "ready" ? dialog : undefined;
  const found = ready === undefined ? 0 : totalFound(ready.preview);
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
          nothing={nothing}
          count={ready === undefined ? undefined : selectedCount(ready.preview, state.selection)}
          signatures={ready?.signatures ?? 0}
          busy={state.busy}
          onRemove={props.onRemove}
          onClose={onClose}
        />
      }
    >
      {dialog.phase === "scanning" ? <Scanning /> : null}
      {dialog.phase === "failed" ? (
        <Notice tone="danger" title={laterMessage("sanitise.failed", { reason: dialog.reason })} />
      ) : null}
      {nothing ? (
        <EmptyState title={laterMessage("sanitise.nothing.title")} headingLevel={3}>
          {laterMessage("sanitise.nothing")}
        </EmptyState>
      ) : null}
      {ready === undefined || nothing ? null : (
        <Found
          preview={ready.preview}
          signatures={ready.signatures}
          state={state}
          onPreset={props.onPreset}
          onTick={props.onTick}
        />
      )}
    </Dialog>
  );
}
