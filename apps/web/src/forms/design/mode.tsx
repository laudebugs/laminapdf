// Form design (Paper P05, P07), registered while a document is open: its toolbar with the banner a
// signature calls for or the notice of a review of suggested fields, the conflict, Calculation
// order and leaving dialogs, the Fields tab's design or suggestions view, the inspector and the
// handlers of its commands. It is a tool of Edit, so the mode switcher shows
// Edit selected. The controller does the work; this is what shows it.

import { KEYS } from "@laminapdf/comment/keys";
import {
  type CommandRegistry,
  Inspector,
  type ModeRegistry,
  Notice,
  type RailTab,
  type ShellLayout,
  useStoreState,
} from "@laminapdf/ui";
import {
  CalculationOrderDialog,
  DesignFieldsPanel,
  DesignInspector,
  DesignLabelTools,
  DesignTabOrderPanel,
  FieldConflictDialog,
  FormDesignToolbar,
  laterMessage,
  registerDesignCommands,
  SuggestionInspector,
  SuggestionsLeaveDialog,
  SuggestionsPanel,
} from "@laminapdf/ui/editing";
import type { Viewer } from "@laminapdf/viewer";
import { type ReactNode, useEffect, useState } from "react";
import type { SaveFlow } from "../../save-flow.ts";
import type { Engine } from "../../session.ts";
import { ConstraintBanner } from "../banner.tsx";
import { formActions } from "../mode.tsx";
import { FormDesignController, reportError, STATES } from "./controller.ts";
import { FIELDS_TAB, FORM_DESIGN } from "./ids.ts";
import { choiceHints } from "./suggestions.ts";
import { orderName, spokenOf, unlabelled } from "./tabs.ts";

/** Edit mode's id: Form design's parent among the modes. */
const EDIT = "edit";

/** Each viewer's controller, once Form design has registered for it. */
const controllers = new WeakMap<Viewer, FormDesignController>();

/** Props of `FormDesignMode`. */
export interface FormDesignModeProps {
  readonly engine: Engine;
  readonly viewer: Viewer;
  readonly modes: ModeRegistry;
  readonly registry: CommandRegistry;
  readonly layout: ShellLayout;
  readonly flow: SaveFlow;
}

/** Form design, registered while a document is open. */
export function FormDesignMode({ engine, viewer, modes, registry, layout, flow }: FormDesignModeProps): ReactNode {
  const [controller, setController] = useState<FormDesignController | undefined>(undefined);
  // The banner's copy goes through saving as it is now; a new flow keeps the mode and its state.
  const [saving] = useState(() => ({ flow }));
  useEffect(() => {
    saving.flow = flow;
  }, [saving, flow]);
  useEffect(() => {
    const made = new FormDesignController(engine, viewer, layout);
    controllers.set(viewer, made);
    const unregister = modes.register({
      id: FORM_DESIGN,
      parent: EDIT,
      title: laterMessage("command.mode.form-design"),
      label: laterMessage("mode.form-design"),
      icon: "text-field",
      toolbar: () => <DesignBar controller={made} viewer={viewer} saving={saving} />,
      enter: () => made.enter(),
      leave: () => made.leave(),
      canLeave: (resume) => made.canLeave(resume),
    });
    const commands = registerDesignCommands(registry);
    setController(made);
    return () => {
      setController(undefined);
      commands();
      made.leave();
      unregister();
      controllers.delete(viewer);
    };
  }, [engine, viewer, modes, registry, layout, saving]);
  return controller === undefined ? null : (
    <>
      <Question controller={controller} />
      <CalculationOrder controller={controller} />
      <Leaving controller={controller} />
    </>
  );
}

/** The Calculation order dialog while it is open. */
function CalculationOrder({ controller }: { controller: FormDesignController }): ReactNode {
  const state = useStoreState(controller, (s) => s);
  return (
    <CalculationOrderDialog
      fields={FormDesignController.calculated(state)}
      onOrder={(ids) => void controller.setCalculationOrder(ids).catch(reportError)}
      onClose={() => controller.showCalculationOrder(false)}
    />
  );
}

/** The question leaving asks while suggestions aren't reviewed (P07). */
function Leaving({ controller }: { controller: FormDesignController }): ReactNode {
  const leaving = useStoreState(controller, (s) => s.review?.leaving);
  return <SuggestionsLeaveDialog pending={leaving} onAnswer={(yes) => controller.answerLeave(yes)} />;
}

/** The conflict dialog while a change waits for an answer. */
function Question({ controller }: { controller: FormDesignController }): ReactNode {
  const question = useStoreState(controller, (s) => s.question);
  return (
    <FieldConflictDialog
      question={question === undefined ? undefined : { field: question.label, kind: question.kind }}
      onAnswer={(yes) => controller.answer(yes)}
    />
  );
}

