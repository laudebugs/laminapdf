// Initial view… (O13), the same for both readers: the file's initial view as its edits leave it, read
// each time the dialog opens, and Apply's change made one step of the edit session. Each reader gives
// the engine that reads and edits the document and the view to read the current page and zoom from.

import { type ReactNode, useEffect, useState, useSyncExternalStore } from "react";
import { type ExternalStore, useStoreState } from "../state/hooks.js";
import { InitialViewDialog, initialViewStep } from "./initial-view-dialog.js";
import type { InitialViewChange, InitialViewData, InitialZoom } from "./initial-view-form.js";

/** A destination's view, as `@laminapdf/sdk`'s `TargetView` gives it, so far as the dialog reads it. */
interface TargetViewRead {
  readonly kind: string;
  readonly zoom?: number | undefined;
}

/**
 * A file's initial view, as `@laminapdf/sdk`'s `initialView()` gives it, so far as the dialog reads
 * it. This package depends on neither the SDK nor the viewer.
 */
export interface InitialViewRead {
  readonly open:
    | { readonly kind: "default" }
    | { readonly kind: "page"; readonly target: { readonly page: number; readonly view: TargetViewRead } }
    | { readonly kind: "action"; readonly action: string };
  readonly pageMode?: InitialViewData["pageMode"];
  readonly pageLayout?: InitialViewData["pageLayout"];
  readonly preferences: InitialViewData["preferences"];
}

/** What the dialog asks of the reader's engine. */
export interface InitialViewEngine extends ExternalStore<{ readonly pages: readonly { readonly id: string }[] }> {
  /** The open document's initial view as its edits leave it. */
  initialView(): Promise<InitialViewRead>;
  /** Applies `ops` as one step of the edit session, named `label`. */
  applyEdits(ops: object[], label: string): Promise<void>;
}

/** The part of the view the dialog reads: where the reader is now. */
export interface InitialViewReader {
  /** Where the reader is now: its page (0-based) and zoom. */
  getState(): { readonly currentPage: number; readonly zoom: unknown; readonly percent: number };
}

/** A destination's view as the dialog's zoom: views it can't offer read as the reader's default. */
function zoomOf(view: TargetViewRead): InitialZoom {
  switch (view.kind) {
    case "fit":
      return "fitPage";
    case "fit-width":
      return "fitWidth";
    case "at":
      return view.zoom === undefined || view.zoom <= 0 ? "default" : Math.round(view.zoom * 100);
    default:
      return "default";
  }
}

/** The file's initial view as the dialog reads it. */
function dialogData(view: InitialViewRead): InitialViewData {
  const { open, preferences } = view;
  return {
    open:
      open.kind === "page"
        ? { kind: "page", page: open.target.page, zoom: zoomOf(open.target.view) }
        : open.kind === "action"
          ? { kind: "action", action: open.action }
          : { kind: "default" },
    pageMode: view.pageMode,
    pageLayout: view.pageLayout,
    preferences,
  };
}

/** The dialog's change as the op: the opening page, an index there, named by the page's ID. */
function initialViewOp(change: InitialViewChange, pages: readonly { readonly id: string }[]): object | undefined {
  const { open, ...rest } = change;
  if (open === undefined || open === null)
    return { op: "setInitialView", args: { ...rest, ...(open === null ? { open } : {}) } };
  const page = pages[open.page];
  return page === undefined
    ? undefined
    : { op: "setInitialView", args: { ...rest, open: { page: page.id, zoom: open.zoom } } };
}

/** The view's zoom now, as the dialog offers it. */
function currentZoom(viewer: InitialViewReader): InitialZoom {
  const { zoom, percent } = viewer.getState();
  if (zoom === "fit-width") return "fitWidth";
  if (zoom === "fit-page") return "fitPage";
  return Math.round(percent);
}

/** Whether the dialog is open: Initial view… opens it, its buttons close it. */
let shown = false;
const listeners = new Set<() => void>();

/** Opens (`true`) or closes the Initial view dialog. */
export function showInitialView(open: boolean): void {
  shown = open;
  for (const listener of listeners) listener();
}

function subscribe(listener: () => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

/** Props of `InitialViewEditing`. */
export interface InitialViewEditingProps {
  readonly engine: InitialViewEngine;
  readonly viewer: InitialViewReader;
  /** Fit the window has no effect: the reader has no window of its own to fit (the web). */
  readonly fitWindowHasNoEffect?: boolean;
}

/** The Initial view dialog over the open document, while Initial view… has it open. */
export function InitialViewEditing({ engine, viewer, fitWindowHasNoEffect }: InitialViewEditingProps): ReactNode {
  const isOpen = useSyncExternalStore(subscribe, () => shown);
  // Another document closes it.
  // biome-ignore lint/correctness/useExhaustiveDependencies: the viewer is only the document the dialog belongs to
  useEffect(() => () => showInitialView(false), [viewer]);
  const pageCount = useStoreState(engine, (s) => s.pages.length);
  const [view, setView] = useState<InitialViewData>();
  useEffect(() => {
    if (!isOpen) return;
    let current = true;
    void engine.initialView().then((read) => {
      if (current) setView(dialogData(read));
    }, reportError);
    // Closing forgets what was read, so the next open reads the file as its edits leave it then.
    return () => {
      current = false;
      setView(undefined);
    };
  }, [engine, isOpen]);
  return (
    <InitialViewDialog
      isOpen={isOpen}
      view={view}
      pageCount={pageCount}
      current={() => ({ page: viewer.getState().currentPage, zoom: currentZoom(viewer) })}
      fitWindowHasNoEffect={fitWindowHasNoEffect === true}
      onApply={async (change) => {
        const op = initialViewOp(change, engine.getState().pages);
        if (op === undefined) throw new RangeError("the opening page isn't in the document");
        await engine.applyEdits([op], initialViewStep());
      }}
      onClose={() => showInitialView(false)}
    />
  );
}
