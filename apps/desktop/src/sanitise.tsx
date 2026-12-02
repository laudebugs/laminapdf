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
interface Entry {
  flow: SanitiseFlow;
  step: number | undefined;
}

/** The flow of the document `doc` in `engine`. */
function flowFor(engine: DesktopEngine, toasts: ToastQueue): Entry {
  const entry: Entry = { flow: undefined as never, step: undefined };
  const { client, viewer } = engine;
  entry.flow = new SanitiseFlow({
    preview: async (categories) => (await client.previewSanitise(categories)) as SanitiseReportData,
    signatures: async (categories) => {
      const violations = await client.wouldViolate(sanitiseOps(categories));
      return new Set(violations.map((v) => JSON.stringify(v.signature))).size;
    },
    apply: async (categories) => {
      const result = await viewer.edits.apply(sanitiseOps(categories), laterMessage("sanitise.step"));
      const { history } = result;
      entry.step = history.steps[history.position - 1]?.id;
      if (result.sanitised === undefined) throw new Error("the sanitise reported nothing");
      return result.sanitised as SanitiseReportData;
    },
    removed: (count) =>
      toasts.add({
        message: laterCountMessage(count, { one: "sanitise.toast.one", many: "sanitise.toast" }),
        action: { label: laterMessage("sanitise.undo"), onPress: () => void viewer.edits.undo() },
      }),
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
  const doc = engine?.client.current?.doc;
  let entry = doc === undefined ? undefined : flows.get(doc);
  if (engine !== undefined && doc !== undefined && entry === undefined) {
    entry = flowFor(engine, toasts);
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
          void saveSanitiseReport(platform, report, format, fileName).catch((error: unknown) =>
            console.error("exporting the sanitise report failed", error),
          )
        }
        onCopy={() =>
          void platform.copyText(sanitiseReportText(report)).then(
            () => toasts.add({ message: laterMessage("sanitise.copied") }),
            (error: unknown) => console.error("copying the sanitise report failed", error),
          )
        }
        onClose={() => flow.closeReport()}
      />
    );
  return { actions, dialog, inspector };
}

/** A store with nothing to hear, while no engine or document is there. */
const IDLE = { getState: (): undefined => undefined, subscribe: () => () => undefined };
