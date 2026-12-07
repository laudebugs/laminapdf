// Reader mode in the desktop reader: `useReaderMode` from `@laminapdf/ui`, as the web reader has
// it, over this window's engine. The engine reads the reflow and draws the crops; the column's
// code loads from its own chunk the first time reader mode turns on.

import {
  type ExternalStore,
  type Platform,
  type ReaderMode,
  type ReaderModeHost,
  type ReaderPage,
  type ShellLayout,
  useReaderMode,
  useStoreState,
} from "@laminapdf/ui";
import type { Viewer } from "@laminapdf/viewer";
import { useMemo } from "react";
import type { DesktopEngineClient } from "./engine/desktop-engine-client.ts";

/** Reader mode's reads through `client`. */
export function readerModeHost(client: DesktopEngineClient): ReaderModeHost {
  return {
    reflow: () => client.reflow(),
    renderPart: (request, signal) => client.render(request, { signal }),
    loadParts: () => import("@laminapdf/ui/reader-mode"),
  };
}

/** A page as the window's page store has it: its label undefined when the document has none. */
interface ShownPage {
  readonly width: number;
  readonly height: number;
  readonly label?: string | undefined;
}

/** No pages: one object, as `useSyncExternalStore` needs the same snapshot until it changes. */
const NONE: { readonly pages: readonly ShownPage[] } = { pages: [] };

/** A store of no pages, for a window with no document. */
const NO_PAGES: ExternalStore<{ readonly pages: readonly ShownPage[] }> = {
  getState: () => NONE,
  subscribe: () => () => undefined,
};

/**
 * Reader mode for this window's shown document.
 * @param client - The window's engine client, undefined outside the desktop shell.
 * @param pages - The shown document's pages as its edits leave them, with their labels.
 * @param layout - The window's shell layout, whose inspector shows the settings.
 * @param platform - Where the settings are kept.
 * @param viewer - The page view, while a document shows.
 * @param document - The shown document's id, so another document leaves reader mode.
 * @returns What reader mode adds to the window.
 */
export function useDesktopReaderMode(
  client: DesktopEngineClient | undefined,
  pages: ExternalStore<{ readonly pages: readonly ShownPage[] }> | undefined,
  layout: ShellLayout,
  platform: Platform,
  viewer: Viewer | undefined,
  document: number | undefined,
): ReaderMode {
  const host = useMemo(() => (client === undefined ? undefined : readerModeHost(client)), [client]);
  const shown = useStoreState(pages ?? NO_PAGES, (s) => s.pages);
  const sized = useMemo(() => shown.map(readerPage), [shown]);
  return useReaderMode(host ?? NO_HOST, sized, layout, platform, host === undefined ? undefined : viewer, document);
}

/** A host with no document to read, outside the desktop shell. */
const NO_HOST: ReaderModeHost = {
  reflow: () => Promise.reject(new Error("no engine")),
  renderPart: () => Promise.reject(new Error("no engine")),
  loadParts: () => import("@laminapdf/ui/reader-mode"),
};

/** `page` as reader mode names and crops it. */
function readerPage({ width, height, label }: ShownPage): ReaderPage {
  return label === undefined ? { width, height } : { width, height, label };
}
