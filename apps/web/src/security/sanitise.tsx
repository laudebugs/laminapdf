// Sanitise document… in the reader (Paper G07): the flow over the document worker, the dialog, and
// the report docked in the inspector (a sheet on a phone). The preview and the removal run in the
// document's extract-module copy (`previewSanitise` moves it there), since hidden content needs
// content editing, which the base module the reader opens documents in doesn't have. The removal
// is one step of the edit session, so Undo takes it back and the report goes with it.

import type { Op, Violation } from "@laminapdf/sdk";
import {
  type KeyPlatform,
  type ModeRegistry,
  type Platform,
  type ShellLayout,
  type ToastQueue,
  useStoreState,
} from "@laminapdf/ui";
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
import type { Viewer } from "@laminapdf/viewer";
import { type ReactNode, useEffect } from "react";
import type { Engine } from "../session.ts";
import { SANITISE_REPORT } from "./inspector-id.ts";

/** The mode a sanitise runs in: it changes the file, which Read mode never does (§8.11). */
const EDIT = "edit";

/** One flow per document view, with the step its last removal made. */
const flows = new WeakMap<Viewer, { readonly flow: SanitiseFlow; step: number | undefined }>();

/** The `sanitise` op of `categories`. */
function sanitiseOp(categories: readonly SanitiseCategoryName[]): Op {
  return { op: "sanitise", args: { categories: [...categories] } } as Op;
}

/** How many signatures `violations` name, each once. */
function signatureCount(violations: readonly Violation[]): number {
  return new Set(violations.map((v) => JSON.stringify(v.signature))).size;
}

/** The IDs of the steps `viewer`'s edit session has now. */
function stepIds(viewer: Viewer): Set<number> {
  return new Set(viewer.edits.getState().history.steps.map((step) => step.id));
}

/** Undoes step `step` when it is the newest done, so the toast's Undo never takes back another edit. */
function undoStep(viewer: Viewer, step: number | undefined): void {
  const { steps, position } = viewer.edits.getState().history;
  if (step !== undefined && steps[position - 1]?.id === step) void viewer.edits.undo();
}

/** The flow of the document `viewer` shows, made on first use. */
export function sanitiseFlow(engine: Engine, viewer: Viewer, toasts: Pick<ToastQueue, "add">): SanitiseFlow {
  const known = flows.get(viewer);
  if (known !== undefined) return known.flow;
  const entry: { flow: SanitiseFlow; step: number | undefined } = { flow: undefined as never, step: undefined };
  entry.flow = new SanitiseFlow({
    preview: async (categories) =>
      (await (await engine.view()).client.previewSanitise(categories)) as SanitiseReportData,
    signatures: async (categories) =>
      signatureCount(await (await engine.view()).client.wouldViolate([sanitiseOp(categories)])),
    apply: async (categories) => {
      const before = stepIds(viewer);
      const result = await viewer.edits.apply([sanitiseOp(categories)], laterMessage("sanitise.step"));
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
        action: { label: laterMessage("sanitise.undo"), onPress: () => undoStep(viewer, step) },
      });
    },
  });
  flows.set(viewer, entry);
  // Undoing the removal (or going back past it) takes the report away: it no longer says what the file holds.
  viewer.edits.subscribe(() => {
    const { steps, position } = viewer.edits.getState().history;
    if (entry.step !== undefined && !steps.slice(0, position).some((s) => s.id === entry.step)) {
      entry.step = undefined;
      entry.flow.forget();
    }
  });
  return entry.flow;
}

/** The handler of `security.sanitise`: from Read mode it moves to Edit first, then opens the dialog. */
export function sanitiseActions(engine: Engine, viewer: Viewer, modes: ModeRegistry, toasts: ToastQueue) {
  return {
    "security.sanitise": () => {
      const { current, modes: all } = modes.getState();
      if (current !== EDIT && all.some((m) => m.id === EDIT)) modes.switchTo(EDIT);
      void sanitiseFlow(engine, viewer, toasts).open();
    },
  };
}

/** Props of `SanitiseEditing`. */
export interface SanitiseEditingProps {
  readonly engine: Engine;
  readonly viewer: Viewer;
  readonly layout: ShellLayout;
  readonly toasts: ToastQueue;
  readonly platform: Platform;
  readonly fileName: string;
  /** How shortcut chips are written. */
  readonly keys: KeyPlatform;
  /** Whether the layout is a phone's: the report is a sheet then, not docked. */
  readonly phone: boolean;
}

/** The dialog, and the report as a sheet on a phone; wider, the report docks in the inspector. */
export function SanitiseEditing(props: SanitiseEditingProps): ReactNode {
  const { engine, viewer, layout, toasts, fileName, phone } = props;
  const flow = sanitiseFlow(engine, viewer, toasts);
  const state = useStoreState(flow, (s) => s);
  const docked = state.reportOpen && !phone;
  useEffect(() => {
    const holds = layout.getState().inspector?.id === SANITISE_REPORT;
    if (docked && !holds) layout.openInspector({ id: SANITISE_REPORT, selection: false });
    if (!docked && holds) layout.closeInspector();
  }, [docked, layout]);
  // The inspector closed some other way (another panel took it): the report is hidden too.
  const holder = useStoreState(layout, (s) => s.inspector?.id);
  useEffect(() => {
    if (holder !== SANITISE_REPORT && flow.getState().reportOpen && !phone) flow.closeReport();
  }, [holder, flow, phone]);
  return (
    <>
      <SanitiseDialog
        state={state}
        fileName={fileName}
        onPreset={(preset) => flow.choosePreset(preset)}
        onTick={(category, on) => flow.tick(category, on)}
        onRemove={() => void flow.remove()}
        onClose={() => flow.close()}
      />
      {phone ? <Report {...props} flow={flow} /> : null}
    </>
  );
}

/** The report panel over `flow`'s last report. */
function Report(props: SanitiseEditingProps & { readonly flow: SanitiseFlow }): ReactNode {
  const { flow, viewer, platform, toasts, fileName, keys } = props;
  const report = useStoreState(flow, (s) => s.report);
  const open = useStoreState(flow, (s) => s.reportOpen);
  const unsaved = useStoreState(viewer.edits, (s) => s.history.unsaved > 0);
  if (report === undefined) return null;
  return (
    <SanitiseReportPanel
      state={report}
      isOpen={open}
      when={sanitiseReportTime(report.at)}
      unsaved={unsaved}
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
}

/** The report docked in the inspector, while it holds it. */
export function SanitiseReportDock(props: Omit<SanitiseEditingProps, "phone">): ReactNode {
  const flow = sanitiseFlow(props.engine, props.viewer, props.toasts);
  return <Report {...props} phone={false} flow={flow} />;
}
