// Edit mode as the web app mounts it: the shared mode (@laminapdf/content) over the web's engine,
// save flow and tool registry, with the styles of its marks over the page.

import "@laminapdf/content/layer.css";
import type { ContentEngine } from "@laminapdf/content/host";
import type { ContentModeProps } from "@laminapdf/content/mode";
import { ContentMode as SharedContentMode } from "@laminapdf/content/mode";
import { useLatest } from "@laminapdf/ui";
import { toolsOf } from "@laminapdf/ui/editing";
import { type ReactNode, useMemo } from "react";
import type { SaveFlow } from "../save-flow.ts";
import type { Engine } from "../session.ts";

export { ContentInspectorView, contentActions } from "@laminapdf/content/mode";

/** The web engine as Edit mode reads it: the document's calls, and the worker's for its claims and the text copy. `fileName` answers the open file's name. */
function contentEngine(engine: Engine, fileName: () => string): ContentEngine {
  return {
    getState: () => ({ pages: engine.getState().pages, fileName: fileName() }),
    addBlob: (bytes) => engine.addBlob(bytes),
    addedObjects: (index, options) => engine.addedObjects(index, options),
    contentObjects: (index, options) => engine.contentObjects(index, options),
    pathDetails: (index, object, options) => engine.pathDetails(index, object, options),
    textRuns: (index, options) => engine.textRuns(index, options),
    planEditText: (index, run, text, fonts) => engine.planEditText(index, run, text, fonts),
    pageMarks: () => engine.pageMarks(),
    pageMarkPicture: (index, id) => engine.pageMarkPicture(index, id),
    wouldViolate: (ops) => engine.wouldViolate(ops),
    conformance: async () => (await engine.view()).client.metadata(),
    editInTextCopy: async () => (await engine.view()).client.editInTextCopy({ text: true }),
    thumbnail: (index, scale, signal) => engine.thumbnail(index, scale, signal),
  };
}

/** Edit mode, registered while a document is open. */
export function ContentMode(
  props: Omit<ContentModeProps, "engine" | "flow" | "tools"> & {
    readonly engine: Engine;
    readonly flow: SaveFlow;
    /** The open file's name, which a page mark's [File name] stands for. */
    readonly fileName: string;
  },
): ReactNode {
  // The name changes on Save as without a new engine, so the adapter reads it as it is now.
  const name = useLatest(props.fileName);
  const engine = useMemo(() => contentEngine(props.engine, () => name.current), [props.engine, name]);
  return <SharedContentMode {...props} engine={engine} tools={toolsOf(props.viewer.edits)} />;
}
