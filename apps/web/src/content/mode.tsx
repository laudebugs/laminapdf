// Edit mode as the web app mounts it: the shared mode (@laminapdf/content) over the web's engine,
// save flow and tool registry, with the styles of its marks over the page.

import "@laminapdf/content/layer.css";
import type { ContentModeProps } from "@laminapdf/content/mode";
import { ContentMode as SharedContentMode } from "@laminapdf/content/mode";

export { ContentInspectorView, contentActions } from "@laminapdf/content/mode";

import type { ReactNode } from "react";
import { toolsOf } from "../edit-tools.tsx";
import type { SaveFlow } from "../save-flow.ts";
import type { Engine } from "../session.ts";

/** Edit mode, registered while a document is open. */
export function ContentMode(
  props: Omit<ContentModeProps, "engine" | "flow" | "tools"> & { readonly engine: Engine; readonly flow: SaveFlow },
): ReactNode {
  return <SharedContentMode {...props} tools={toolsOf(props.viewer.edits)} />;
}
