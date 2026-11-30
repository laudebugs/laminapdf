// Form design's toolbar (Paper P05), under the top bar while the mode is on: "Form design", Select
// and the eight field tools, then Snap to grid, the field count and Done. Each control is its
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
}

/** One tool's toggle, bound to its command: disabled with the command's reason. */
function ToolButton({ tool, on }: { tool: DesignTool; on: boolean }): ReactNode {
  const item = DESIGN_TOOL_ITEMS[tool];
  const view = useCommand(item.command);
  const reason = view.availability.state === "disabled" ? view.availability.reason : undefined;
  const date = tool === "date";
  return (
    <ToolToggle
      icon={item.icon}
      isSelected={on}
      isDisabled={view.availability.state !== "available" || date}
      data-tool={tool}
      {...(date ? { "aria-description": laterMessage("form.design.dateLater") } : {})}
      {...(reason === undefined || date ? {} : { "aria-description": reason })}
      onChange={() => view.run()}
    >
      {laterMessage(`form.design.tool.${tool}`)}
    </ToolToggle>
  );
}

/** Form design's toolbar. */
export function FormDesignToolbar({ tool, snap, count, hint }: FormDesignToolbarProps): ReactNode {
  const select = useCommand("form-design.select");
  const toggle = useCommand("form-design.toggle-snap");
  const done = useCommand("form-design.close-tool");
  return (
    <Toolbar className="paper-form-toolbar paper-design-toolbar" aria-label={laterMessage("form.design.toolbar")}>
      <span className="paper-design-title">{laterMessage("form.design.title")}</span>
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
      <span className="paper-form-toolbar-sep" aria-hidden="true" />
      <ToolToggle
        icon="snap-to-grid"
        isSelected={snap}
        isDisabled={toggle.availability.state !== "available"}
        onChange={() => toggle.run()}
      >
        {laterMessage("form.design.snap")}
      </ToolToggle>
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
      <span className="paper-content-hint" role="status">
        {hint}
      </span>
    </Toolbar>
  );
}
