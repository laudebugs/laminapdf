// Form design's toolbar (Paper P05, P06, P07), under the top bar while the mode is on: "Form design",
// Select and the eight field tools (a note while Tab order is on or suggestions are reviewed), then
// Tab order, Detect fields, Snap to grid, the fields without a label (in tab order mode), Accept
// all and Reject all on this page with the page's tally (while suggestions are reviewed), the field
// count and Done. Each control is its
// command's view, so it is disabled, with the reason, when the command can't run. The hint under
// it names the keys, and what the tool in hand does.

import type { ReactNode } from "react";
import { Toolbar } from "react-aria-components";
import { useCommand } from "../commands/react.js";
import { Button } from "../components/button.js";
import { ToolToggle } from "../components/toggle.js";
import { laterCountMessage, laterMessage } from "../later-messages.js";
import { DESIGN_TOOL_ITEMS, DESIGN_TOOLS, type DesignTool } from "./design-commands.js";

/** Props of `FormDesignToolbar`. */
export interface FormDesignToolbarProps {
  /** The field tool in hand; undefined when Select is. */
  readonly tool: DesignTool | undefined;
  /** Snap to grid is on. */
  readonly snap: boolean;
  /** How many fields the form has. */
  readonly count: number;
  /** The keys, or what the tool in hand does, for a polite live region. */
  readonly hint: string;
  /** Tab order mode is on: the field tools pause. */
  readonly tabOrder?: boolean;
  /** How many fields have no accessible label. */
  readonly unlabelled?: number;
  /**
   * Suggestions are being reviewed: the field tools pause, and the page's tally shows ("Page 1: 12
   * suggestions · 4 accepted · 1 rejected").
   */
  readonly review?: { readonly tally: string };
}

/** One tool's toggle, bound to its command: disabled with the command's reason. */
function ToolButton({ tool, on }: { tool: DesignTool; on: boolean }): ReactNode {
  const item = DESIGN_TOOL_ITEMS[tool];
  const view = useCommand(item.command);
  const reason = view.availability.state === "disabled" ? view.availability.reason : undefined;
  return (
    <ToolToggle
      icon={item.icon}
      isSelected={on}
      isDisabled={view.availability.state !== "available"}
      data-tool={tool}
      {...(reason === undefined ? {} : { "aria-description": reason })}
      onChange={() => view.run()}
    >
      {laterMessage(`form.design.tool.${tool}`)}
    </ToolToggle>
  );
}

/** Form design's toolbar. */
export function FormDesignToolbar({
  tool,
  snap,
  count,
  hint,
  tabOrder = false,
  unlabelled = 0,
  review,
}: FormDesignToolbarProps): ReactNode {
  const select = useCommand("form-design.select");
  const tabs = useCommand("form-design.toggle-tab-order");
  const detect = useCommand("form-design.detect-fields");
  const acceptPage = useCommand("form-design.accept-page-suggestions");
  const rejectPage = useCommand("form-design.reject-page-suggestions");
  const next = useCommand("form-design.focus-next-unlabelled-field");
  const toggle = useCommand("form-design.toggle-snap");
  const done = useCommand("form-design.close-tool");
  return (
    <Toolbar className="paper-form-toolbar paper-design-toolbar" aria-label={laterMessage("form.design.toolbar")}>
      <span className="paper-design-title">{laterMessage("form.design.title")}</span>
      {tabOrder || review !== undefined ? (
        <span className="paper-design-paused">
          {laterMessage(review === undefined ? "form.tabs.paused" : "form.suggest.paused")}
        </span>
      ) : (
        <>
          <ToolToggle
            icon="select"
            isSelected={tool === undefined}
            isDisabled={select.availability.state !== "available"}
            data-tool="select"
            onChange={() => select.run()}
          >
            {laterMessage("form.design.tool.select")}
          </ToolToggle>
          {DESIGN_TOOLS.map((id) => (
            <ToolButton key={id} tool={id} on={tool === id} />
          ))}
        </>
      )}
      <span className="paper-form-toolbar-sep" aria-hidden="true" />
      <ToolToggle
        icon="tab-order"
        isSelected={tabOrder}
        isDisabled={tabs.availability.state !== "available"}
        onChange={() => tabs.run()}
      >
        {laterMessage("form.tabs.toggle")}
      </ToolToggle>
      <ToolToggle
        icon="detect-fields"
        isSelected={review !== undefined}
        isDisabled={detect.availability.state !== "available"}
        onChange={() => detect.run()}
      >
        {laterMessage("form.suggest.detect")}
      </ToolToggle>
      <ToolToggle
        icon="snap-to-grid"
        isSelected={snap}
        isDisabled={toggle.availability.state !== "available"}
        onChange={() => toggle.run()}
      >
        {laterMessage("form.design.snap")}
      </ToolToggle>
      {tabOrder && unlabelled > 0 ? (
        // Only in tab order mode, where the paused tools leave room: the palette has the command too.
        <Button
          size={30}
          icon="warning"
          isDisabled={next.availability.state !== "available"}
          onPress={() => next.run()}
        >
          {laterCountMessage(unlabelled, { one: "form.tabs.unlabelled.one", many: "form.tabs.unlabelled.many" })}
        </Button>
      ) : null}
      {review === undefined ? null : (
        <>
          <span className="paper-form-toolbar-sep" aria-hidden="true" />
          <Button
            size={30}
            icon="check"
            isDisabled={acceptPage.availability.state !== "available"}
            onPress={() => acceptPage.run()}
          >
            {laterMessage("form.suggest.acceptPage")}
          </Button>
          <Button size={30} isDisabled={rejectPage.availability.state !== "available"} onPress={() => rejectPage.run()}>
            {laterMessage("form.suggest.rejectPage")}
          </Button>
          <span className="paper-design-count">{review.tally}</span>
        </>
      )}
      <span className="paper-design-count">
        {laterCountMessage(count, { one: "form.design.count.one", many: "form.design.count.many" })}
      </span>
      <Button
        size={30}
        variant="primary"
        isDisabled={done.availability.state !== "available"}
        onPress={() => done.run()}
      >
        {laterMessage("form.design.done")}
      </Button>
      <span className="paper-content-hint" role="status" title={hint}>
        {hint}
      </span>
    </Toolbar>
  );
}
