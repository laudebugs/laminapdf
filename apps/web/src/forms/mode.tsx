// Fill & Sign mode (Paper P01), registered while a document is open: its toolbar with the
// banner a signature calls for, the conflict dialog, the Fields rail tab, the status bar's form
// note and the handlers of its commands. The controller does the work; this is what shows it.

import type { FormField } from "@laminapdf/sdk";
import {
  Button,
  type CommandRegistry,
  type ModeRegistry,
  Notice,
  type Platform,
  type RailTab,
  type ShellLayout,
  StatusBarItem,
  type ToastQueue,
} from "@laminapdf/ui";
import {
  ExportFormDataDialog,
  FieldConflictDialog,
  type FieldRow,
  FieldsPanel,
  FlattenFormDialog,
  FormToolbar,
  ImportErrorDialog,
  InvalidEntriesDialog,
  laterCountMessage,
  laterMessage,
  ResetFormDialog,
  registerFormCommands,
  restrictionsOf,
  ScriptDetails,
  ScriptNotice,
  SignatureDetails,
  SubmitFormDialog,
  XfaNotice,
} from "@laminapdf/ui/editing";
import type { Viewer } from "@laminapdf/viewer";
import { type ReactNode, useEffect, useMemo, useState, useSyncExternalStore } from "react";
import { downloadStem } from "../download-name.ts";
import type { SaveFlow } from "../save-flow.ts";
import type { Engine } from "../session.ts";
import { SignatureController } from "../sign/controller.ts";
import { SignatureDialog } from "../sign/dialog.tsx";
import { FormController, type FormState, reportError } from "./controller.ts";
import { fieldLabel, isFilled, requiredCount } from "./rules.ts";

/** Fill & Sign's id among the modes. */
export const FILL_SIGN = "fill-sign";

/** The Fields tab's id in the rail. */
const FIELDS_TAB = "fields";

/** Each viewer's controller, once Fill & Sign has registered for it. */
const controllers = new WeakMap<Viewer, FormController>();
/** Each viewer's signature image controller, made with its Fill & Sign controller. */
const signatures = new WeakMap<Viewer, SignatureController>();
/** Who hears a controller come or go: the status bar's note renders before the mode registers. */
const watchers = new Set<() => void>();

function setController(viewer: Viewer, controller: FormController | undefined): void {
  if (controller === undefined) controllers.delete(viewer);
  else controllers.set(viewer, controller);
  for (const watcher of [...watchers]) watcher();
}

/** `viewer`'s controller, kept up to date as Fill & Sign registers and goes. */
function useController(viewer: Viewer): FormController | undefined {
  return useSyncExternalStore(
    (listener) => {
      watchers.add(listener);
      return () => watchers.delete(listener);
    },
    () => controllers.get(viewer),
  );
}

/** The controller's state, kept up to date. */
function useFormState(controller: FormController): FormState {
  return useSyncExternalStore(
    (listener) => controller.subscribe(listener),
    () => controller.getState(),
  );
}

/** Props of `FormMode`. */
export interface FormModeProps {
  readonly engine: Engine;
  readonly viewer: Viewer;
  readonly modes: ModeRegistry;
  readonly registry: CommandRegistry;
  readonly flow: SaveFlow;
  readonly platform: Platform;
  readonly toasts: ToastQueue;
  /** The open file's name. */
  readonly fileName: string;
}

