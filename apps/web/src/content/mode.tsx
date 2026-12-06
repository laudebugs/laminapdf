// Edit mode as the web app mounts it: the shared mode (@laminapdf/content) over the web's engine,
// save flow and tool registry, with the styles of its marks over the page.

import "@laminapdf/content/layer.css";
import type { ContentEngine } from "@laminapdf/content/host";
import type { ContentModeProps } from "@laminapdf/content/mode";
import { ContentMode as SharedContentMode } from "@laminapdf/content/mode";
import { type ReactNode, useMemo } from "react";
import { toolsOf } from "../edit-tools.tsx";
import type { SaveFlow } from "../save-flow.ts";
import type { Engine } from "../session.ts";

export { ContentInspectorView, contentActions } from "@laminapdf/content/mode";

/** The web engine as Edit mode reads it: the document's calls, and the worker's for its claims and the text copy. */
function contentEngine(engine: Engine): ContentEngine {
  return {
    getState: () => engine.getState(),
    addBlob: (bytes) => engine.addBlob(bytes),
    addedObjects: (index) => engine.addedObjects(index),
    contentObjects: (index) => engine.contentObjects(index),
    pathDetails: (index, object) => engine.pathDetails(index, object),
    textRuns: (index) => engine.textRuns(index),
    planEditText: (index, run, text, fonts) => engine.planEditText(index, run, text, fonts),
    pageMarks: () => engine.pageMarks(),
    wouldViolate: (ops) => engine.wouldViolate(ops),
    conformance: async () => (await engine.view()).client.metadata(),
    editInTextCopy: async () => (await engine.view()).client.editInTextCopy({ text: true }),
    thumbnail: (index, scale, signal) => engine.thumbnail(index, scale, signal),
  };
}

/** Edit mode, registered while a document is open. */
export function ContentMode(
  props: Omit<ContentModeProps, "engine" | "flow" | "tools"> & { readonly engine: Engine; readonly flow: SaveFlow },
): ReactNode {
  const engine = useMemo(() => contentEngine(props.engine), [props.engine]);
  return <SharedContentMode {...props} engine={engine} tools={toolsOf(props.viewer.edits)} />;
}
