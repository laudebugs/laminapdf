// Edit mode in the desktop window: the shared mode (@laminapdf/content) over the window's engine
// client, with the styles of its marks over the page. The desktop has no save strip of claims
// and no Fix it, so the mode reads no claims and nothing sends it to a picture that wants words.
// The viewer's tool registry is the window's: one per edit session, attached to the viewer's
// element and kept in step with the reader's mode, as the web's is.

import "@laminapdf/content/layer.css";
import type { ContentEngine, ContentFlow } from "@laminapdf/content/host";
import { CONTENT_INSPECTOR } from "@laminapdf/content/inspector-id";
import { ContentInspectorView, ContentMode, contentActions } from "@laminapdf/content/mode";
import {
  type CommandRegistry,
  type EditControls,
  type ModeRegistry,
  type Platform,
  type ReaderController,
  type ShellLayout,
  type ToastQueue,
  useStoreState,
} from "@laminapdf/ui";
import { attachTools, ToolRegistry } from "@laminapdf/ui/editing";
import { TEXT_CURSOR_PROPERTY, type Viewer } from "@laminapdf/viewer";
import { type ReactNode, useEffect, useMemo } from "react";
import type { DesktopEngineClient } from "./engine/desktop-engine-client.ts";

/** Each edit session's tool registry, made the first time it is asked for. */
const registries = new WeakMap<EditControls, ToolRegistry>();

/** The tool registry of the edit session `edits` (a viewer's). */
function toolsOf(edits: EditControls): ToolRegistry {
  let tools = registries.get(edits);
  if (tools === undefined) {
    tools = new ToolRegistry();
    registries.set(edits, tools);
  }
  return tools;
}

/** The desktop's save flow as Edit mode reads it: no claims, and no Fix it. */
const NO_FLOW: ContentFlow = {
  getState: () => NO_CLAIMS,
  subscribe: () => () => undefined,
  onFix: () => () => undefined,
};
const NO_CLAIMS = { claims: { names: {}, issues: [] } };

/** The engine client as Edit mode reads it. The desktop shows no metadata title, so the page marks' title token is empty. */
function contentEngine(client: DesktopEngineClient): ContentEngine {
  return {
    getState: () => ({ pages: client.document?.pages ?? [], title: undefined }),
    addBlob: (bytes) => client.addBlob(bytes),
    addedObjects: (index) => client.addedObjects(index),
    contentObjects: (index) => client.contentObjects(index),
    pathDetails: (index, object) => client.pathDetails(index, object),
    textRuns: (index) => client.textRuns(index),
    planEditText: (index, run, text, fonts) => client.planEditText(index, run, text, fonts),
    pageMarks: () => client.pageMarks(),
    wouldViolate: (ops) => client.wouldViolate(ops),
    conformance: async () => (await client.properties()).metadata,
    editInTextCopy: () => client.editInTextCopy(),
    thumbnail: (index, scale, signal) => client.render({ page: index, scale }, { priority: "background", signal }),
  };
}

/** Attaches the edit session's tools to the viewer, and keeps the tool on and the reader's mode in step. */
function useTools(viewer: Viewer, reader: ReaderController): ToolRegistry {
  const tools = toolsOf(viewer.edits);
  useEffect(() => {
    const element = viewer.element;
    return attachTools(tools, {
      element,
      textCursorProperty: TEXT_CURSOR_PROPERTY,
      scrollBy: (dx, dy) => element.scrollBy(dx, dy),
    });
  }, [viewer, tools]);
  // A `set-mode` turns the tool on; a name no tool has goes back to the tool on.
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

/** Props of `DesktopContentMode`. */
export interface DesktopContentModeProps {
  readonly client: DesktopEngineClient | undefined;
  /** The shown document's viewer; undefined while none is shown. */
  readonly viewer: Viewer | undefined;
  readonly reader: ReaderController;
  readonly modes: ModeRegistry;
  readonly registry: CommandRegistry;
  readonly layout: ShellLayout;
  readonly platform: Platform;
  readonly toasts: ToastQueue;
}

/** Edit mode, registered while a document is shown. */
export function DesktopContentMode({ client, viewer, ...rest }: DesktopContentModeProps): ReactNode {
  if (client === undefined || viewer === undefined) return null;
  return <ShownContentMode client={client} viewer={viewer} {...rest} />;
}

function ShownContentMode({
  client,
  viewer,
  reader,
  ...rest
}: Omit<DesktopContentModeProps, "client" | "viewer"> & {
  readonly client: DesktopEngineClient;
  readonly viewer: Viewer;
}): ReactNode {
  const tools = useTools(viewer, reader);
  const engine = useMemo(() => contentEngine(client), [client]);
  return <ContentMode engine={engine} viewer={viewer} flow={NO_FLOW} tools={tools} {...rest} />;
}

/** Edit mode's command handlers, while a document is shown. */
export function useContentActions(viewer: Viewer | undefined, modes: ModeRegistry): ReturnType<typeof contentActions> {
  return useMemo(() => (viewer === undefined ? {} : contentActions(viewer, modes)), [viewer, modes]);
}

/** Edit mode's inspector, while its selection holds the shell's inspector. */
export function useContentInspector(viewer: Viewer | undefined, layout: ShellLayout): ReactNode {
  const holder = useStoreState(layout, (s) => s.inspector?.id);
  if (viewer === undefined || holder !== CONTENT_INSPECTOR) return null;
  return <ContentInspectorView viewer={viewer} layout={layout} />;
}
