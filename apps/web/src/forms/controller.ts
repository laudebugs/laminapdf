// Fill & Sign (Paper P01): the form layer over the open document, the order Tab visits its fields
// in, and what a signature lets change. The controller reads the form through the document's
// worker, gives the layer its fields with what each may do, applies each field visit as one
// `setFieldValue` step, and keeps the state the toolbar, the Fields tab and the status bar show.
//
// What a signature allows comes from one `wouldViolate` probe over every fillable field, made on
// entering the mode (filling a field changes no signature, so later edits read only the values):
// a certification that permits no change (DocMDP P1) or usage rights that don't cover filling
// guard every field, so the first change asks; a FieldMDP lock or a signature field's `/Lock`
// locks the fields it names, which draw read-only and ask before any change.

import { pdfNow } from "@laminapdf/comment/ops";
import { pointOn } from "@laminapdf/comment/page-points";
import { type EndReason, TextEditor } from "@laminapdf/comment/text-editor";
import type { TextContext, TextEdit, TextNow } from "@laminapdf/comment/text-session";
import type { FieldBehaviour, FieldValue, FormField, FormScript, Op, SubmitRequest } from "@laminapdf/sdk";
import type { Platform, ToastQueue } from "@laminapdf/ui";
import {
  type ExportChoice,
  type FieldsNote,
  type FlatFormTool,
  type LaterMessageId,
  laterCountMessage,
  laterList,
  laterMessage,
  type ScriptReport,
  type SubmitPlan,
  type SubmitProblem,
  type XfaNoticeKind,
} from "@laminapdf/ui/editing";
import {
  type CALC_FUNCTIONS,
  type EntryVerdict,
  externalLink,
  type FieldAccess,
  type FormImportPlan,
  FormLayer,
  SEPARATORS,
  type Viewer,
  type ViewerClient,
} from "@laminapdf/viewer";
import { networkMonitor } from "../network/page-feed.ts";
import { laminaSansBlob } from "../pdf-font.ts";
import type { Engine } from "../session.ts";
import {
  type ActionStep,
  hideOps,
  moveTarget,
  PressGate,
  plain,
  planActions,
  problemOf,
  refusalOf,
  refusedPlan,
  submitPlan,
} from "./actions.ts";
import { Checks } from "./checks.ts";
import { ConflictGate } from "./conflict.ts";
import {
  exportCounts,
  type FlattenPlan,
  importMessage,
  importNote,
  importNothing,
  keepFilledJson,
  keepFilledXfdf,
  planFlatten,
  planReset,
  type ResetPlan,
} from "./data-rules.ts";
import { flatStampOp, flatTextEdit, flatTextFinished, localeDate, needsGlyphFallback } from "./flat-tools.ts";
import { pageFrame } from "./page-frame.ts";
import { type EntryPurpose, setEntryGate } from "./pending.ts";
import {
  accessFrom,
  type FormBanner,
  fieldLabel,
  hasSignedSignature,
  isFilled,
  probeOps,
  stopIndex,
  type TabStop,
  tabStops,
  xfaNotice,
} from "./rules.ts";
import { countScripts, reportOf } from "./scripts.ts";
import { TextCopy } from "./text-copy.ts";
import { entryProblem } from "./validation.ts";
import { xfaChoice } from "./xfa-limits.ts";

/** A change waiting for the person's answer: the conflict dialog. */
interface FormQuestion {
  readonly label: string;
  readonly kind: "certified" | "locked";
}

/** The Form data dialog open now, if any. */
type FormDialog =
  | { readonly kind: "export"; readonly counts: { readonly filled: number; readonly total: number } }
  | { readonly kind: "reset"; readonly plan: ResetPlan }
  | { readonly kind: "flatten"; readonly plan: FlattenPlan; readonly certified: boolean }
  | { readonly kind: "import-error"; readonly file: string; readonly reason: string };

/** The submit dialog's state: what the button would send, and how the last try went. */
interface SubmitState {
  readonly plan: SubmitPlan;
  readonly problem: SubmitProblem | undefined;
  readonly sending: boolean;
}

/** What the controller needs of the app around it. */
export interface FormHost {
  readonly platform: Platform;
  readonly toasts: ToastQueue;
  /** The open file's name. */
  readonly fileName: () => string;
}

/** What Fill & Sign shows. */
export interface FormState {
  /** The fields as last read; undefined until they are. */
  readonly fields: readonly FormField[] | undefined;
  /** The stops Tab visits, across pages. */
  readonly order: readonly TabStop[];
  /** Each locked field's reason, by field ID. */
  readonly locks: ReadonlyMap<string, string>;
  readonly highlight: boolean;
  /** The active flat-form placement tool, if any. */
  readonly tool: FlatFormTool | undefined;
  /** The field focused now. */
  readonly focused: string | undefined;
  /** The widget of it focused now: a field can have several, and the stepper counts by widget. */
  readonly focusedWidget: string | undefined;
  readonly banner: FormBanner | undefined;
  /** A signature allows filling: the status bar says how saving keeps it valid. */
  readonly signed: boolean;
  readonly question: FormQuestion | undefined;
  readonly needAppearances: boolean;
  /** The Form data dialog open now. */
  readonly dialog: FormDialog | undefined;
  /** What the last import left to say in the Fields tab. */
  readonly note: FieldsNote | undefined;
  /** The notice for a form with an XFA part (E8 plan §2.4); undefined when it has none. */
  readonly xfa: XfaNoticeKind | undefined;
  /** Whether the notice's Undo still takes the removal back: the removal is the newest step. */
  readonly xfaUndoable: boolean;
  /** The submit confirmation open now: nothing is sent while it is only asking. */
  readonly submit: SubmitState | undefined;
  /** The fields whose last entry the form refused, in tab order: their answers are not kept. */
  readonly invalid: readonly InvalidEntry[];
  /** The question before a save or a close that would drop them. */
  readonly asking: { readonly names: readonly string[]; readonly purpose: EntryPurpose } | undefined;
  /** What the form's scripts come to; undefined until they are read. */
  readonly scripts: ScriptState | undefined;
}

/** A field whose last entry was refused. */
export interface InvalidEntry {
  readonly field: string;
  readonly label: string;
  /** What to enter instead, as the message under the field says it. */
  readonly message: string;
  /** The Fields tab's word: "Check date". */
  readonly state: string;
}