/** The toolbar, then the banner a signature calls for. */
function DesignBar({
  controller,
  viewer,
  saving,
}: {
  controller: FormDesignController;
  viewer: Viewer;
  saving: { flow: SaveFlow };
}): ReactNode {
  const tool = useStoreState(controller, (s) => s.tool);
  const snap = useStoreState(controller, (s) => s.snap);
  const count = useStoreState(controller, (s) => s.fields?.length ?? 0);
  const banner = useStoreState(controller, (s) => s.banner);
  const announcement = useStoreState(controller, (s) => s.announcement);
  const tabOrder = useStoreState(controller, (s) => s.tabOrder);
  const missing = useStoreState(controller, (s) => unlabelled(s.fields ?? []).length);
  const review = useStoreState(controller, (s) => s.review);
  // With no suggestion shown, the tally is of the page in view.
  const inView = useStoreState(viewer, (s) => s.currentPage);
  const tally = review === undefined ? undefined : controller.reviewTally(inView);
  // In tab order mode a click picks a stop, so the hint says how, not how the arrow keys move a field.
  const hint = laterMessage(
    tabOrder ? "form.tabs.pick" : tool === undefined ? `form.design.hint.${KEYS}` : "form.design.placing",
  );
  return (
    <div className="web-form-bar">
      <FormDesignToolbar
        tool={tool}
        snap={snap}
        count={count}
        hint={hint}
        tabOrder={tabOrder}
        unlabelled={missing}
        {...(tally === undefined ? {} : { review: { tally } })}
      />
      {/* What the keys did, for a screen reader: a move's new place, a deletion, a placement. */}
      <span className="paper-visually-hidden" role="status">
        {announcement}
      </span>
      {banner === undefined ? null : <ConstraintBanner banner={banner} flow={saving.flow} />}
      {review === undefined ? null : (
        <Notice title={laterMessage("form.suggest.noticeTitle")}>
          {laterMessage("form.suggest.notice")}
          {review.covered ? ` ${laterMessage("form.suggest.covered")}` : ""}
        </Notice>
      )}
    </div>
  );
}

/**
 * The handlers of Form design's commands for the document `viewer` shows. Each switches to Form
 * design first, so the palette's Add text field works in any mode, and finds the mode's controller
 * when it runs: the controller is made once the document is open. A phone gets only Form design on
 * a larger screen, which says why the mode isn't there.
 */
function designActions(viewer: Viewer, modes: ModeRegistry, phone: boolean) {
  if (phone) return { "form-design.on-larger-screen": () => undefined } as const;
  const on = (run: (controller: FormDesignController) => void) => () => {
    if (modes.getState().current !== FORM_DESIGN) modes.switchTo(FORM_DESIGN);
    const controller = controllers.get(viewer);
    if (controller !== undefined) run(controller);
  };
  const reviewing = (run: (controller: FormDesignController) => void) =>
    on((c) => {
      if (c.getState().review === undefined) void c.detect().catch(reportError);
      else run(c);
    });
  return {
    "form-design.open": on(() => undefined),
    "form-design.close-tool": () => modes.switchTo(EDIT),
    "form-design.select": on((c) => c.useTool(undefined)),
    "form-design.add-text-field": on((c) => c.useTool("text")),
    "form-design.add-check-box": on((c) => c.useTool("check")),
    "form-design.add-radio-group": on((c) => c.useTool("radio")),
    "form-design.add-dropdown": on((c) => c.useTool("dropdown")),
    "form-design.add-list-box": on((c) => c.useTool("list")),
    "form-design.add-button": on((c) => c.useTool("button")),
    "form-design.add-signature-field": on((c) => c.useTool("signature")),
    "form-design.add-date-field": on((c) => c.useTool("date")),
    "form-design.toggle-snap": on((c) => c.toggleSnap()),
    "form-design.detect-fields": on((c) => void c.detect().catch(reportError)),
    // Without a review, the review's commands start one: nothing is accepted that wasn't seen.
    "form-design.accept-suggestion": reviewing((c) => void c.accept().catch(reportError)),
    "form-design.reject-suggestion": reviewing((c) => c.reject()),
    "form-design.accept-page-suggestions": reviewing((c) => void c.acceptPage().catch(reportError)),
    "form-design.reject-page-suggestions": reviewing((c) => c.rejectPage()),
    "form-design.group-as-radio-group": reviewing((c) => c.group()),
    "form-design.edit-calculation-order": on((c) => c.showCalculationOrder(true)),
    "form-design.toggle-tab-order": on((c) => c.toggleTabOrder()),
    "form-design.set-tab-order": on((c) => {
      if (!c.getState().tabOrder) c.toggleTabOrder();
      requestAnimationFrame(() => document.querySelector<HTMLElement>(".paper-design-tabs select")?.focus());
    }),
    "form-design.move-tab-stop-up": on((c) => moveSelectedStop(c, -1)),
    "form-design.move-tab-stop-down": on((c) => moveSelectedStop(c, 1)),
    "form-design.use-nearby-text": on((c) => void c.useNearby().catch(reportError)),
    "form-design.focus-next-unlabelled-field": on((c) => c.focusNextUnlabelled()),
    "form-design.rename-field": on((c) => c.focusInspector("name")),
    "form-design.set-field-label": on((c) => c.focusInspector("label")),
    "form-design.move-field": on((c) => c.focusInspector("position")),
    "form-design.duplicate-field": on((c) => void c.duplicate().catch(reportError)),
    "form-design.delete-field": on((c) => void c.deleteSelection().catch(reportError)),
  } as const;
}

