// Edit mode in the desktop window: the shared mode (@laminapdf/content) over the window's engine
// client, with the styles of its marks over the page. The desktop has no save strip of claims
// and no Fix it, so the mode reads no claims and nothing sends it to a picture that wants words.
// The viewer's tool registry is its edit session's, kept in step with the reader's mode, as the
// web's is. Pictures dropped from the OS or pasted from its clipboard come through the main
// process (pictures.ts), since the webview sees neither.

import "@laminapdf/content/layer.css";
import type { ContentEngine, ContentFlow } from "@laminapdf/content/host";
import { CONTENT_INSPECTOR } from "@laminapdf/content/inspector-id";
import { ContentInspectorView, ContentMode, contentActions, EDIT, placePictures } from "@laminapdf/content/mode";
import {
  type CommandRegistry,
  type KeyPlatform,
  type ModeRegistry,
  message,
  type Platform,
  type ReaderController,
  type ShellLayout,
  type ToastQueue,
  useStoreState,
} from "@laminapdf/ui";
import { useSessionTools } from "@laminapdf/ui/editing";
import { TEXT_CURSOR_PROPERTY, type Viewer } from "@laminapdf/viewer";
import { type ReactNode, useEffect, useMemo } from "react";
import type { DesktopEngineClient, DesktopShell } from "./engine/desktop-engine-client.ts";
import { stopper } from "./engine/stopper.ts";
import { clipboardPicture, isPictureKey, listenForPictures } from "./pictures.ts";

/** The desktop's save flow as Edit mode reads it: no claims, and no Fix it. */
const NO_FLOW: ContentFlow = {
  getState: () => NO_CLAIMS,
  subscribe: () => () => undefined,
  onFix: () => () => undefined,
};
const NO_CLAIMS = { claims: { names: {}, issues: [] } };

/** The engine client as Edit mode reads it: the shown document's pages and file name, and the engine's reads. */
function contentEngine(client: DesktopEngineClient): ContentEngine {
  return {
    getState: () => ({ pages: client.document?.pages ?? [], fileName: client.current?.name ?? "" }),
    addBlob: (bytes) => client.addBlob(bytes),
    addedObjects: (index) => client.addedObjects(index),
    contentObjects: (index) => client.contentObjects(index),
    pathDetails: (index, object) => client.pathDetails(index, object),
    textRuns: (index) => client.textRuns(index),
    planEditText: (index, run, text, fonts) => client.planEditText(index, run, text, fonts),
    pageMarks: () => client.pageMarks(),
    wouldViolate: (ops) => client.wouldViolate(ops),
    conformance: () => client.metadata(),
    editInTextCopy: () => client.editInTextCopy(),
    thumbnail: (index, scale, signal) => client.render({ page: index, scale }, { priority: "background", signal }),
  };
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
  const tools = useSessionTools(viewer, reader, TEXT_CURSOR_PROPERTY);
  const engine = useMemo(() => contentEngine(client), [client]);
  return <ContentMode engine={engine} viewer={viewer} flow={NO_FLOW} tools={tools} {...rest} />;
}

/** Edit mode's command handlers, while a document is shown. */
function useContentActions(viewer: Viewer | undefined, modes: ModeRegistry): ReturnType<typeof contentActions> {
  return useMemo(() => (viewer === undefined ? {} : contentActions(viewer, modes)), [viewer, modes]);
}

/** Edit mode's inspector, while its selection holds the shell's inspector. */
function useContentInspector(viewer: Viewer | undefined, layout: ShellLayout): ReactNode {
  const holder = useStoreState(layout, (s) => s.inspector?.id);
  if (viewer === undefined || holder !== CONTENT_INSPECTOR) return null;
  return <ContentInspectorView viewer={viewer} layout={layout} />;
}

/**
 * Edit mode's part of the window while `viewer` shows a document: its command handlers, its
 * inspector, the pictures the OS gives the window, and whether a dropped picture goes on the page.
 */
export function useDesktopContent(
  shell: DesktopShell | undefined,
  viewer: Viewer | undefined,
  { modes, layout }: { readonly modes: ModeRegistry; readonly layout: ShellLayout },
  toasts: ToastQueue,
  keys: KeyPlatform,
): {
  readonly actions: ReturnType<typeof contentActions>;
  readonly inspector: ReactNode;
  readonly placesPictures: boolean;
} {
  const actions = useContentActions(viewer, modes);
  const inspector = useContentInspector(viewer, layout);
  useOsPictures(shell, viewer, modes, toasts, keys);
  const editing = useStoreState(modes, (s) => s.current === EDIT);
  return { actions, inspector, placesPictures: viewer !== undefined && editing };
}

/**
 * Places the pictures the OS gives the window in Edit mode: one dropped on it, where it was
 * dropped, and the clipboard's on ⌘V or Ctrl+V outside a text field. A picture dropped in another
 * mode, or with no document shown, is named as a file that doesn't open.
 */
function useOsPictures(
  shell: DesktopShell | undefined,
  viewer: Viewer | undefined,
  modes: ModeRegistry,
  toasts: ToastQueue,
  keys: KeyPlatform,
): void {
  useEffect(() => {
    if (shell === undefined) return;
    return stopper(
      listenForPictures(shell, {
        place: (file, at) => viewer !== undefined && placePictures(viewer, modes, [file], at),
        refused: (names) => toasts.add({ message: `${message("reader.open.droppingNone")}: ${names.join(", ")}` }),
      }),
      "listening for dropped pictures",
    );
  }, [shell, viewer, modes, toasts]);
  useEffect(() => {
    if (shell === undefined || viewer === undefined) return;
    const paste = (event: KeyboardEvent) => {
      if (modes.getState().current !== EDIT || !isPictureKey(event, keys)) return;
      event.preventDefault();
      clipboardPicture(shell).then(
        (file) => {
          if (file !== undefined) placePictures(viewer, modes, [file]);
        },
        (error: unknown) => console.warn("reading the clipboard's picture failed", error),
      );
    };
    globalThis.addEventListener("keydown", paste);
    return () => globalThis.removeEventListener("keydown", paste);
  }, [shell, viewer, modes, keys]);
}
