// Each edit session's tool registry, and the hook that puts it on the viewer: the web reader and
// the desktop window keep one registry per edit session, attached to the viewer's element and kept
// in step with the reader's mode.

import { useEffect } from "react";
import type { EditControls } from "../edit/edit-controls.js";
import type { ReaderController } from "../state/reader-controller.js";
import { attachTools, ToolRegistry } from "./tools.js";

const registries = new WeakMap<EditControls, ToolRegistry>();

/** The tool registry of the edit session `edits` (a viewer's), made the first time it is asked for. */
export function toolsOf(edits: EditControls): ToolRegistry {
  let tools = registries.get(edits);
  if (tools === undefined) {
    tools = new ToolRegistry();
    registries.set(edits, tools);
  }
  return tools;
}

/** The viewer the tools work over: its edit session and its scroll container. */
export interface ToolViewer {
  readonly edits: EditControls;
  readonly element: HTMLElement;
}

/**
 * Attaches the edit session's tools to `viewer`'s element, and keeps the tool on and `reader`'s
 * mode as one: a `set-mode` turns the tool on, and a name no tool has goes back to the tool on, so
 * the reader never names a mode nothing reads. `textCursorProperty` is `@laminapdf/viewer`'s
 * TEXT_CURSOR_PROPERTY. Answers the registry.
 */
export function useSessionTools(
  viewer: ToolViewer,
  reader: ReaderController,
  textCursorProperty: string,
): ToolRegistry {
  const tools = toolsOf(viewer.edits);
  useEffect(() => {
    const element = viewer.element;
    return attachTools(tools, { element, textCursorProperty, scrollBy: (dx, dy) => element.scrollBy(dx, dy) });
  }, [viewer, tools, textCursorProperty]);
  useEffect(() => {
    const follow = () => {
      const state = reader.getState();
      if (state.phase !== "open" || state.mode === tools.getState().current) return;
      if (!tools.use(state.mode)) reader.setMode(tools.getState().current);
    };
    follow();
    const stops = [reader.subscribe(follow), tools.subscribe(() => reader.setMode(tools.getState().current))];
    return () => {
      for (const stop of stops) stop();
    };
  }, [reader, tools]);
  return tools;
}
