// Form design (Paper P05), registered while a document is open: its toolbar with the banner a
// signature calls for, the conflict dialog, the Fields tab's design view, the inspector and the
// handlers of its commands. It is a tool of Edit, so the mode switcher shows Edit selected. The
// controller does the work; this is what shows it.

import { KEYS } from "@laminapdf/comment/keys";
import {
  type CommandRegistry,
  Inspector,
  type ModeRegistry,
  type RailTab,
  type ShellLayout,
  useStoreState,
} from "@laminapdf/ui";
import {
  DesignFieldsPanel,
  DesignInspector,
  FieldConflictDialog,
  FormDesignToolbar,
  laterMessage,
  registerDesignCommands,
} from "@laminapdf/ui/editing";
import type { Viewer } from "@laminapdf/viewer";
import { type ReactNode, useEffect, useState } from "react";
import type { SaveFlow } from "../../save-flow.ts";
import type { Engine } from "../../session.ts";
import { ConstraintBanner } from "../banner.tsx";
import { formActions } from "../mode.tsx";
import { FormDesignController, reportError } from "./controller.ts";
import { FORM_DESIGN } from "./ids.ts";

/** The Fields tab's id in the rail. */
const FIELDS_TAB = "fields";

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
      toolbar: () => <DesignBar controller={made} saving={saving} />,
      enter: () => made.enter(),
      leave: () => made.leave(),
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
  return controller === undefined ? null : <Question controller={controller} />;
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
  saving,
}: {
  controller: FormDesignController;
  saving: { flow: SaveFlow };
}): ReactNode {
  const tool = useStoreState(controller, (s) => s.tool);
  const snap = useStoreState(controller, (s) => s.snap);
  const count = useStoreState(controller, (s) => s.fields?.length ?? 0);
  const banner = useStoreState(controller, (s) => s.banner);
  const announcement = useStoreState(controller, (s) => s.announcement);
  const hint = laterMessage(tool === undefined ? `form.design.hint.${KEYS}` : "form.design.placing");
  return (
    <div className="web-form-bar">
      <FormDesignToolbar tool={tool} snap={snap} count={count} hint={hint} />
      {/* What the keys did, for a screen reader: a move's new place, a deletion, a placement. */}
      <span className="paper-visually-hidden" role="status">
        {announcement}
      </span>
      {banner === undefined ? null : <ConstraintBanner banner={banner} flow={saving.flow} />}
    </div>
  );
}

/**
 * The handlers of Form design's commands for the document `viewer` shows. Each switches to Form
 * design first, so the palette's Add text field works in any mode, and finds the mode's controller
 * when it runs: the controller is made once the document is open.
 */
function designActions(viewer: Viewer, modes: ModeRegistry) {
  const on = (run: (controller: FormDesignController) => void) => () => {
    if (modes.getState().current !== FORM_DESIGN) modes.switchTo(FORM_DESIGN);
    const controller = controllers.get(viewer);
    if (controller !== undefined) run(controller);
  };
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
    "form-design.rename-field": on((c) => c.focusInspector("name")),
    "form-design.set-field-label": on((c) => c.focusInspector("label")),
    "form-design.move-field": on((c) => c.focusInspector("position")),
    "form-design.duplicate-field": on((c) => void c.duplicate().catch(reportError)),
    "form-design.delete-field": on((c) => void c.deleteSelection().catch(reportError)),
  } as const;
}

/** The handlers of Fill & Sign's commands and Form design's: the two modes work on a form's fields. */
export function fieldActions(viewer: Viewer, modes: ModeRegistry, layout: ShellLayout) {
  return { ...formActions(viewer, modes, layout), ...designActions(viewer, modes) };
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
  return (
    <DesignFieldsPanel
      rows={FormDesignController.rows(state)}
      selected={fields}
      pageName={pageName}
      onSelect={(row, add) => controller.selectRow(row, add)}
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

/** What the inspector holds: one field's settings, or the flags several share. */
function InspectorBody({ controller }: { controller: FormDesignController }): ReactNode {
  const state = useStoreState(controller, (s) => s);
  const count = FormDesignController.selectedFields(state).length;
  if (count === 0) return null;
  const field = FormDesignController.inspected(state);
  const fail = (promise: Promise<void>) => void promise.catch(reportError);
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
      onGeometry={(change) => fail(controller.setGeometry(change))}
      onLock={(lock) => fail(controller.setLock(lock))}
      onDuplicate={() => fail(controller.duplicate())}
      onDelete={() => fail(controller.deleteSelection())}
    />
  );
}
