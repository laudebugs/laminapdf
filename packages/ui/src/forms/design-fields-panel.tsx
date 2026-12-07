// The Fields rail tab's design view (Paper P05): one row per field, its name in mono with its type
// ("Text", "Radio group"), a listbox synced with the page. Choosing a row selects the field on the
// page and the page's selection shows here; arrow keys move through it, and Shift or Ctrl adds. A
// form without fields offers Detect fields (P07).

import { type KeyboardEvent, type ReactNode, useRef } from "react";
import { Button } from "../components/button.js";
import { keyTarget } from "../components/list-keys.js";
import { laterMessage } from "../later-messages.js";
import type { DesignKind } from "./design-inspector.js";

/** One row of the design view. */
export interface DesignRow {
  /** The field's ID. */
  readonly field: string;
  /** The widget that selecting the row selects: the field's first. */
  readonly widget: string;
  /** The 0-based page of that widget. */
  readonly page: number;
  /** The field's name, drawn in mono. */
  readonly name: string;
  readonly kind: DesignKind;
  /** A signature locks the field. */
  readonly locked: boolean;
}

/** Props of `DesignFieldsPanel`. */
export interface DesignFieldsPanelProps {
  readonly rows: readonly DesignRow[];
  /** The IDs of the fields selected. */
  readonly selected: ReadonlySet<string>;
  /** Page `index`'s name as the page indicator shows it. */
  readonly pageName: (index: number) => string;
  /** A row was chosen; `add` when Shift or Ctrl was held. */
  readonly onSelect: (row: DesignRow, add: boolean) => void;
  /**
   * Detect fields, offered when the form has no fields (P07); no button without it.
   *
   * @since 0.10.0
   */
  readonly onDetect?: () => void;
}

/** The Fields tab while Form design is the mode. */
export function DesignFieldsPanel({
  rows,
  selected,
  pageName,
  onSelect,
  onDetect,
}: DesignFieldsPanelProps): ReactNode {
  const list = useRef<HTMLDivElement>(null);
  const first = rows.findIndex((r) => selected.has(r.field));
  const index = Math.max(0, first);
  if (rows.length === 0) {
    return (
      <div className="paper-form-fields-empty">
        <p className="paper-form-fields-empty-title">{laterMessage("form.design.fields.empty")}</p>
        <p>{laterMessage("form.design.fields.help")}</p>
        {onDetect === undefined ? null : (
          <Button size={30} icon="detect-fields" onPress={onDetect}>
            {laterMessage("form.suggest.detect")}
          </Button>
        )}
      </div>
    );
  }
  const move = (event: KeyboardEvent) => {
    const to = keyTarget(event.key, index, rows.length);
    const row = to === undefined ? undefined : rows[to];
    if (row === undefined) return;
    event.preventDefault();
    onSelect(row, event.shiftKey);
    list.current?.querySelector<HTMLElement>(`[data-field="${CSS.escape(row.field)}"]`)?.focus();
  };
  return (
    <div
      ref={list}
      className="paper-design-rows"
      role="listbox"
      aria-multiselectable="true"
      aria-label={laterMessage("form.fields")}
    >
      {rows.map((row, i) => (
        <div
          key={`${row.field}-${row.widget}`}
          data-field={row.field}
          role="option"
          aria-selected={selected.has(row.field)}
          tabIndex={i === index ? 0 : -1}
          className="paper-design-row"
          title={laterMessage("form.design.fields.page", { page: pageName(row.page) })}
          onClick={(event) => onSelect(row, event.shiftKey || event.ctrlKey || event.metaKey)}
          onKeyDown={move}
        >
          <span className="paper-design-row-name">{row.name}</span>
          <span className="paper-design-row-type">{laterMessage(`form.design.type.${row.kind}`)}</span>
        </div>
      ))}
    </div>
  );
}