/** Fill & Sign, registered while a document is open. */
export function FormMode({
  engine,
  viewer,
  modes,
  registry,
  flow,
  platform,
  toasts,
  fileName,
}: FormModeProps): ReactNode {
  const [controller, setOwn] = useState<FormController | undefined>(undefined);
  // The file's name is read when a dialog needs it; renaming the file keeps the controller.
  const host = useMemo(() => ({ platform, toasts, name: fileName }), []);
  useEffect(() => {
    host.name = fileName;
  }, [host, fileName]);
  // The banner's copy goes through saving as it is now; a new flow keeps the mode and its state.
  const saving = useMemo(() => ({ flow }), []);
  useEffect(() => {
    saving.flow = flow;
  }, [saving, flow]);
  useEffect(() => {
    const controller = new FormController(engine, viewer, { platform, toasts, fileName: () => host.name });
    const signature = new SignatureController(engine, viewer, platform, toasts, controller);
    signatures.set(viewer, signature);
    setController(viewer, controller);
    const unregister = modes.register({
      id: FILL_SIGN,
      title: laterMessage("command.mode.fill-sign"),
      label: laterMessage("mode.fill-sign"),
      icon: "text-field",
      toolbar: () => <FormBar controller={controller} saving={saving} />,
      enter: () => controller.enter(),
      leave: () => controller.leave(),
    });
    const commands = registerFormCommands(registry);
    // The status bar's note needs the form before the mode is ever entered.
    void controller.peek().catch(reportError);
    setOwn(controller);
    return () => {
      setOwn(undefined);
      signatures.delete(viewer);
      commands();
      controller.leave();
      unregister();
      setController(viewer, undefined);
    };
  }, [engine, viewer, modes, registry, saving, platform, toasts, host]);
  const signature = controller === undefined ? undefined : signatures.get(viewer);
  return controller === undefined ? null : (
    <>
      <Question controller={controller} />
      <InvalidQuestion controller={controller} />
      {signature === undefined ? null : <SignatureImageDialog controller={signature} />}
      <DataDialogs
        controller={controller}
        flow={flow}
        fileName={fileName}
        downloads={!platform.capabilities.canSaveAsDialog}
      />
    </>
  );
}

/** The signature image dialog while it is open. */
function SignatureImageDialog({ controller }: { controller: SignatureController }): ReactNode {
  const state = useSyncExternalStore(
    (listener) => controller.subscribe(listener),
    () => controller.getState(),
  );
  return (
    <SignatureDialog
      open={state.open}
      saved={state.saved}
      certified={state.certified}
      storedIn={controller.storedIn}
      onCancel={() => controller.close()}
      onPlace={(request) => void controller.place(request).catch(reportError)}
      onRemoveSaved={(id) => void controller.remove(id).catch(reportError)}
    />
  );
}

/** The Form data dialogs while one is open. */
function DataDialogs({
  controller,
  flow,
  fileName,
  downloads,
}: {
  controller: FormController;
  flow: SaveFlow;
  fileName: string;
  downloads: boolean;
}): ReactNode {
  const { dialog, submit } = useFormState(controller);
  // The last open dialog's details stay while it leaves, so nothing blanks mid-motion.
  const shown = useMemo(() => ({ last: dialog }), []);
  if (dialog !== undefined) shown.last = dialog;
  const last = shown.last;
  const reset = last?.kind === "reset" ? last : undefined;
  const flatten = last?.kind === "flatten" ? last : undefined;
  const exporting = last?.kind === "export" ? last : undefined;
  const failed = dialog?.kind === "import-error" ? dialog : undefined;
  return (
    <>
      <ExportFormDataDialog
        open={dialog?.kind === "export"}
        baseName={downloadStem(fileName)}
        counts={exporting?.counts ?? { filled: 0, total: 0 }}
        downloads={downloads}
        onCancel={() => controller.closeDialog()}
        onExport={(choice) => void controller.runExport(choice).catch(reportError)}
      />
      <ResetFormDialog
        open={dialog?.kind === "reset"}
        fields={reset?.plan.fields ?? 0}
        locked={reset?.plan.locked ?? 0}
        onAnswer={(yes) => void controller.answerDialog(yes)}
      />
      <FlattenFormDialog
        open={dialog?.kind === "flatten"}
        fields={flatten?.plan.ids.length ?? 0}
        locked={flatten?.plan.locked ?? 0}
        hasSignatureField={flatten?.plan.hasSignatureField ?? false}
        certified={flatten?.certified === true ? { copyTitle: flow.copyTitle() } : undefined}
        onCopy={() => {
          controller.closeDialog();
          void flow.copy();
        }}
        onAnswer={(yes) => void controller.answerDialog(yes)}
      />
      <ImportErrorDialog
        error={failed === undefined ? undefined : { file: failed.file, reason: failed.reason }}
        onClose={() => controller.closeDialog()}
      />
      <SubmitFormDialog
        plan={submit?.plan}
        problem={submit?.problem}
        sending={submit?.sending ?? false}
        onSend={() => void controller.send().catch(reportError)}
        onCancel={() => controller.cancelSubmit()}
        onExport={() => controller.exportFromSubmit()}
      />
    </>
  );
}