/** Moves the selected tab stop one place up (-1) or down (1). */
function moveSelectedStop(controller: FormDesignController, by: -1 | 1): void {
  const state = controller.getState();
  const stops = FormDesignController.tabStops(state).map((s) => s.widget);
  const widget = state.selected.find((w) => stops.includes(w));
  if (widget !== undefined) void controller.moveStop(widget, by).catch(reportError);
}

/** The handlers of Fill & Sign's commands and Form design's: the two modes work on a form's fields. */
export function fieldActions(viewer: Viewer, modes: ModeRegistry, layout: ShellLayout, phone: boolean) {
  return { ...formActions(viewer, modes, layout), ...designActions(viewer, modes, phone) };
}

/** The Fields tab (P05) while Form design is the mode; undefined otherwise. */
export function designFieldsTab(viewer: Viewer, pageName: (index: number) => string): RailTab | undefined {
  const controller = controllers.get(viewer);
  if (controller === undefined) return undefined;
  return {
    id: FIELDS_TAB,
    label: laterMessage("form.fields"),
    panel: <Rows controller={controller} pageName={pageName} />,
  };
}

/** The design view's rows, synced with the page's selection. */
function Rows({
  controller,
  pageName,
}: {
  controller: FormDesignController;
  pageName: (index: number) => string;
}): ReactNode {
  const state = useStoreState(controller, (s) => s);
  const fields = new Set(FormDesignController.selectedFields(state).map((f) => f.id));
  const review = state.review;
  if (review !== undefined) {
    const rows = FormDesignController.suggestionRows(state);
    return (
      <SuggestionsPanel
        rows={rows}
        running={review.running}
        current={review.current}
        chosen={new Set(review.chosen)}
        hints={choiceHints(review.items).map((run) => ({
          ids: run.map((s) => s.id),
          titles: run.map((s) => s.label ?? s.name),
        }))}
        pageName={pageName}
        onSelect={(id, add) => controller.selectSuggestion(id, add)}
        onAccept={(id) => void controller.accept(id).catch(reportError)}
        onReject={(id) => controller.reject(id)}
        onRestore={(id) => controller.restore(id)}
        onGroup={(ids) => controller.group(ids)}
      />
    );
  }
  if (state.tabOrder) {
    const stops = FormDesignController.tabStops(state);
    return (
      <DesignTabOrderPanel
        page={state.tabPage}
        pageName={pageName(state.tabPage)}
        order={orderName(state.tabs?.tabs)}
        stops={stops}
        selected={state.selected.find((w) => stops.some((s) => s.widget === w))}
        structureOff={state.tagged ? undefined : laterMessage("form.tabs.structureOff")}
        structureOnly={state.pdfua ? laterMessage("form.tabs.structureOnly") : undefined}
        onOrder={(order) => void controller.setTabs(order).catch(reportError)}
        onMove={(widget, by) => void controller.moveStop(widget, by).catch(reportError)}
        onSelect={(widget) => controller.selectStop(widget)}
      />
    );
  }
  return (
    <DesignFieldsPanel
      rows={FormDesignController.rows(state)}
      selected={fields}
      pageName={pageName}
      onSelect={(row, add) => controller.selectRow(row, add)}
      onDetect={() => void controller.detect().catch(reportError)}
    />
  );
}

/** The inspector for the fields Form design has selected, while the shell's layout holds it. */
export function FormDesignInspectorView({ viewer, layout }: { viewer: Viewer; layout: ShellLayout }): ReactNode {
  const controller = controllers.get(viewer);
  if (controller === undefined) return null;
  return (
    <Inspector layout={layout} label={laterMessage("form.design.inspector")} onDeselect={() => controller.escape()}>
      <InspectorBody controller={controller} />
    </Inspector>
  );
}

