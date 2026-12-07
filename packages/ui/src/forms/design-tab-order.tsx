// Form design's tab order view (Paper P06): the rail's order select and ordered list of a page's
// tab stops, and the inspector's label tools (the warning, the label, Use nearby text, what a
// screen reader will say, the stop's number, tagging and Next field without a label). Badges on the
// page are decoration; the list conveys the order, with `aria-current` on the selected stop.

import { Icon } from "@laminapdf/icons/react";
import type { KeyboardEvent, ReactNode } from "react";
import { Button, IconButton } from "../components/button.js";
import { Checkbox } from "../components/choice.js";
import { Select } from "../components/field.js";
import { Notice } from "../components/notice.js";
import { NumberField } from "../content/inspector.js";
import { laterMessage } from "../later-messages.js";
import { CommittedText } from "./committed-text.js";

/** The orders a page can ask for: `custom` is the one a person makes by moving stops. */
export type DesignTabOrder = "rows" | "columns" | "structure" | "custom";

/** One tab stop, as the list shows it. */
export interface DesignTabStop {
  readonly widget: string;
  readonly field: string;
  readonly name: string;
  /** `/TU`; empty when it has none. */
  readonly label: string;
}

/** Props of `DesignTabOrderPanel`. */
export interface DesignTabOrderPanelProps {
  /** 0-based page whose stops these are. */
  readonly page: number;
  /** The page's label as the reader shows it ("iii", "4"). */
  readonly pageName: string;
  readonly order: DesignTabOrder;
  readonly stops: readonly DesignTabStop[];
  /** The selected stop's widget. */
  readonly selected?: string | undefined;
  /** Why Document structure can't be chosen (an untagged file); undefined when it can. */
  readonly structureOff?: string | undefined;
  /** Why only Document structure can be chosen (a file that claims PDF/UA); undefined otherwise. */
  readonly structureOnly?: string | undefined;
  /** Gives the page a named order: rows, columns or the document structure. */
  readonly onOrder: (order: Exclude<DesignTabOrder, "custom">) => void;
  /** Moves a stop one place up (-1) or down (1). */
  readonly onMove: (widget: string, by: -1 | 1) => void;
  /** Selects a stop from the list. */
  readonly onSelect: (widget: string) => void;
}

const ORDERS: readonly DesignTabOrder[] = ["rows", "columns", "structure", "custom"];

/** What the list says of `stop`: its label, else its name and that it has none. */
export function stopName(stop: DesignTabStop): string {
  return stop.label === "" ? laterMessage("form.tabs.noLabelName", { name: stop.name }) : stop.label;
}

/** The order select, its explanation and the page's stops in order. */
export function DesignTabOrderPanel(props: DesignTabOrderPanelProps): ReactNode {
  const { stops, selected } = props;
  const at = stops.findIndex((s) => s.widget === selected);
  // ⌥↑ / ⌥↓ (Alt ↑ / Alt ↓) move the selected stop while the list has the focus.
  const onKey = (event: KeyboardEvent) => {
    if (!event.altKey || selected === undefined || props.structureOnly !== undefined) return;
    const by = event.key === "ArrowUp" ? -1 : event.key === "ArrowDown" ? 1 : 0;
    if (by === 0 || at + by < 0 || at + by >= stops.length) return;
    event.preventDefault();
    props.onMove(selected, by);
  };
  return (
    <div className="paper-design-tabs">
      <Select
        label={laterMessage("form.tabs.order", { page: props.pageName })}
        value={props.order}
        description={laterMessage(`form.tabs.order.${props.order}.help`)}
        options={ORDERS.map((o) => ({
          value: o,
          label: laterMessage(`form.tabs.order.${o}`),
          // Custom is what moving a stop makes, not a choice.
          isDisabled:
            o === "custom" ||
            (o === "structure" ? props.structureOff !== undefined : props.structureOnly !== undefined),
        }))}
        onChange={(order) => {
          if (order !== "custom") props.onOrder(order);
        }}
      />
      {props.structureOff === undefined ? null : <p className="paper-field-help">{props.structureOff}</p>}
      <p className="paper-field-help">{props.structureOnly ?? laterMessage("form.tabs.pick")}</p>
      <ol className="paper-design-stops" aria-label={laterMessage("form.tabs.stops")} onKeyDown={onKey}>
        {stops.map((stop, n) => {
          const current = stop.widget === selected;
          const name = stopName(stop);
          return (
            <li key={stop.widget} className="paper-design-stop" data-widget={stop.widget}>
              <button
                type="button"
                className="paper-design-stop-row"
                aria-current={current ? "true" : undefined}
                onClick={() => props.onSelect(stop.widget)}
              >
                <span className="paper-design-stop-number" aria-hidden="true">
                  {n + 1}
                </span>
                <span className="paper-design-stop-name">{name}</span>
                {stop.label === "" ? <Icon name="warning" /> : null}
              </button>
              {current && props.structureOnly === undefined ? (
                <>
                  <IconButton
                    label={laterMessage("form.tabs.up", { name })}
                    icon="chevron-up"
                    size={28}
                    isDisabled={n === 0}
                    onPress={() => props.onMove(stop.widget, -1)}
                  />
                  <IconButton
                    label={laterMessage("form.tabs.down", { name })}
                    icon="chevron-down"
                    size={28}
                    isDisabled={n === stops.length - 1}
                    onPress={() => props.onMove(stop.widget, 1)}
                  />
                </>
              ) : null}
            </li>
          );
        })}
      </ol>
    </div>
  );
}