/** The form's scripts as the notice, its panel and the status bar tell them. */
interface ScriptState {
  readonly counts: { readonly handled: number; readonly skipped: number };
  /** The notice's report; undefined when every script is handled, which has no notice. */
  readonly report: ScriptReport | undefined;
  /** The notice was dismissed. */
  readonly dismissed: boolean;
  /** The Details panel is open. */
  readonly details: boolean;
}

/** The calculation functions the library names, and the caption each gets. */
type CalcFunction = (typeof CALC_FUNCTIONS)[number];
const CALCULATED = {
  sum: "form.calculated.sum",
  average: "form.calculated.average",
  product: "form.calculated.product",
  minimum: "form.calculated.minimum",
  maximum: "form.calculated.maximum",
} as const satisfies Record<CalcFunction, LaterMessageId>;

/** The op that takes a form's XFA part out; a first change to a static XFA form carries it. */
const REMOVE_XFA = { op: "removeXfa", args: {} } as Op;

/** The history of the open document's edit session. */
type EditHistory = ReturnType<Viewer["edits"]["getState"]>["history"];

/** The first element in `container` that takes the focus, if any. */
function firstFocusable(container: Element | null): HTMLElement | undefined {
  return (
    container?.querySelector<HTMLElement>("button:not([disabled]), [href], input, select, textarea, [tabindex]") ??
    undefined
  );
}