/** The inspector in tab order mode: the selected field's label and tab stop (P06). */
function LabelBody({ controller }: { controller: FormDesignController }): ReactNode {
  const state = useStoreState(controller, (s) => s);
  const [field] = FormDesignController.selectedFields(state);
  if (field === undefined) return null;
  const stops = FormDesignController.tabStops(state);
  const stop = stops.findIndex((s) => state.selected.includes(s.widget)) + 1;
  const kind = laterMessage(`form.design.kind.${field.kind}`);
  const fail = (promise: Promise<void>) => void promise.catch(reportError);
  return (
    <div className="paper-comment-inspector paper-content-inspector paper-design-inspector">
      <header className="paper-comment-inspector-head">
        <h2 className="paper-comment-inspector-title">{field.name}</h2>
        <p className="paper-comment-inspector-context">
          {laterMessage("form.design.context", { page: state.tabPage + 1, type: kind })}
        </p>
      </header>
      <DesignLabelTools
        label={field.tooltip ?? ""}
        spoken={spokenOf(field, kind, STATES)}
        nearby={state.nearby}
        stop={Math.max(1, stop)}
        stops={stops.length}
        structureOnly={state.pdfua}
        tagged={state.tagged}
        tagNew={state.tagNew}
        unlabelled={unlabelled(state.fields ?? []).length}
        onLabel={(label) => fail(controller.setLabel(label))}
        onStop={(n) => fail(controller.setStop(n))}
        onTagNew={(on) => controller.setTagNew(on)}
        onNextUnlabelled={() => controller.focusNextUnlabelled()}
      />
    </div>
  );
}

/** What the inspector holds: one field's settings, or the flags several share. */
function InspectorBody({ controller }: { controller: FormDesignController }): ReactNode {
  const state = useStoreState(controller, (s) => s);
  const count = FormDesignController.selectedFields(state).length;
  const suggestion = FormDesignController.currentSuggestion(state);
  if (count === 0 && suggestion !== undefined) {
    return (
      <SuggestionInspector
        suggestion={suggestion}
        nameError={state.review?.nameError}
        onKind={(type) => controller.editSuggestion({ type })}
        onName={(name) => controller.editSuggestion({ name })}
        onLabel={(tooltip) => controller.editSuggestion({ tooltip })}
        onPattern={(pattern) => controller.editSuggestion({ pattern })}
        onAccept={() => void controller.accept().catch(reportError)}
        onReject={() => controller.reject()}
        onNext={() => controller.next()}
      />
    );
  }
  if (count === 0) return null;
  const field = FormDesignController.inspected(state);
  const fail = (promise: Promise<void>) => void promise.catch(reportError);
  if (state.tabOrder && field !== undefined) return <LabelBody controller={controller} />;
  return (
    <DesignInspector
      {...(field === undefined ? { shared: FormDesignController.shared(state) } : { field })}
      count={count}
      nameError={state.nameError}
      onName={(name) => fail(controller.rename(name))}
      onLabel={(label) => fail(controller.setLabel(label))}
      onOptions={(options) => fail(controller.setOptions(options))}
      onEditable={(on) => fail(controller.setFlag("edit", on))}
      onMultiline={(on) => fail(controller.setFlag("multiline", on))}
      onRequired={(on) => fail(controller.setFlag("required", on))}
      onReadOnly={(on) => fail(controller.setFlag("readOnly", on))}
      behaviour={FormDesignController.behaviour(state)}
      behaviourDisabled={state.pdfa ? laterMessage("form.design.pdfa") : undefined}
      onFormat={(format) => fail(controller.setBehaviour({ format }))}
      onValidate={(validate) => fail(controller.setBehaviour({ validate }))}
      onCalculate={(calculate) => fail(controller.setBehaviour({ calculate }))}
      onCalculationOrder={() => controller.showCalculationOrder(true)}
      onGeometry={(change) => fail(controller.setGeometry(change))}
      onLock={(lock) => fail(controller.setLock(lock))}
      onPrinted={(print) => fail(controller.setPrinted(print))}
      printDisabled={state.pdfa ? laterMessage("form.design.printPdfa") : undefined}
      onCaption={(caption) => fail(controller.setCaption(caption))}
      onSeed={(seed) => fail(controller.setSeed(seed))}
      onDuplicate={() => fail(controller.duplicate())}
      onDelete={() => fail(controller.deleteSelection())}
    />
  );
}
