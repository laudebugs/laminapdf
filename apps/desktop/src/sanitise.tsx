// File ▸ Sanitise document… on the desktop (Paper G07): the web reader's dialog and report over the
// engine, which previews and removes in the document's own model (it edits page content, so hidden
// content goes too). The removal is one step of the shown document's edit session; the report
// docks in the inspector until it is closed, the step is undone, or another document shows.

import { type KeyPlatform, type Platform, type ToastQueue, useStoreState } from "@laminapdf/ui";
import {
  laterCountMessage,
  laterMessage,
  type SanitiseCategoryName,
  SanitiseDialog,
  SanitiseFlow,
  type SanitiseReportData,
  SanitiseReportPanel,
  sanitiseReportText,
  sanitiseReportTime,
  saveSanitiseReport,
} from "@laminapdf/ui/editing";
import { type ReactNode, useEffect, useMemo } from "react";
import type { DesktopEngine } from "./app.tsx";

/** The edit session's ops. */
type Ops = Parameters<DesktopEngine["viewer"]["edits"]["apply"]>[0];

/** The `sanitise` op of `categories`, as the engine's op log reads it. */
function sanitiseOps(categories: readonly SanitiseCategoryName[]): Ops {
  return [{ op: "sanitise", args: { categories: [...categories] } }] as unknown as Ops;
}

/** One document's flow, with the step its last removal made. */
export interface Entry {
  flow: SanitiseFlow;
  step: number | undefined;
}

/** The IDs of the steps the shown document's edit session has now. */
function stepIds(engine: SanitiseEngine): Set<number> {
  return new Set(engine.viewer.edits.getState().history.steps.map((step) => step.id));
}

/**
 * Undoes step `step` of document `doc` when that document shows and the step is its newest done,
 * so the toast's Undo never takes back another edit or another tab's.
 */
function undoStep(engine: SanitiseEngine, doc: number, step: number | undefined): void {
  if (engine.client.current?.doc !== doc) return;
  const { steps, position } = engine.viewer.edits.getState().history;
  if (step !== undefined && steps[position - 1]?.id === step) void engine.viewer.edits.undo();
}

/**
 * Throws unless document `doc` shows: the engine's calls and the edit session act on the document
 * that shows, so a flow whose tab went to the back must not reach another one's.
 */
function ownDocument(engine: SanitiseEngine, doc: number): void {
  if (engine.client.current?.doc !== doc) {
    throw Object.assign(new Error("another document shows"), { code: "document-not-shown" });
  }
}

/** What a flow uses of the window's engine. */
export type SanitiseEngine = {
  readonly client: Pick<DesktopEngine["client"], "current" | "previewSanitise" | "wouldViolate">;
  readonly viewer: { readonly edits: Pick<DesktopEngine["viewer"]["edits"], "apply" | "getState" | "undo"> };
};

/** The flow of document `doc` in `engine`: each call refuses while another document shows. */
export function flowFor(engine: SanitiseEngine, doc: number, toasts: Pick<ToastQueue, "add">): Entry {
  const entry: Entry = { flow: undefined as never, step: undefined };
  const { client, viewer } = engine;
  entry.flow = new SanitiseFlow({
    preview: async (categories) => {
      ownDocument(engine, doc);
      return (await client.previewSanitise(categories)) as SanitiseReportData;
    },
    signatures: async (categories) => {
      ownDocument(engine, doc);
      const violations = await client.wouldViolate(sanitiseOps(categories));
      return new Set(violations.map((v) => JSON.stringify(v.signature))).size;
    },
    apply: async (categories) => {
      ownDocument(engine, doc);
      const before = stepIds(engine);
      const result = await viewer.edits.apply(sanitiseOps(categories), laterMessage("sanitise.step"));
      // The step this sanitise made, never one an edit before it made.
      entry.step = result.history.steps.find((step) => !before.has(step.id))?.id;
      if (result.sanitised === undefined) throw new Error("the sanitise reported nothing");
      return result.sanitised as SanitiseReportData;
    },
    removed: (count) => {
      // This toast's Undo takes back this sanitise's step, never a later one's.
      const step = entry.step;
      toasts.add({
        message: laterCountMessage(count, { one: "sanitise.toast.one", many: "sanitise.toast" }),
        action: { label: laterMessage("sanitise.undo"), onPress: () => undoStep(engine, doc, step) },
      });
    },
  });
  return entry;
}

/**
 * The `security.sanitise` handler, its dialog and the report for the inspector.
 * @param engine - The window's engine, or `undefined` in a browser (no handler then).
 */
export function useSanitise(
  engine: DesktopEngine | undefined,
  platform: Platform,
  toasts: ToastQueue,
  keys: KeyPlatform,
): {
  readonly actions: Readonly<Record<string, () => void>>;
  readonly dialog: ReactNode;
  readonly inspector: ReactNode;
} {
  // A flow per document, so another tab's report stays its own; the shown one is read as the
  // window draws, which it does again when another tab shows.
  const flows = useMemo(() => new Map<number, Entry>(), [engine]);
  // A closed document's flow, and its report, go with it.
  useEffect(() => engine?.client.whenDropped((closed) => flows.delete(closed)), [engine, flows]);
  const doc = engine?.client.current?.doc;
  let entry = doc === undefined ? undefined : flows.get(doc);
  if (engine !== undefined && doc !== undefined && entry === undefined) {
    entry = flowFor(engine, doc, toasts);
    flows.set(doc, entry);
  }
  const state = useStoreState(entry?.flow ?? IDLE, (s) => s);
  const history = useStoreState(engine?.viewer.edits ?? IDLE, (s) => s?.history);
  // Undoing the removal takes the report away: it no longer says what the file holds.
  useEffect(() => {
    if (entry?.step === undefined || history === undefined) return;
    if (!history.steps.slice(0, history.position).some((s) => s.id === entry.step)) {
      entry.step = undefined;
      entry.flow.forget();
    }
  }, [entry, history]);
  const actions = useMemo(
    () => (entry === undefined ? {} : { "security.sanitise": () => void entry.flow.open() }),
    [entry],
  );
  if (engine === undefined || entry === undefined || state === undefined) {
    return { actions, dialog: null, inspector: null };
  }
  const { flow } = entry;
  const fileName = engine.client.current?.name ?? "";
  const dialog = (
    <SanitiseDialog
      state={state}
      fileName={fileName}
      onPreset={(preset) => flow.choosePreset(preset)}
      onTick={(category, on) => flow.tick(category, on)}
      onRemove={() => void flow.remove()}
      onClose={() => flow.close()}
    />
  );
  const { report } = state;
  const inspector =
    report === undefined || !state.reportOpen ? null : (
      <SanitiseReportPanel
        state={report}
        isOpen
        when={sanitiseReportTime(report.at)}
        unsaved={(history?.unsaved ?? 0) > 0}
        keys={keys}
        onExport={(format) =>
          void saveSanitiseReport(platform, report, format, fileName).then(
            (saved) => {
              if (saved) toasts.add({ message: laterMessage("sanitise.exported") });
            },
            () => toasts.add({ message: laterMessage("sanitise.exportFailed") }),
          )
        }
        onCopy={() =>
          void platform.copyText(sanitiseReportText(report)).then(
            () => toasts.add({ message: laterMessage("sanitise.copied") }),
            () => toasts.add({ message: laterMessage("sanitise.copyFailed") }),
          )
        }
        onClose={() => flow.closeReport()}
      />
    );
  return { actions, dialog, inspector };
}

/** A store with nothing to hear, while no engine or document is there. */
const IDLE = { getState: (): undefined => undefined, subscribe: () => () => undefined };