/** The question before a save or a close that would drop answers the form refused. */
function InvalidQuestion({ controller }: { controller: FormController }): ReactNode {
  const { asking } = useFormState(controller);
  return <InvalidEntriesDialog question={asking} onAnswer={(yes) => controller.answerEntries(yes)} />;
}

/** The conflict dialog while a change waits for an answer. */
function Question({ controller }: { controller: FormController }): ReactNode {
  const { question } = useFormState(controller);
  const asked = question === undefined ? undefined : { field: question.label, kind: question.kind };
  return <FieldConflictDialog question={asked} onAnswer={(yes) => controller.answer(yes)} />;
}

/** The toolbar, then the banner on a file whose signature forbids filling. */
function FormBar({ controller, saving }: { controller: FormController; saving: { flow: SaveFlow } }): ReactNode {
  const state = useFormState(controller);
  const copy = saving.flow.copyTitle().replace(/…$/, "");
  return (
    <div className="web-form-bar">
      <FormToolbar
        highlight={state.highlight}
        tool={state.tool}
        required={state.fields === undefined ? undefined : requiredCount(state.fields)}
        hasFields={(state.fields?.length ?? 0) > 0}
        attention={state.invalid.length}
      />
      {state.scripts?.report === undefined || state.scripts.dismissed ? null : (
        <div className="web-form-banner">
          <ScriptNotice
            report={state.scripts.report}
            onDetails={() => controller.showScriptDetails(true)}
            onDismiss={() => controller.dismissScripts()}
          />
        </div>
      )}
      <ScriptDetails
        open={state.scripts?.details === true}
        rows={state.scripts?.report?.rows ?? []}
        onClose={() => controller.showScriptDetails(false)}
      />
      {state.banner === undefined ? null : (
        <section className="web-form-banner" aria-label={laterMessage("form.banner")}>
          <Notice
            tone="danger"
            title={laterMessage(state.banner.kind === "certified" ? "form.certified.title" : "form.usageRights.title")}
          >
            {laterMessage(state.banner.kind === "certified" ? "form.certified.body" : "form.usageRights.body", {
              copy,
            })}
          </Notice>
          <Button size={30} onPress={() => void saving.flow.copy()}>
            {saving.flow.copyTitle()}
          </Button>
          <SignatureDetails restrictions={restrictionsOf(state.banner.violations)} />
        </section>
      )}
      {state.xfa === undefined ? null : (
        <div className="web-form-banner">
          <XfaNotice kind={state.xfa} {...(state.xfaUndoable ? { onUndo: () => controller.undoXfaRemoval() } : {})} />
        </div>
      )}
    </div>
  );
}

/**
 * The handlers of Fill & Sign's commands for the document `viewer` shows. Each switches to Fill &
 * Sign first, so the palette's Next field works in any mode, and finds the mode's controller when
 * it runs: the controller is made once the document is open.
 */
export function formActions(viewer: Viewer, modes: ModeRegistry, layout: ShellLayout) {
  const on = (run: (controller: FormController) => void) => () => {
    if (modes.getState().current !== FILL_SIGN) modes.switchTo(FILL_SIGN);
    const controller = controllers.get(viewer);
    if (controller !== undefined) run(controller);
  };
  return {
    "form.focus-next-field": on((c) => c.step(1)),
    "form.focus-previous-field": on((c) => c.step(-1)),
    "form.focus-next-required-field": on((c) => c.nextRequired()),
    "form.focus-next-invalid-field": on((c) => c.nextInvalid()),
    "form.toggle-field-highlight": on((c) => c.toggleHighlight()),
    "form.add-text": on((c) => c.toggleTool("text")),
    "form.add-check": on((c) => c.toggleTool("check")),
    "form.add-date": on((c) => c.toggleTool("date")),
    "sign.add-signature-image": on(() => void signatures.get(viewer)?.open().catch(reportError)),
    "form.import-data": on((c) => void c.importData().catch(reportError)),
    "form.export-data": on((c) => c.exportData()),
    "form.reset-fields": on((c) => void c.resetData().catch(reportError)),
    "form.flatten-fields": on((c) => void c.flattenData().catch(reportError)),
    "view.show-fields-tab": on(() => {
      layout.setRailTab(FIELDS_TAB);
      layout.setRailOpen(true);
    }),
  } as const;
}