/** Fill & Sign's controller for one viewer. */
export class FormController {
  readonly #engine: Engine;
  readonly #viewer: Viewer;
  #client: ViewerClient | undefined;
  #layer: FormLayer | undefined;
  #editor: TextEditor | undefined;
  #state: FormState = {
    fields: undefined,
    order: [],
    locks: new Map(),
    highlight: true,
    tool: undefined,
    focused: undefined,
    focusedWidget: undefined,
    banner: undefined,
    signed: false,
    question: undefined,
    needAppearances: false,
    dialog: undefined,
    note: undefined,
    xfa: undefined,
    xfaUndoable: false,
    submit: undefined,
    invalid: [],
    asking: undefined,
    scripts: undefined,
  };
  /** What each text field's helper calls do, as last read. */
  #behaviours: Record<string, FieldBehaviour> = {};
  /** The refused entries by field ID, until they are fixed, put back or dropped. */
  readonly #problems = new Map<string, InvalidEntry>();
  /** The Fields tab's word for each refusal the layer was told of, by field ID. */
  readonly #words = new Map<string, string>();
  /** Checks in flight: a save, a close or a send waits for the ones a click on it ended. */
  readonly #checking = new Checks();
  /** The answer the question about refused entries waits for. */
  #answerEntries: ((yes: boolean) => void) | undefined;
  /** The scripts were read: once is enough, they change with no edit. */
  #scriptsRead: Promise<void> | undefined;
  /** The history the step that removed the XFA part made, while it is the newest. */
  #xfaMade: EditHistory | undefined;
  /** The reader took the XFA part out once: the notice says so while it stays out. */
  #xfaRemoved = false;
  /** A fill that takes the XFA part out is applying. */
  #xfaApplying = false;
  /** The reader asked to remove the XFA part and was refused: later fills leave it in. */
  #xfaRefused = false;
  /** The file's limits keep the XFA part, which the person was told once. */
  #xfaNoted = false;
  readonly #listeners = new Set<() => void>();
  #stops: (() => void)[] = [];
  #current = false;
  /** What changes to a signed file ask, and what the person agreed. */
  readonly #conflicts = new ConflictGate({
    planner: () => this.#client,
    onQuestion: (question) => this.#set({ question }),
    onBanner: (banner) => this.#set({ banner }),
    hasBanner: () => this.#state.banner !== undefined,
  });
  /** What each field may do, from the probe made on entering the mode. */
  #access = new Map<string, FieldAccess>();
  /** What the file's limits forbid, as the fields were last read under. */
  #forbidden: readonly string[] = [];
  /** Each page's tab order, read on entering the mode: filling a field doesn't change it. */
  #orders = new Map<number, readonly { readonly widget: string; readonly field: string }[]>();
  /** The newest read, so an older one finishing late is dropped. */
  #reading = 0;
  /** The widget focused now: a field may have several, each its own stop. */
  /**
   * The document moved into a copy that lays out text: a field's new appearance draws its value
   * in the field's font, which the base module leaves out. Started on entering the mode.
   */
  readonly #textCopy = new TextCopy(() => this.#client, true);

  /** The send the open submit dialog asks about; its request is what Send makes. */
  #sending:
    | {
        readonly request: SubmitRequest | undefined;
        readonly done: () => void;
        /** Cancels the request in flight, if Send was pressed. */
        readonly abort: AbortController;
      }
    | undefined;
  /** Counts presses: a new press ends the chain of the one before it. */
  readonly #presses = new PressGate();
  /** Resolves when the reset question a button asked is answered. */
  #resetAsked: (() => void) | undefined;

  readonly #host: FormHost;
  /** What the flatten the dialog asks about would break, shown in the banner once it is agreed. */
  #flattenViolations: Awaited<ReturnType<ViewerClient["wouldViolate"]>> = [];

  constructor(engine: Engine, viewer: Viewer, host: FormHost) {
    this.#engine = engine;
    this.#viewer = viewer;
    this.#host = host;
  }

  getState(): FormState {
    return this.#state;
  }

  subscribe(listener: () => void): () => void {
    this.#listeners.add(listener);
    return () => this.#listeners.delete(listener);
  }

  /** Reads the fields without showing them: the status bar's note outside the mode. */
  async peek(): Promise<void> {
    const { client } = await this.#engine.view();
    this.#client = client;
    await this.#read();
  }

  /** Fill & Sign became the mode: the layer, the keys, the form and what the signatures allow. */
  enter(): void {
    if (this.#current) return;
    this.#current = true;
    void this.#engine.view().then(({ client }) => {
      if (!this.#current || this.#layer !== undefined) return;
      this.#client = client;
      this.#attach();
    }, reportError);
  }

  /** Another mode took over: the layer goes, the state stays for the status bar. */
  leave(): void {
    this.#current = false;
    this.#editor?.end("away");
    for (const stop of this.#stops.splice(0)) stop();
    this.#layer = undefined;
    this.#editor = undefined;
    this.#viewer.element.classList.remove("lamina-form-placing");
    this.#conflicts.cancel();
    this.cancelSubmit();
    this.#answerReset();
    // The entries the form refused were in the layer's controls, which are gone with it.
    this.#problems.clear();
    this.#answerEntries?.(true);
    this.#set({
      tool: undefined,
      focused: undefined,
      focusedWidget: undefined,
      question: undefined,
      dialog: undefined,
      invalid: [],
      asking: undefined,
    });
  }

  /** The text-laying copy every value is drawn in, started once; a copy that fails is tried again. */
  #prepare(): Promise<void> {
    return this.#textCopy.ready();
  }

  #attach(): void {
    const layer = new FormLayer(this.#viewer, {
      words: {
        noChoice: laterMessage("form.noChoice"),
        readOnly: laterMessage("form.readOnly"),
        calculated: ({ function: how, fields }) =>
          laterMessage(CALCULATED[how as CalcFunction] ?? CALCULATED.sum, { fields: laterList(fields) }),
      },
      check: (field, text) => this.#check(field, text),
      onProblem: (field, message) => this.#problem(field, message),
      onCommit: (field, value) => void this.#checking.track(this.#commit(field, value).catch(reportError)),
      guard: (field) => this.#guard(field),
      onFocus: (field, widget) => {
        this.#set({ focused: field.id, focusedWidget: widget.id });
      },
      onEnter: (field, widget) => this.#stepFrom({ widget: widget.id, field: field.id }, 1),
      onEscape: () => this.#viewer.element.focus({ preventScroll: true }),
      onPress: (field) => void this.press(field).catch(reportError),
    });
    layer.setHighlight(this.#state.highlight);
    this.#layer = layer;
    const editor = new TextEditor(
      this.#viewer,
      {
        ended: (edit, now, reason) => this.#finishFlatText(edit, now, reason),
        changed: () => undefined,
        inInspector: () => false,
      },
      {
        name: () => laterMessage("form.text.label"),
        placeholder: laterMessage("textbox.placeholder"),
        start: laterMessage("textbox.handle.start"),
        end: laterMessage("textbox.handle.end"),
        knee: laterMessage("textbox.handle.knee"),
        point: laterMessage("textbox.handle.point"),
      },
    );
    this.#editor = editor;
    const element = this.#viewer.element;
    const key = (event: KeyboardEvent) => this.#key(event);
    const escapeKey = (event: KeyboardEvent) => this.#escapeTool(event);
    const press = (event: PointerEvent) => this.#press(event);
    element.addEventListener("keydown", key, { capture: true });
    document.addEventListener("keydown", escapeKey);
    element.addEventListener("pointerdown", press);
    this.#stops = [
      this.#viewer.addLayer(layer),
      this.#viewer.addLayer(editor),
      () => layer.destroy(),
      () => editor.destroy(),
      () => element.removeEventListener("keydown", key, { capture: true }),
      () => document.removeEventListener("keydown", escapeKey),
      () => element.removeEventListener("pointerdown", press),
      // An edit redraws the pages it touched with new appearances: read the values again.
      this.#viewer.on("invalidate", () => void this.#read()),
      this.#viewer.edits.subscribe(() => this.#followSession()),
      setEntryGate(this.#viewer, (purpose) => this.confirmInvalid(purpose)),
    ];
    void this.#probe();
    // The person reads the form while the copy opens; a copy that fails is tried at the first
    // commit again, whose failure the edit session reports.
    void this.#prepare().catch(reportError);
  }

  /** Reads the fields and each page's tab order, then what the signatures allow, and shows them. */
  async #probe(): Promise<void> {
    const client = this.#client;
    if (client === undefined) return;
    try {
      const { fields } = await client.formFields();
      const pages = [...new Set(fields.flatMap((f) => f.widgets.map((w) => w.page)).filter((p) => p !== undefined))];
      const orders = await Promise.all(
        pages.map(async (page) => [page, (await client.tabOrder(page)).widgets] as const),
      );
      this.#orders = new Map(orders);
      const { access, locks, banner } = accessFrom(fields, await client.wouldViolate(probeOps(fields)));
      this.#access = access;
      this.#set({
        locks,
        banner,
        signed: fields.some((f) => f.kind === "signature" && f.signed) && banner === undefined,
      });
      await this.#read();
      // Listing the scripts scans every action in the file, which a remote file must not pay for on opening:
      // only a form has a notice, and only entering Fill & Sign asks.
      if (fields.length > 0) void this.#readScripts();
    } catch (error) {
      reportError(error);
    }
  }

  /** Reads the form's scripts once: the notice, its panel and the status bar tell what they come to. */
  #readScripts(): Promise<void> {
    this.#scriptsRead ??= this.#client?.formScripts().then(
      (scripts: FormScript[]) =>
        this.#set({
          scripts: { counts: countScripts(scripts), report: reportOf(scripts), dismissed: false, details: false },
        }),
      (error: unknown) => {
        this.#scriptsRead = undefined;
        reportError(error);
      },
    );
    return this.#scriptsRead ?? Promise.resolve();
  }

  /** Reads the fields as they are now and shows them: after an edit, only the values change. */
  async #read(): Promise<void> {
    const client = this.#client;
    if (client === undefined) return;
    const reading = ++this.#reading;
    try {
      const [form, behaviours, shown] = await Promise.all([
        client.formFields(),
        client.formBehaviours().catch(reportedAs({})),
        client.formShown().catch(reportedAs({})),
      ]);
      if (reading !== this.#reading) return;
      this.#behaviours = behaviours;
      const access = this.#accessNow(form.fields);
      const part = form.hasXfa ? await client.xfa() : undefined;
      // A signature holds the XFA part: a signed field, or the save planner's word that removing
      // it (a document change) would break one, as a certification or usage rights do.
      const held =
        part?.kind === "static" &&
        (hasSignedSignature(form.fields) || (await client.wouldViolate([REMOVE_XFA])).length > 0);
      if (reading !== this.#reading) return;
      this.#layer?.setForm(form.fields, access, { behaviours, shown });
      this.#set({
        fields: form.fields,
        order: tabStops(form.fields, this.#orders.size > 0 ? this.#orders : pagesOf(form.fields)),
        needAppearances: form.needAppearances,
        xfa: xfaNotice(part?.kind, held, this.#xfaRemoved),
      });
    } catch (error) {
      reportError(error);
    }
  }

  /**
   * How each of `fields` may be changed now: as the read before found, open once the person agreed
   * to a certification's question, and read only while the file's limits forbid filling it in
   * (bit 9), until the permissions password lifts them.
   */
  #accessNow(fields: readonly FormField[]): Map<string, FieldAccess> {
    const access = new Map(this.#access);
    if (this.#conflicts.agreed)
      for (const [id, a] of access) if (a.kind === "guarded") access.set(id, { kind: "open" });
    if (this.#viewer.edits.getState().forbidden.includes("fill"))
      for (const field of fields) access.set(field.id, { kind: "read-only" });
    return access;
  }

  /** One field visit's value, as one undo step. */
  async #commit(field: FormField, value: FieldValue): Promise<void> {
    const op = { op: "setFieldValue", args: { field: field.id, value } } as Op;
    // A read already on its way has the value from before this change: it is dropped, and the
    // edit's own redraw reads again.
    this.#reading += 1;
    await this.#prepare();
    await this.#applyFilling([op], laterMessage("form.step", { field: fieldLabel(field) }));
  }

  /**
   * Applies the ops that change answers as one undo step. The first change to a static XFA form
   * carries `removeXfa` in the same step, so Acrobat shows the answers too (E8 plan §2.4); a
   * signed file keeps its XFA part, and the notice says so.
   */
  async #applyFilling(ops: Op[], label: string): Promise<void> {
    const { edits } = this.#viewer;
    // Decided before the first await: a second fill made while this one applies must not carry
    // `removeXfa` too, which would be refused once the part is gone.
    // Taking the XFA part out changes the form's structure (bit 4): not where the limits forbid
    // that, which the person is told once.
    const { remove: removing, note } = xfaChoice({
      xfa: this.#state.xfa,
      applying: this.#xfaApplying,
      refused: this.#xfaRefused,
      forbidsEdit: edits.forbids([REMOVE_XFA]) !== undefined,
      noted: this.#xfaNoted,
    });
    if (note) {
      this.#xfaNoted = true;
      this.#host.toasts.add({ message: laterMessage("form.xfa.kept") });
    }
    if (!removing) {
      await edits.apply(ops, label);
      return;
    }
    this.#xfaApplying = true;
    try {
      try {
        await edits.apply([REMOVE_XFA, ...ops], label);
      } catch {
        // The XFA part couldn't go: treat the form as held from now on, and keep the answer with
        // the part left in. Only this retry's failure, if any, reaches the caller.
        this.#xfaRefused = true;
        await edits.apply(ops, label);
        return;
      }
      this.#xfaRemoved = true;
      this.#xfaMade = edits.getState().history;
      // Read before the flag drops: until the read shows the part gone, a fill made now would
      // carry `removeXfa` against a part that isn't there.
      await this.#read();
      this.#followHistory();
    } finally {
      this.#xfaApplying = false;
    }
  }

  /**
   * After the edit session changed: the notice's Undo takes the removal back only while it is the
   * newest step, and once the permissions password lifts the file's limits the fields open again
   * (the read sets their access).
   */
  #followSession(): void {
    this.#followHistory();
    const { forbidden } = this.#viewer.edits.getState();
    if (forbidden === this.#forbidden) return;
    this.#forbidden = forbidden;
    void this.#read();
  }

  /** Whether the notice's Undo still acts on the step that removed the XFA part. */
  #followHistory(): void {
    const undoable = this.#xfaMade !== undefined && this.#viewer.edits.getState().history === this.#xfaMade;
    if (undoable !== this.#state.xfaUndoable) this.#set({ xfaUndoable: undoable });
  }

  /** The notice's Undo: takes the change that removed the XFA part back, while it is the newest. */
  undoXfaRemoval(): void {
    const { edits } = this.#viewer;
    if (this.#xfaMade === undefined || edits.getState().history !== this.#xfaMade) return;
    // The notice's button goes with the removal: the focus moves to the toolbar, not to the page.
    void edits.undo().then(() => firstFocusable(document.querySelector(".paper-form-toolbar"))?.focus());
  }

  /**
   * Asks the person before a guarded or locked field's first change (P01's conflict dialog). Once
   * they agree to change a certified file, no field asks again; the banner stays, naming the
   * certification the changes break.
   */
  #guard(field: FormField): Promise<boolean> {
    if (this.#conflicts.agreed && !this.#state.locks.has(field.id)) return Promise.resolve(true);
    const kind = this.#state.locks.has(field.id) ? "locked" : "certified";
    return this.#conflicts.ask(fieldLabel(field), kind);
  }

  /** The conflict dialog's answer: Apply anyway (`yes`) or Cancel. */
  answer(yes: boolean): void {
    this.#conflicts.answer(yes);
  }

  /**
   * Tab and Shift Tab inside a field move through the form's order, across pages. Past the last
   * field the focus goes to the status bar, before the first to the Fill & Sign toolbar: never
   * round to the start, so the form is no keyboard trap (WCAG 2.1.2).
   */
  #key(event: KeyboardEvent): void {
    if (event.key !== "Tab" || event.altKey || event.ctrlKey || event.metaKey) return;
    const target = event.target;
    if (!(target instanceof HTMLElement)) return;
    const control = target.closest<HTMLElement>("[data-widget-id]");
    const widget = control?.dataset.widgetId;
    const field = control?.dataset.fieldId;
    if (widget === undefined || field === undefined) return;
    const step = event.shiftKey ? -1 : 1;
    if (this.#stepFrom({ widget, field }, step)) {
      event.preventDefault();
      return;
    }
    const out =
      step === 1
        ? firstFocusable(document.querySelector(".paper-reader-status"))
        : firstFocusable(document.querySelector(".paper-form-toolbar"));
    // Nothing to move to there (a phone hides the status bar): the browser moves the focus on.
    if (out === undefined || !out.checkVisibility()) return;
    event.preventDefault();
    out.focus();
  }

  /**
   * The stop of `at` in the tab order: its widget's, else its field's (a radio group is one
   * stop, whichever of its buttons has the focus).
   */
  #indexOf(at: { readonly widget: string | undefined; readonly field: string }): number {
    return stopIndex(this.#state.order, at);
  }

  /** Moves from `at`'s stop by `step` stops; false when there is none that way. */
  #stepFrom(at: { readonly widget: string | undefined; readonly field: string }, step: 1 | -1): boolean {
    const next = this.#state.order[this.#indexOf(at) + step];
    if (next === undefined) return false;
    this.#focus(next);
    return true;
  }

  /** Focuses `stop`, turning to its page first when it isn't shown. */
  #focus(stop: TabStop): void {
    if (this.#layer?.focusWidget(stop.widget) !== true) {
      this.#viewer.goToPage(stop.page, { anchor: "center" });
      this.#layer?.focusWidget(stop.widget);
    }
    this.#set({ focused: stop.field, focusedWidget: stop.widget });
  }

  /** Focuses the field of `stop` (a Fields-tab row). */
  focusStop(stop: TabStop): void {
    this.#focus(stop);
  }

  /** Next field or previous field, from the focused one (the first or last when none is). */
  step(step: 1 | -1): void {
    const order = this.#state.order;
    const { focused } = this.#state;
    if (focused !== undefined && this.#stepFrom({ widget: this.#state.focusedWidget, field: focused }, step)) return;
    const end = order[step === 1 ? 0 : order.length - 1];
    if (focused === undefined && end !== undefined) this.#focus(end);
  }

  /** The next empty required field after the focused one, round to the start. */
  nextRequired(): void {
    const { order, fields, focused } = this.#state;
    if (fields === undefined) return;
    const byId = new Map(fields.map((f) => [f.id, f]));
    const start = focused === undefined ? -1 : this.#indexOf({ widget: this.#state.focusedWidget, field: focused });
    for (let i = 1; i <= order.length; i++) {
      const stop = order[(start + i + order.length) % order.length];
      const field = stop === undefined ? undefined : byId.get(stop.field);
      if (stop !== undefined && field?.required === true && !isFilled(field)) {
        this.#focus(stop);
        return;
      }
    }
  }

  // Formats, ranges and refused entries (Paper P02).

  /**
   * Whether `text` is an answer `field` takes, asked of the library when a visit to the field ends:
   * its format and range decide, and a refusal is worded for the field's own format. Nothing runs.
   */
  #check(field: FormField, text: string): Promise<EntryVerdict> {
    const client = this.#client;
    if (client === undefined) return Promise.resolve({ ok: true, value: text, shown: text });
    const done = client.validateField(field.id, text).then((check): EntryVerdict => {
      // A value that isn't refused comes without `refused` (absent, or null from the worker).
      if (!check.refused) return { ok: true, value: check.value ?? text, shown: check.shown };
      const said = entryProblem(this.#behaviours[field.id], check.refused === "range" ? "range" : "format", SEPARATORS);
      this.#words.set(field.id, said.state);
      return { ok: false, message: said.message };
    });
    return this.#checking.track(done);
  }

  /** The layer told: `field`'s entry was refused (`message`), or is valid again or was put back. */
  #problem(field: FormField, message: string | undefined): void {
    if (message === undefined) this.#problems.delete(field.id);
    else {
      const state = this.#words.get(field.id) ?? laterMessage("form.state.check.value");
      this.#problems.set(field.id, { field: field.id, label: fieldLabel(field), message, state });
    }
    this.#showInvalid();
  }

  /** The refused entries, in the form's tab order, for the toolbar's count and the Fields tab. */
  #showInvalid(): void {
    const order = new Map(this.#state.order.map((stop, i) => [stop.field, i]));
    const invalid = [...this.#problems.values()].sort(
      (a, b) => (order.get(a.field) ?? Number.MAX_SAFE_INTEGER) - (order.get(b.field) ?? Number.MAX_SAFE_INTEGER),
    );
    this.#set({ invalid });
  }

  /** The next field whose entry was refused after the focused one, round to the start (the palette's walk). */
  nextInvalid(): void {
    const { order, invalid, focused } = this.#state;
    if (invalid.length === 0) {
      this.#host.toasts.add({ message: laterMessage("form.unavailable.invalid") });
      return;
    }
    const bad = new Set(invalid.map((i) => i.field));
    const start = focused === undefined ? -1 : this.#indexOf({ widget: this.#state.focusedWidget, field: focused });
    for (let i = 1; i <= order.length; i++) {
      const stop = order[(start + i + order.length) % order.length];
      if (stop !== undefined && bad.has(stop.field)) {
        this.#focus(stop);
        return;
      }
    }
  }

  /**
   * Before a save, a copy or closing the file: whether to go on without the answers the form refused,
   * which were never kept. The person is asked; Go to field leaves everything as it is and focuses the
   * first of them. Resolves true at once when there are none.
   */
  async confirmInvalid(purpose: EntryPurpose): Promise<boolean> {
    // A click on Save ended a visit to a field a moment ago: its check may still be out.
    await this.#checking.settled();
    const { invalid } = this.#state;
    if (invalid.length === 0) return true;
    this.#answerEntries?.(false);
    this.#set({ asking: { names: invalid.map((i) => i.label), purpose } });
    return new Promise((resolve) => {
      this.#answerEntries = resolve;
    });
  }

  /** The question's answer: go on without the refused answers (`yes`), or go to the first of them. */
  answerEntries(yes: boolean): void {
    const answer = this.#answerEntries;
    this.#answerEntries = undefined;
    const first = this.#state.invalid[0];
    this.#set({ asking: undefined });
    if (yes) {
      this.#layer?.discardProblems();
      this.#problems.clear();
      this.#showInvalid();
    } else if (first !== undefined) {
      const stop = this.#state.order.find((s) => s.field === first.field);
      if (stop !== undefined) this.#focusWhenClear(stop);
    }
    answer?.(yes);
  }

  /**
   * Focuses `stop` once the question has left the page: the dialog gives the focus back to what had it
   * when it closes, which would take it from the field.
   */
  #focusWhenClear(stop: TabStop): void {
    // At most a second of frames: a dialog that never leaves doesn't hold the focus back for good.
    let frames = 60;
    const go = () => {
      if (frames-- > 0 && document.querySelector('[role="alertdialog"], [data-exiting]') !== null) {
        requestAnimationFrame(go);
      } else this.#focus(stop);
    };
    requestAnimationFrame(go);
  }

  /** The script notice's Dismiss notice. */
  dismissScripts(): void {
    const { scripts } = this.#state;
    if (scripts !== undefined) this.#set({ scripts: { ...scripts, dismissed: true } });
  }

  /** The script notice's Details: opens or closes the panel. */
  showScriptDetails(details: boolean): void {
    const { scripts } = this.#state;
    if (scripts !== undefined) this.#set({ scripts: { ...scripts, details } });
  }

  /** Highlight fields: the tint on or off. */
  toggleHighlight(): void {
    const highlight = !this.#state.highlight;
    this.#layer?.setHighlight(highlight);
    this.#set({ highlight });
  }

  /** Toggles one of the flat-form placement tools (Text, Check, Date). */
  toggleTool(tool: FlatFormTool): void {
    this.#editor?.end("away");
    this.#setTool(this.#state.tool === tool ? undefined : tool);
  }

  #setTool(tool: FlatFormTool | undefined): void {
    this.#viewer.element.classList.toggle("lamina-form-placing", tool !== undefined);
    this.#set({ tool });
  }

  /** Places a flat-form text box, tick or today's date where the page was clicked. */
  #press(event: PointerEvent): void {
    const tool = this.#state.tool;
    if (tool === undefined || event.button !== 0) return;
    if (this.#editor?.busy === true) return;
    const target = event.target instanceof Element ? event.target : null;
    if (target?.closest(".lamina-form-field, .lamina-form-push") !== null) return;
    const at = pointOn(this.#viewer, this.#engine, event);
    if (at === undefined) return;
    event.preventDefault();
    if (tool === "text") {
      this.#editor?.open(flatTextEdit(at.page, [at.x, at.y]));
      return;
    }
    void this.#placeStamp(tool, at.page, [at.x, at.y]).catch(reportError);
  }

  /** Puts down the active flat-form tool on Escape, even when focus is on the toolbar or body. */
  #escapeTool(event: KeyboardEvent): void {
    if (event.key !== "Escape" || this.#state.tool === undefined) return;
    if (this.#editor?.busy === true || this.#state.question !== undefined) return;
    this.#setTool(undefined);
    event.preventDefault();
  }

  /** Commits a finished flat-form Text box as one undo step. */
  async #finishFlatText(edit: TextEdit, now: TextNow, reason: EndReason): Promise<void> {
    if (reason === "escape") this.#viewer.element.focus({ preventScroll: true });
    const context = await this.#placementContext(edit.page, needsGlyphFallback(now.text));
    const made = context === undefined ? undefined : flatTextFinished(edit, now, context);
    if (made === undefined) return;
    await this.#applyFlatOp(made.ops, made.label);
  }

  /** Commits a Check or Date placement immediately as one undo step. */
  async #placeStamp(
    tool: Exclude<FlatFormTool, "text">,
    page: number,
    point: readonly [number, number],
  ): Promise<void> {
    const created = new Date();
    const needFallback = tool === "check" || needsGlyphFallback([[{ text: localeDate(created) }]]);
    const context = await this.#placementContext(page, needFallback, created);
    if (context === undefined) return;
    const made = flatStampOp(tool, page, point, context);
    await this.#applyFlatOp(made.ops, made.label);
  }

  /** What a signature image placed on `page` needs: its frame and ID, as every placement does. */
  placementFor(page: number): Promise<TextContext | undefined> {
    return this.#placementContext(page, false);
  }

  /** Whether saving `ops` would break a signature: the probe a placement reads, never a block. */
  async wouldViolate(ops: Op[]): Promise<Awaited<ReturnType<ViewerClient["wouldViolate"]>>> {
    const client = this.#client ?? (await this.#engine.view()).client;
    return client.wouldViolate(ops);
  }

  /** Applies `ops` as one undo step, after asking when saving them would break a signature. */
  placeOps(ops: Op[], label: string): Promise<boolean> {
    return this.#applyFlatOp(ops, label);
  }

  /** Checks signature constraints on a flat-form `addAnnot` op, asks on conflict, then applies it. */
  async #applyFlatOp(ops: Op[], label: string): Promise<boolean> {
    if (!(await this.#confirmOps(ops, label))) return false;
    await this.#prepare();
    await this.#viewer.edits.apply(ops, label);
    return true;
  }

  /** Whether `ops` may go ahead: asks when saving them would break a signature (see `ConflictGate`). */
  #confirmOps(ops: Op[], label: string): Promise<boolean> {
    return this.#conflicts.confirm(ops, label);
  }

  /** Page frame, page ID and (when needed) bundled fallback font for a flat-form placement. */
  async #placementContext(
    page: number,
    needFallback: boolean,
    created: Date = new Date(),
  ): Promise<TextContext | undefined> {
    const at = await pageFrame(this.#engine, page);
    if (at === undefined) return undefined;
    const fallback = needFallback ? await laminaSansBlob(this.#viewer, this.#engine) : undefined;
    return { pageId: at.id, toUser: (pt) => at.toUser(pt), rotation: at.rotation, fallback, created };
  }

  // Form data: import, export, reset and flatten.

  /** Form data reads the form as it is now: false, with a toast, when the file has none. */
  #form(): readonly FormField[] | undefined {
    const fields = this.#state.fields;
    if (fields === undefined || fields.length === 0) {
      this.#host.toasts.add({ message: laterMessage("form.data.noForm") });
      return undefined;
    }
    return fields;
  }

  // Push buttons: the reader runs the safe actions of a pressed button, names the rest, and sends a
  // form only after the person confirms that one send (E8 plan §2.3).

  /**
   * A push button was pressed: its click actions run in order. A reset and a submit wait for the
   * person's answer before the next one starts; a script, a launch, an import and an action on
   * another file are named and not run.
   */
  async press(field: FormField): Promise<void> {
    const client = this.#client;
    if (client === undefined) return;
    // A question a pressed button asked is dropped by the next press, and so is its chain.
    const mine = this.#presses.begin();
    this.cancelSubmit();
    this.#answerReset();
    const actions = await client.formActions(field.id);
    for (const step of planActions(actions)) {
      if (!this.#presses.isCurrent(mine)) return;
      const submitted = step.kind === "submit" ? actions[step.index]?.action : undefined;
      const more = await this.#run(field, step, submitted?.type === "submitForm" ? submitted.url : "", mine);
      // A link or a mail address opens another program and can't be waited for: it ends the chain.
      if (!more) return;
    }
  }

  /** Runs one step of a press. */
  async #run(field: FormField, step: ActionStep, address: string, mine: number): Promise<boolean> {
    switch (step.kind) {
      case "page": {
        const { pageCount } = this.#viewer.getState();
        if (step.index === undefined || step.index >= pageCount) {
          this.#host.toasts.add({ message: laterMessage("form.action.noPage") });
          return true;
        }
        this.#viewer.goToPage(step.index, { anchor: "top" });
        return true;
      }
      case "move": {
        const { currentPage, pageCount } = this.#viewer.getState();
        this.#viewer.goToPage(moveTarget(step.to, currentPage, pageCount), { anchor: "top" });
        return true;
      }
      case "link": {
        const link = externalLink(step.url);
        if (link.kind === "refused") {
          this.#host.toasts.add({ message: laterMessage("form.action.address", { url: step.url }) });
        } else {
          // The same confirmation a link in the page asks: it names the address first.
          this.#engine.confirmExternalLink(link);
        }
        return false;
      }
      case "reset":
        await this.#resetFields(step.fields, mine);
        return true;
      case "hide":
        if (this.#presses.isCurrent(mine)) await this.#hide(step.targets, step.hide);
        return true;
      case "submit":
        return this.#submit(field, step.index, address, mine);
      default:
        this.#host.toasts.add({ message: notRunMessage(step) });
        return true;
    }
  }

  /** A button's reset: the Form data reset's question over the fields it names. */
  async #resetFields(ids: readonly string[], mine: number): Promise<void> {
    const fields = this.#form();
    if (fields === undefined) return;
    const named = new Set(ids);
    const plan = planReset(
      fields.filter((f) => named.has(f.id)),
      this.#state.locks,
    );
    if (plan.ops.length === 0) {
      this.#host.toasts.add({ message: laterMessage("form.reset.done") });
      return;
    }
    if (!(await this.#confirmOps(plan.ops, laterMessage("form.reset.step"))) || !this.#presses.isCurrent(mine)) return;
    this.#answerReset();
    const answered = new Promise<void>((resolve) => {
      this.#resetAsked = resolve;
    });
    this.#set({ dialog: { kind: "reset", plan } });
    await answered;
  }

  /** A button's Hide: each field's widgets and each annotation named are hidden or shown, as one step. */
  async #hide(targets: Parameters<typeof hideOps>[0], hide: boolean): Promise<void> {
    const client = this.#client;
    if (client === undefined) return;
    const wanted = new Set(targets.flatMap((t) => ("annotation" in t ? [t.annotation] : [])));
    const flags = new Map<string, number>();
    for (let page = 0; wanted.size > flags.size && page < this.#viewer.getState().pageCount; page++) {
      for (const annot of await client.pageAnnotations(page))
        if (wanted.has(annot.id)) flags.set(annot.id, annot.flags);
    }
    const ops = hideOps(targets, hide, (id) => flags.get(id), pdfNow());
    if (ops.length === 0) return;
    await this.#applyFlatOp(ops, laterMessage(hide ? "form.action.hide.step" : "form.action.show.step"));
  }

  /**
   * A button's SubmitForm: builds the request without sending it, then asks. A `mailto:` address
   * opens the mail app (after the link question every link asks) with no answers. The dialog stays
   * until the person sends or cancels, and a send that fails keeps it open to retry or export.
   */
  async #submit(field: FormField, index: number, address: string, mine: number): Promise<boolean> {
    const client = this.#client;
    if (client === undefined) return false;
    const button = field.tooltip ?? field.name;
    // The click on Send ended a visit: its check, and the edit that follows, finish before the request is built.
    await this.#checking.settled();
    if (!this.#presses.isCurrent(mine)) return false;
    let request: SubmitRequest | undefined;
    let plan: SubmitPlan;
    let problem: SubmitProblem | undefined;
    try {
      request = await client.submitRequest(field.id, index);
      plan = submitPlan(button, request);
    } catch (error) {
      problem = refusalOf(error);
      if (problem === undefined) throw error;
      plan = refusedPlan(button, address);
    }
    // A later press came while the request was built: its dialog is not this one's to close.
    if (!this.#presses.isCurrent(mine)) return false;
    plan = { ...plan, invalid: this.#state.invalid.map((i) => plain(i.label)) };
    if (request?.target === "mail") {
      const link = externalLink(request.url);
      if (link.kind === "open") this.#engine.confirmExternalLink(link);
      this.#host.toasts.add({ message: laterMessage("form.submit.mail") });
      return false;
    }
    this.cancelSubmit();
    const closed = new Promise<void>((resolve) => {
      this.#sending = { request, done: resolve, abort: new AbortController() };
    });
    this.#set({ submit: { plan, problem, sending: false } });
    await closed;
    return true;
  }

  /** The submit dialog's Send: the one request it describes, made now. */
  async send(): Promise<void> {
    const held = this.#sending;
    const submit = this.#state.submit;
    const request = held?.request;
    if (held === undefined || submit === undefined || request === undefined || submit.sending) return;
    this.#set({ submit: { ...submit, problem: undefined, sending: true } });
    const { platform } = this.#host;
    let result: Awaited<ReturnType<Platform["submitForm"]>>;
    try {
      result = await platform.submitForm(
        { url: request.url, method: request.method, contentType: request.contentType, body: request.body },
        {
          signal: held.abort.signal,
          // The network indicator lists the request with its host, as the platform starts it and
          // not before: a send it refuses leaves no trace.
          onRequest: (url) => networkMonitor.formSending(Date.now(), url),
        },
      );
    } catch (error) {
      reportError(error);
      result = { sent: false, reason: "unreachable", mayHaveSent: true };
    }
    // The person cancelled, or pressed another button, while it was out: nothing reopens.
    if (this.#sending !== held) return;
    const problem = problemOf(result, platform.capabilities.canSubmitWithoutCors);
    if (problem !== undefined) {
      this.#set({ submit: { ...submit, problem, sending: false } });
      return;
    }
    this.cancelSubmit();
    this.#host.toasts.add({ message: laterMessage("form.submit.done", { host: submit.plan.to.host }) });
  }

  /** Don't send, Close or Escape: nothing more leaves the device, and a request in flight is stopped. */
  cancelSubmit(): void {
    const held = this.#sending;
    this.#sending = undefined;
    if (this.#state.submit !== undefined) this.#set({ submit: undefined });
    held?.abort.abort();
    held?.done();
  }

  /** Answers (as no) the reset question a button asked, so its chain ends. */
  #answerReset(): void {
    const asked = this.#resetAsked;
    this.#resetAsked = undefined;
    asked?.();
  }

  /** The submit dialog's Export form data…: closes it and opens the export dialog. */
  exportFromSubmit(): void {
    this.cancelSubmit();
    this.exportData();
  }

  /** Form data ▸ Import: picks a file, reads what it would change and applies that as one step. */
  async importData(): Promise<void> {
    const client = this.#client;
    if (client === undefined || this.#form() === undefined) return;
    const [picked] = await this.#host.platform.openFiles({ multiple: false, accept: "any" });
    if (picked === undefined) return;
    // A value being typed commits first, so the plan compares with the form as it is.
    await this.#prepare();
    const file = picked.name;
    let plan: FormImportPlan;
    try {
      const bytes = new Uint8Array(await picked.read(0, picked.size));
      plan = await client.planFormImport(bytes);
    } catch (error) {
      this.#set({
        dialog: { kind: "import-error", file, reason: error instanceof Error ? error.message : String(error) },
      });
      return;
    }
    const { ops } = plan;
    if (ops.length === 0) {
      // Nothing to change: the notice says why, in the Fields tab, beside the rows it would have changed.
      this.#set({ note: importNothing(file, plan) });
      return;
    }
    if (!(await this.#confirmOps(ops, file))) return;
    await this.#prepare();
    await this.#applyFilling(ops, laterMessage("form.import.step"));
    // Undo takes the import back only while it is the newest step, never a later edit.
    const { edits } = this.#viewer;
    const made = edits.getState().history;
    this.#host.toasts.add({
      message: importMessage(plan),
      action: {
        label: laterMessage("form.import.undo"),
        onPress: () => {
          if (edits.getState().history === made) void edits.undo();
        },
      },
    });
    this.#set({ note: importNote(file, plan) });
  }

  /** Form data ▸ Export: opens the export dialog. */
  exportData(): void {
    const fields = this.#form();
    if (fields !== undefined) this.#set({ dialog: { kind: "export", counts: exportCounts(fields) } });
  }

  /** The export dialog's Export…: reads the answers in the format and saves them as a separate file. */
  async runExport(choice: ExportChoice): Promise<void> {
    const client = this.#client;
    this.#set({ dialog: undefined });
    const save = this.#host.platform.saveExport;
    if (client === undefined || save === undefined) return;
    let bytes = await client.exportFormData(choice.format, this.#host.fileName());
    if (choice.filledOnly) bytes = this.#onlyFilled(bytes, choice.format);
    const saved = await save.call(
      this.#host.platform,
      new Blob([bytes as BlobPart], { type: mimeOf(choice.format) }),
      choice.name,
    );
    if (saved.saved) this.#host.toasts.add({ message: laterMessage("form.export.done", { name: saved.name }) });
  }

  /** `bytes` with the fields that have no answer left out; FDF, which can't be cut here, keeps them all. */
  #onlyFilled(bytes: Uint8Array, format: ExportChoice["format"]): Uint8Array {
    if (format === "json") return keepFilledJson(bytes);
    if (format === "xfdf") {
      return keepFilledXfdf(bytes, (xml) => new DOMParser().parseFromString(xml, "application/xml"));
    }
    return bytes;
  }

  /** Form data ▸ Reset form: asks, then gives every unlocked field its default as one step. */
  async resetData(): Promise<void> {
    const fields = this.#form();
    if (fields === undefined) return;
    const plan = planReset(fields, this.#state.locks);
    if (plan.ops.length === 0) {
      this.#host.toasts.add({ message: laterMessage("form.reset.done") });
      return;
    }
    // A certified file asks first, before the reset dialog, as a first change to a field does.
    if (!(await this.#confirmOps(plan.ops, laterMessage("form.reset.step")))) return;
    this.#set({ dialog: { kind: "reset", plan } });
  }

  /** Form data ▸ Flatten form: the dialog, which on a certified file is also the conflict question. */
  async flattenData(): Promise<void> {
    const fields = this.#form();
    const client = this.#client;
    if (fields === undefined || client === undefined) return;
    const plan = planFlatten(fields, this.#state.locks);
    if (plan.op === undefined) {
      this.#host.toasts.add({ message: laterMessage("form.flatten.allLocked") });
      return;
    }
    const violations = this.#conflicts.agreed ? [] : await client.wouldViolate([plan.op]);
    this.#set({ dialog: { kind: "flatten", plan, certified: violations.length > 0 } });
    this.#flattenViolations = violations;
  }

  /** A Form data dialog was answered: `yes` does what it asked, anything else closes it. */
  async answerDialog(yes: boolean): Promise<void> {
    const dialog = this.#state.dialog;
    this.#set({ dialog: undefined });
    try {
      await this.#doDialog(yes, dialog);
    } finally {
      this.#answerReset();
    }
  }

  async #doDialog(yes: boolean, dialog: FormState["dialog"]): Promise<void> {
    if (!yes || dialog === undefined) return;
    try {
      await this.#prepare();
      if (dialog.kind === "reset") {
        await this.#applyFilling(dialog.plan.ops, laterMessage("form.reset.step"));
        this.#host.toasts.add({ message: laterMessage("form.reset.done") });
      } else if (dialog.kind === "flatten" && dialog.plan.op !== undefined) {
        // The person agreed: the banner names what saving now breaks.
        if (dialog.certified) this.#conflicts.showBanner(this.#flattenViolations);
        await this.#viewer.edits.apply([dialog.plan.op], laterMessage("form.flatten.step"));
        this.#host.toasts.add({
          message: laterCountMessage(dialog.plan.ids.length, {
            one: "form.flatten.done.one",
            many: "form.flatten.done.many",
          }),
        });
      }
    } catch (error) {
      reportError(error);
    }
  }

  /** Closes the Form data dialog without doing anything. */
  closeDialog(): void {
    this.#set({ dialog: undefined });
  }

  /** The Fields tab's import notice was dismissed. */
  dismissNote(): void {
    this.#set({ note: undefined });
  }

  #set(change: Partial<FormState>): void {
    this.#state = { ...this.#state, ...change };
    for (const listener of [...this.#listeners]) listener();
  }
}

/** What a step the reader doesn't run says, where the person clicked. */
function notRunMessage(step: Extract<ActionStep, { kind: "not-run" }>): string {
  switch (step.why) {
    case "javaScript":
      return laterMessage("form.action.javascript");
    case "launch":
      return laterMessage("form.action.launch");
    case "importData":
      return laterMessage("form.action.importData");
    case "otherFile":
      return laterMessage("form.action.otherFile");
    default:
      return laterMessage("form.action.other", { name: step.name ?? "" });
  }
}

/** The media type of a form data file in `format`. */
function mimeOf(format: ExportChoice["format"]): string {
  if (format === "json") return "application/json";
  return format === "xfdf" ? "application/vnd.adobe.xfdf" : "application/vnd.fdf";
}

/** Each page's widgets in the order the page lists them: the tab order before it is read. */
function pagesOf(fields: readonly FormField[]): Map<number, { widget: string; field: string }[]> {
  const pages = new Map<number, { widget: string; field: string }[]>();
  for (const field of fields) {
    for (const widget of field.widgets) {
      if (widget.page === undefined) continue;
      const list = pages.get(widget.page) ?? [];
      list.push({ widget: widget.id, field: field.id });
      pages.set(widget.page, list);
    }
  }
  return pages;
}

/** A `catch` handler that says the failure in the console and answers `fallback`. */
function reportedAs<T>(fallback: T): (error: unknown) => T {
  return (error) => {
    reportError(error);
    return fallback;
  };
}

/** Says a Fill & Sign call failed, in the console: the edit session's own toasts say why an edit did. */
export function reportError(error: unknown): void {
  console.error("Fill & Sign failed", error);
}
