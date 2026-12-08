// Redact mode's toolbar (Paper G08), in Edit's place while the mode is on: "Redact", Mark text and
// Mark area, then Preview result, the count of marks ("3 marks · nothing removed yet") and Done.
// Each control is its command's view, so it is disabled, with the reason, when the command can't
// run. A marking tool pressed again goes back to selecting marks. The hint under it says what the
// tool on does, for a polite live region.

import type { ReactNode } from "react";
import { Toolbar } from "react-aria-components";
import { useCommand } from "../commands/react.js";
import type { CommandId } from "../commands/types.js";
import { Button } from "../components/button.js";
import { ToolToggle } from "../components/toggle.js";
import { laterCountMessage, laterMessage } from "../later-messages.js";
import type { RedactTool } from "./commands.js";

/** Props of `RedactToolbar`. */
export interface RedactToolbarProps {
  /** The tool on. */
  readonly tool: RedactTool;
  /** Whether Preview result is on. */
  readonly preview: boolean;
  /** How many marks the document has. */
  readonly count: number;
  /** What the tool on does, or what the preview shows. */
  readonly hint: string;
}

/** A toggle bound to command `id`: disabled with the command's reason. */
function CommandToggle(props: {
  readonly id: CommandId;
  readonly icon: "mark-text" | "mark-area" | "eye";
  readonly on: boolean;
  readonly tool?: string;
  readonly children: string;
}): ReactNode {
  const view = useCommand(props.id);
  if (view.availability.state === "hidden") return null;
  const reason = view.availability.state === "disabled" ? view.availability.reason : undefined;
  return (
    <ToolToggle
      icon={props.icon}
      isSelected={props.on}
      isDisabled={reason !== undefined}
      {...(props.tool === undefined ? {} : { "data-tool": props.tool })}
      {...(reason === undefined ? {} : { "aria-description": reason })}
      onChange={() => view.run()}
    >
      {props.children}
    </ToolToggle>
  );
}

/** Redact mode's toolbar. */
export function RedactToolbar({ tool, preview, count, hint }: RedactToolbarProps): ReactNode {
  const done = useCommand("redact.done");
  return (
    <Toolbar className="paper-form-toolbar paper-redact-toolbar" aria-label={laterMessage("redact.toolbar")}>
      <span className="paper-design-title">{laterMessage("redact.title")}</span>
      <CommandToggle id="redact.mark-text" icon="mark-text" on={tool === "text"} tool="text">
        {laterMessage("redact.tool.text")}
      </CommandToggle>
      <CommandToggle id="redact.mark-area" icon="mark-area" on={tool === "area"} tool="area">
        {laterMessage("redact.tool.area")}
      </CommandToggle>
      <span className="paper-form-toolbar-sep" aria-hidden="true" />
      <CommandToggle id="redact.preview" icon="eye" on={preview}>
        {laterMessage("redact.preview")}
      </CommandToggle>
      <span className="paper-design-count">
        {laterCountMessage(count, { one: "redact.count.one", many: "redact.count.many" })}
      </span>
      <Button
        size={30}
        variant="primary"
        isDisabled={done.availability.state !== "available"}
        onPress={() => done.run()}
      >
        {laterMessage("redact.done")}
      </Button>
      <span className="paper-content-hint" role="status" title={hint}>
        {hint}
      </span>
    </Toolbar>
  );
}