/** The form in numbers for the Fields tab: fields, answered, required ones still empty, signature fields. */
function summaryOf(fields: readonly FormField[]) {
  const fillable = fields.filter((f) => f.kind !== "signature" && f.kind !== "pushButton");
  const { filled, total } = requiredCount(fields);
  return {
    fields: fillable.length,
    filled: fillable.filter(isFilled).length,
    required: total - filled,
    signatures: fields.filter((f) => f.kind === "signature").length,
  };
}

/** The Fields tab (P01) while Fill & Sign is the mode; undefined otherwise. */
export function fieldsTab(viewer: Viewer, pageName: (index: number) => string): RailTab | undefined {
  const controller = controllers.get(viewer);
  if (controller === undefined) return undefined;
  return {
    id: FIELDS_TAB,
    label: laterMessage("form.fields"),
    panel: <Fields controller={controller} viewer={viewer} pageName={pageName} />,
  };
}

/** The Fields tab's panel: the form's stops in tab order. */
function Fields({
  controller,
  viewer,
  pageName,
}: {
  controller: FormController;
  viewer: Viewer;
  pageName: (index: number) => string;
}): ReactNode {
  const state = useFormState(controller);
  const page = useSyncExternalStore(
    (listener) => viewer.subscribe(listener),
    () => viewer.getState().currentPage,
  );
  const byId = new Map((state.fields ?? []).map((f) => [f.id, f]));
  const problems = new Map(state.invalid.map((i) => [i.field, i]));
  const rows: FieldRow[] = state.order.flatMap((stop) => {
    const field = byId.get(stop.field);
    if (field === undefined) return [];
    const locked = state.locks.get(field.id);
    const problem = problems.get(field.id);
    return [
      {
        widget: stop.widget,
        field: field.id,
        page: stop.page,
        label: fieldLabel(field),
        filled: isFilled(field),
        required: field.required,
        ...(locked === undefined ? {} : { locked }),
        ...(problem === undefined ? {} : { problem: problem.state }),
      },
    ];
  });
  return (
    <FieldsPanel
      rows={rows}
      note={state.note}
      xfa={state.xfa === "dynamic"}
      summary={summaryOf(state.fields ?? [])}
      onDismissNote={() => controller.dismissNote()}
      current={state.focused}
      page={page}
      pageName={pageName}
      onFocus={(row) => controller.focusStop({ widget: row.widget, field: row.field, page: row.page })}
    />
  );
}

/**
 * The status bar's form note: the field count, which switches to Fill & Sign, and how a signed
 * file saves or that some answers show only while filling (`/NeedAppearances`).
 */
export function FormStatus({ viewer, modes }: { viewer: Viewer; modes: ModeRegistry }): ReactNode {
  const controller = useController(viewer);
  if (controller === undefined) return null;
  return <FormStatusItem controller={controller} modes={modes} />;
}

/** The status-bar item itself, once the controller is there. */
function FormStatusItem({ controller, modes }: { controller: FormController; modes: ModeRegistry }): ReactNode {
  const state = useFormState(controller);
  const count = state.order.length;
  if (state.fields === undefined) return null;
  // A dynamic XFA form has no fields to count: the note names what it needs.
  if (count === 0) {
    return state.xfa === "dynamic" ? (
      <StatusBarItem onPress={() => modes.switchTo(FILL_SIGN)}>{laterMessage("form.xfa.status")}</StatusBarItem>
    ) : null;
  }
  const notes = [
    laterCountMessage(count, { one: "form.status.one", many: "form.status.many" }),
    laterMessage("form.status.order"),
    ...(state.needAppearances ? [laterMessage("form.needAppearances")] : []),
    ...(state.signed ? [laterMessage("form.signed")] : []),
    ...scriptNote(state.scripts),
  ];
  return <StatusBarItem onPress={() => modes.switchTo(FILL_SIGN)}>{notes.join(" · ")}</StatusBarItem>;
}

/** The status bar's note on the form's scripts: how many were handled, and skipped when some were. */
function scriptNote(scripts: FormState["scripts"]): string[] {
  if (scripts === undefined) return [];
  const { handled, skipped } = scripts.counts;
  if (handled + skipped === 0) return [];
  return [
    skipped === 0
      ? laterMessage("form.scripts.status.handled", { count: handled })
      : laterMessage("form.scripts.status.mixed", { handled, skipped }),
  ];
}
