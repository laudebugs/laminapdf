// Comment mode as the web app mounts it: the shared mode (@laminapdf/comment) over the web's
// engine, save flow, tool registry, fonts and redact mode.

import type { Box } from "@laminapdf/comment/marks";
import type { CommentModeProps } from "@laminapdf/comment/mode";
import { CommentMode as SharedCommentMode } from "@laminapdf/comment/mode";
import type { ReactNode } from "react";
import { useCallback } from "react";
import { toolsOf } from "../edit-tools.tsx";
import { markCovered } from "../redact/mode.tsx";
import type { SaveFlow } from "../save-flow.ts";
import type { Engine } from "../session.ts";
import { openSummaryTab, webFonts } from "./host.ts";

export { CommentInspector, CommentPanel, commentActions } from "@laminapdf/comment/mode";

/** The Comment mode, registered while a document is open. */
export function CommentMode(
  props: Omit<CommentModeProps, "engine" | "flow" | "tools" | "fonts" | "openTab" | "redact"> & {
    readonly engine: Engine;
    readonly flow: SaveFlow;
  },
): ReactNode {
  const { viewer, modes } = props;
  const redact = useCallback((page: number, box: Box) => markCovered(viewer, modes, page, box), [viewer, modes]);
  return (
    <SharedCommentMode
      {...props}
      tools={toolsOf(viewer.edits)}
      fonts={webFonts}
      openTab={openSummaryTab}
      redact={redact}
    />
  );
}