/** Props of `DesignLabelTools`. */
export interface DesignLabelToolsProps {
  /** `/TU`; empty when it has none. */
  readonly label: string;
  /** What a screen reader says of the field after its label: "check box, not checked". */
  readonly spoken: string;
  /** The text nearest the field on the page; undefined when there is none. */
  readonly nearby?: string | undefined;
  /** 1-based place of the field's first widget among its page's stops. */
  readonly stop: number;
  readonly stops: number;
  /** The order follows the document structure (a PDF/UA file), so the stop can't move. */
  readonly structureOnly?: boolean | undefined;
  /** Whether the file is tagged. */
  readonly tagged: boolean;
  /** New fields get a `Form` element in a tagged file. */
  readonly tagNew: boolean;
  /** How many fields have no label, this one included. */
  readonly unlabelled: number;
  /** Sets the label (`/TU`); empty takes it away. */
  readonly onLabel: (label: string) => void;
  /** Puts the field's first widget at this place (1-based) in its page's order. */
  readonly onStop: (stop: number) => void;
  /** Turns tagging of the fields drawn next on or off. */
  readonly onTagNew: (on: boolean) => void;
  /** Goes to the next field without a label. */
  readonly onNextUnlabelled: () => void;
}

/** The label tools the inspector shows in tab order mode. */
export function DesignLabelTools(props: DesignLabelToolsProps): ReactNode {
  const said = props.label === "" ? props.spoken : `${props.label}, ${props.spoken}`;
  return (
    <div className="paper-design-labels">
      {props.label === "" ? (
        <Notice tone="warning" title={laterMessage("form.tabs.noLabel", { spoken: props.spoken })} />
      ) : null}
      <div data-design-field="label">
        <CommittedText
          label={laterMessage("form.design.label")}
          value={props.label}
          description={laterMessage("form.design.labelHelp")}
          onCommit={props.onLabel}
        />
      </div>
      {props.nearby === undefined ? null : (
        <div className="paper-design-nearby">
          <Button size={26} onPress={() => props.onLabel(props.nearby ?? "")}>
            {laterMessage("form.tabs.useNearby")}
          </Button>
          <span className="paper-field-help">{laterMessage("form.tabs.nearby", { text: props.nearby })}</span>
        </div>
      )}
      <p className="paper-design-said" role="status">
        {laterMessage("form.tabs.said", { said })}
      </p>
      <div data-design-field="stop">
        <NumberField
          label={laterMessage("form.tabs.stop", { count: props.stops })}
          value={props.stop}
          min={1}
          max={props.stops}
          disabled={props.stops < 2 || props.structureOnly === true}
          onCommit={(n) => props.onStop(Math.min(props.stops, Math.max(1, Math.round(n))))}
        />
      </div>
      {props.tagged ? (
        <Checkbox isSelected={props.tagNew} onChange={props.onTagNew}>
          {laterMessage("form.tabs.tagNew")}
        </Checkbox>
      ) : (
        <p className="paper-field-help">{laterMessage("form.tabs.untagged")}</p>
      )}
      {props.unlabelled > 0 ? (
        <Button size={26} onPress={props.onNextUnlabelled}>
          {laterMessage("form.tabs.nextUnlabelled")}
        </Button>
      ) : null}
    </div>
  );
}
