// Form design (Paper P05): the layer over the open document's fields, the field tools, and what
// the inspector, the Fields tab and the keys change. Each user action is one op list applied as
// one undo step (`createField`, `moveWidget`, `updateFieldDef`, `renameField`, `deleteField`).
//
// On a file a signature protects, saving the change would break it, so before an op goes in the
// save planner is asked (`wouldViolate`): a certification or a lock the op breaks opens the
// conflict dialog, naming the field; Apply anyway keeps the change and shows the banner. Entering
// the mode changes nothing and asks nothing. The text copy the new appearances need is made when
// the first change is, not on entering, so opening the mode reads only the fields.

import type { FieldBehaviour, FormField, Op, TabOrder } from "@laminapdf/sdk";
import type { ShellLayout } from "@laminapdf/ui";
import {
  type CalculatedField,
  type DesignBehaviourView,
  type DesignFieldView,
  type DesignGeometry,
  type DesignLock,
  type DesignOption,
  type DesignRow,
  type DesignSeed,
  type DesignTabStop,
  type DesignTool,
  laterCountMessage,
  laterMessage,
  type SuggestionKind,
  type SuggestionRow,
  type SuggestionView,
  suggestionTag,
} from "@laminapdf/ui/editing";
import {
  type DesignBadge,
  type DesignChange,
  type DesignDraw,
  type DesignRect,
  FormDesignLayer,
  insidePage,
  type SuggestionMark,
  type Viewer,
  type ViewerClient,
} from "@laminapdf/viewer";
import type { Engine } from "../../session.ts";
import { ConflictGate, type ConflictQuestion } from "../conflict.ts";
import { pageFrame } from "../page-frame.ts";
import { setEntryGate } from "../pending.ts";
import { accessFrom, type FormBanner, probeOps } from "../rules.ts";
import { TextCopy } from "../text-copy.ts";
import { type BehaviourChange, behaviourOp, behaviourView, calculatedRows, changePart } from "./behaviour.ts";
import { Burst } from "./burst.ts";
import { FIELDS_TAB, FORM_DESIGN_INSPECTOR } from "./ids.ts";
import {
  baseName,
  copiedRect,
  copyName,
  copyOp,
  createOp,
  defaultSize,
  deleteLabel,
  designItems,
  designRows,
  type FieldWords,
  FLAGS,
  flagLabel,
  flagsWith,
  freeName,
  inspectorField,
  kindOf,
  lockOp,
  moveLabel,
  nameProblem,
  optionsOp,
  type Place,
  seedOp,
  sharedFlags,
  stillThere,
  updateOp,
  userRect,
  widgetRects,
} from "./rules.ts";
import { acceptOp, fromDetected, grouped, restored, type Suggestion, tally } from "./suggestions.ts";
import { badgesOf, movedBy, nearbyText, nextUnlabelled, pickedOrder, placedAt, stopsOf, tabOp } from "./tabs.ts";

/** The review of suggested fields (P07), while one is on. */
export interface Review {
  /** Detection is running on this many pages; undefined once it is done. */
  readonly running: number | undefined;
  /** The suggestions of every page, page by page in the detector's order. */
  readonly items: readonly Suggestion[];
  /** The suggestion the inspector shows. */
  readonly current: string | undefined;
  /** The suggestions chosen, for Group as one radio group. */
  readonly chosen: readonly string[];
  /** The form had fields, so detection skipped the areas they cover. */
  readonly covered: boolean;
  /** What is wrong with the name last typed for the current suggestion. */
  readonly nameError: string | undefined;
  /** Leaving waits for an answer: this many suggestions aren't reviewed. */
  readonly leaving: number | undefined;
}

/** What Form design shows. */
export interface DesignState {
  /** The fields as last read; undefined until they are. */
  readonly fields: readonly FormField[] | undefined;
  /** Each locked field's reason, by field ID. */
  readonly locks: ReadonlyMap<string, string>;
  /** The widgets selected, by ID. */
  readonly selected: readonly string[];
  /** The field tool in hand; undefined when Select is. */
  readonly tool: DesignTool | undefined;
  readonly snap: boolean;
  /** Why a signature asks before the changes, once the person agreed. */
  readonly banner: FormBanner | undefined;
  readonly question: ConflictQuestion | undefined;
  /** What a person who can't see the page should hear: a key move's new place, a deletion. */
  readonly announcement: string;
  /** What is wrong with the name last typed for the selected field. */
  readonly nameError: string | undefined;
  /** The text fields' and dropdowns' behaviours by field ID; undefined until read. */
  readonly behaviours: Readonly<Record<string, FieldBehaviour>> | undefined;
  /** The calculated fields' IDs in the order they run. */
  readonly calculations: readonly string[];
  /** The file claims PDF/A, which allows no format, validation or calculation. */
  readonly pdfa: boolean;
  /** The file claims PDF/UA, whose pages must follow the document structure (ISO 14289-1 §7.18.3). */
  readonly pdfua: boolean;
  /** The Calculation order dialog is open. */
  readonly ordering: boolean;
  /** Tab order mode is on (P06). */
  readonly tabOrder: boolean;
  /** The 0-based page whose tab order the list shows. */
  readonly tabPage: number;
  /** That page's tab order as last read. */
  readonly tabs: TabOrder | undefined;
  /** The widgets clicked so far in this run of clicks, in order. */
  readonly picked: readonly string[];
  /** The file is tagged. */
  readonly tagged: boolean;
  /** New fields get a `Form` element in a tagged file. */
  readonly tagNew: boolean;
  /** The text nearest the selected field, for Use nearby text. */
  readonly nearby: string | undefined;
  /** The review of suggested fields, while one is on. */
  readonly review: Review | undefined;
}

/** The words the rules and the layer carry, from the catalogue. */
const WORDS: FieldWords = {
  option: (n) => laterMessage("form.design.option", { n }),
  button: laterMessage("form.design.tool.button"),
  kind: (kind) => laterMessage(`form.design.kind.${kind}`),
  signed: laterMessage("form.design.signed"),
  step: (id, values) => laterMessage(`form.design.step.${id}`, values),
};

/** The words of a field's state, from the catalogue. */
export const STATES = {
  checked: laterMessage("form.tabs.state.checked"),
  notChecked: laterMessage("form.tabs.state.notChecked"),
  blank: laterMessage("form.tabs.state.blank"),
};

/** The spot in the inspector a command moves the focus to. */
export type DesignFocus = "name" | "label" | "position";

/** Form design's controller for one viewer. */
/** What `read` gives, or `fallback` (with the error reported) when it fails. */
async function orElse<T, F>(read: Promise<T>, fallback: F): Promise<T | F> {
  try {
    return await read;
  } catch (error) {
    reportError(error);
    return fallback;
  }
}

export class FormDesignController {
  readonly #engine: Engine;
  readonly #viewer: Viewer;
  readonly #layout: ShellLayout;
  #client: ViewerClient | undefined;
  #layer: FormDesignLayer | undefined;
  #state: DesignState = {
    fields: undefined,
    locks: new Map(),
    selected: [],
    tool: undefined,
    snap: true,
    banner: undefined,
    question: undefined,
    nameError: undefined,
    announcement: "",
    behaviours: undefined,
    calculations: [],
    pdfa: false,
    pdfua: false,
    ordering: false,
    tabOrder: false,
    tabPage: 0,
    tabs: undefined,
    picked: [],
    tagged: false,
    tagNew: true,
    nearby: undefined,
    review: undefined,
  };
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
  /** Key moves not yet made: a burst of presses is one step, made when they stop. */
  readonly #burst = new Burst((places, ask) => this.#make(places, ask));
  /** Edits this controller is applying: a history change while none is, is somebody else's. */
  #applying = 0;
  /** The history as last seen, to tell a change made elsewhere. */
  #seen: unknown;
  /** The field about to be read was made by a key: it takes the focus once it is there. */
  #focusNew = false;
  /** The first read of the fields and what signatures allow: a change waits for it. */
  #probing: Promise<void> | undefined;
  /** The newest read, so an older one finishing late is dropped. */
  #reading = 0;
  /** The text copy the new appearances are drawn in, made at the first change. */
  readonly #textCopy = new TextCopy(() => this.#client, false);
  /** The name of a field just made: selected once it is read. */
  #select: string | undefined;
  /**
   * The suggestions accepted in this review, each with the ID of the field it made, so an undo puts
   * them back and a redo takes them again, while a rename keeps them accepted.
   */
  readonly #made = new Map<string, string | undefined>();
  /** Goes on with the switch away that waits for the leaving question's answer. */
  #resume: (() => void) | undefined;
  /** The newest detection, so one started again drops the older one's results. */
  #detecting = 0;

  constructor(engine: Engine, viewer: Viewer, layout: ShellLayout) {
    this.#engine = engine;
    this.#viewer = viewer;
    this.#layout = layout;
  }

  getState(): DesignState {
    return this.#state;
  }

  subscribe(listener: () => void): () => void {
    this.#listeners.add(listener);
    return () => this.#listeners.delete(listener);
  }

  /** Form design became the mode: the layer, the keys and the fields. */
  enter(): void {
    if (this.#current) return;
    this.#current = true;
    void this.#engine.view().then(({ client }) => {
      if (!this.#current || this.#layer !== undefined) return;
      this.#client = client;
      this.#attach();
    }, reportError);
  }

  /** Another mode took over: the layer goes. */
  leave(): void {
    this.#current = false;
    for (const stop of this.#stops.splice(0)) stop();
    this.#layer = undefined;
    this.#viewer.element.classList.remove("lamina-design-placing");
    // Moves waiting are made if nothing needs asking, and dropped if something does: a question
    // asked now would have no dialog to show it.
    void this.#burst.flush(false).catch(reportError);
    this.#conflicts.cancel();
    this.#endReview();
    this.#set({
      tool: undefined,
      selected: [],
      question: undefined,
      nameError: undefined,
      ordering: false,
      tabOrder: false,
      picked: [],
    });
    if (this.#layout.getState().inspector?.id === FORM_DESIGN_INSPECTOR) this.#layout.closeInspector();
  }

  #attach(): void {
    const layer = new FormDesignLayer(this.#viewer, {
      words: {
        selected: laterMessage("form.design.selected"),
        locked: laterMessage("form.design.locked"),
        size: (width, height) => laterMessage("form.design.size", { width, height }),
        moved: (name, x, y, width, height) => laterMessage("form.design.moved", { name, x, y, width, height }),
        ghost: (x, y) => laterMessage("form.design.ghost", { x, y }),
        ghostAt: (x, y) => laterMessage("form.design.ghostAt", { x, y }),
      },
      onSelect: (widgets) => this.#selected(widgets),
      onChange: (changes, source) => void this.#moved(changes, source).catch(reportError),
      onAnnounce: (text) => this.#set({ announcement: text }),
      onDraw: (draw) => void this.#drawn(draw).catch(reportError),
      onDelete: () => void this.deleteSelection().catch(reportError),
      onEscape: () => this.escape(),
      onPick: (widget) => void this.#pick(widget).catch(reportError),
      onSuggestion: (id, add) => this.selectSuggestion(id, add),
      onSuggestionReject: (id) => this.reject(id),
    });
    layer.setSnap(this.#state.snap);
    if (this.#state.tabOrder) layer.setTabOrder(this.#badges());
    const tool = this.#state.tool;
    layer.setPlacing(tool !== undefined, tool === undefined ? undefined : defaultSize(tool));
    this.#layer = layer;
    const onKey = (event: KeyboardEvent) => this.#escapeTool(event);
    document.addEventListener("keydown", onKey);
    this.#conflicts.cancel();
    this.#set({ question: undefined });
    this.#seen = this.#viewer.edits.getState().history;
    this.#stops = [
      this.#viewer.addLayer(layer),
      // Saving, copying and closing settle the key moves waiting first.
      setEntryGate(this.#viewer, async () => {
        await this.#burst.flush();
        return true;
      }),
      // An undo or another edit made elsewhere takes the ground from under moves not yet made.
      this.#viewer.edits.subscribe(() => this.#historyChanged()),
      () => layer.destroy(),
      () => document.removeEventListener("keydown", onKey),
      // An edit redraws the pages it touched: read the fields again.
      this.#viewer.on("invalidate", () => void this.#read()),
    ];
    this.#probing = this.#probe();
  }

  /** The history changed: when this controller didn't do it, the key moves waiting are dropped and the page shows the file. */
  #historyChanged(): void {
    const history = this.#viewer.edits.getState().history;
    const foreign = this.#applying === 0 && history !== this.#seen && this.#burst.size > 0;
    this.#seen = history;
    if (!foreign) return;
    this.#burst.drop();
    void this.#read();
  }

  /** What the signatures allow, then the fields: the banner a certification that permits no change calls for. */
  async #probe(): Promise<void> {
    const client = this.#client;
    if (client === undefined) return;
    try {
      const { fields } = await client.formFields();
      const { locks, banner } = accessFrom(fields, await client.wouldViolate(probeOps(fields)));
      // A file whose metadata or structure can't be read still shows its fields.
      const metadata = await orElse(client.metadata(), undefined);
      const pdfa = metadata?.pdfa !== undefined;
      const pdfua = metadata?.pdfua !== undefined;
      const tagged = (await orElse(client.structure(), undefined))?.tagged ?? false;
      this.#set({ locks, banner, pdfa, pdfua, tagged });
      await this.#read();
    } catch (error) {
      reportError(error);
    }
  }

  /** Reads the fields as they are now and shows them. */
  async #read(): Promise<void> {
    const client = this.#client;
    // Key moves waiting to be made would be lost under what a read shows: the step reads when it is made.
    if (client === undefined || this.#burst.size > 0) return;
    const reading = ++this.#reading;
    try {
      const { fields } = await client.formFields();
      // Behaviours that can't be read hide the sections; the fields still show.
      const [behaviours, calculations] = await Promise.all([
        orElse(client.formBehaviours(), undefined),
        orElse(client.calculationOrder(), []),
      ]);
      if (reading !== this.#reading) return;
      const { locks } = this.#state;
      const made = this.#select === undefined ? undefined : fields.find((f) => f.name === this.#select);
      const first = made?.widgets.find((w) => w.page !== undefined)?.id;
      this.#select = undefined;
      this.#layer?.setItems(designItems(fields, locks, WORDS));
      this.#set({ fields, behaviours, calculations });
      this.#reconcile();
      if (this.#state.tabOrder) await this.#readTabs();
      const kept = stillThere(this.#state.selected, fields);
      // A read that leaves the selection as it was changes nothing: a name's error stays up.
      if (first !== undefined) {
        this.#choose([first]);
        if (this.#focusNew) this.#layer?.focusWidget(first);
      } else if (kept.length !== this.#state.selected.length) this.#choose(kept);
      this.#focusNew = false;
    } catch (error) {
      reportError(error);
    }
  }

  // The selection.

  /** The layer selected `widgets`. */
  #selected(widgets: readonly string[]): void {
    const review = this.#state.review;
    // A field chosen on the page takes the inspector from the suggestion.
    if (review !== undefined && widgets.length > 0 && review.current !== undefined) {
      this.#setReview({ current: undefined, chosen: [], nameError: undefined });
    }
    this.#set({ selected: widgets, nameError: undefined, nearby: undefined });
    this.#inspect();
    if (this.#state.tabOrder) void this.#followSelection().catch(reportError);
  }

  /** Selects `widgets`, on the page and here. */
  #choose(widgets: readonly string[]): void {
    this.#layer?.setSelection(widgets);
    this.#selected(widgets);
  }

  /** Opens the inspector while something is selected, and closes it when nothing is. */
  #inspect(): void {
    const open = this.#layout.getState().inspector?.id === FORM_DESIGN_INSPECTOR;
    const suggestion = this.#state.review?.current !== undefined;
    if (this.#state.selected.length > 0 || suggestion)
      this.#layout.openInspector({ id: FORM_DESIGN_INSPECTOR, selection: true });
    else if (open) this.#layout.closeInspector();
  }

  /** Selects field `row` (a Fields-tab row), adding to the selection with `add`, and shows it on its page. */
  selectRow(row: DesignRow, add: boolean): void {
    const selected = add ? [...new Set([...this.#state.selected, row.widget])] : [row.widget];
    this.#choose(selected);
    // The focus stays in the list: the next arrow key moves along it, not the field.
    this.#viewer.goToPage(row.page, { anchor: "center" });
  }

  // What the views read take the state they draw: a render that reads the controller alone would
  // be memoised by the compiler and keep what it showed before the selection moved.

  /** The Fields-tab rows for `state`. */
  static rows(state: DesignState): DesignRow[] {
    return designRows(state.fields ?? [], state.locks);
  }

  /** The fields the widgets selected in `state` belong to. */
  static selectedFields(state: DesignState): FormField[] {
    const ids = new Set(state.selected);
    return (state.fields ?? []).filter((f) => f.widgets.some((w) => ids.has(w.id)));
  }

  /** What the inspector shows of the one field selected in `state`, undefined for none or several. */
  static inspected(state: DesignState): DesignFieldView | undefined {
    const [field, ...more] = FormDesignController.selectedFields(state);
    if (field === undefined || more.length > 0) return undefined;
    return inspectorField(field, state.fields ?? [], state.locks, WORDS);
  }

  /** The behaviour of the one field selected in `state`; undefined until the behaviours are read. */
  static behaviour(state: DesignState): DesignBehaviourView | undefined {
    const [field, ...more] = FormDesignController.selectedFields(state);
    if (field === undefined || more.length > 0 || state.behaviours === undefined) return undefined;
    return behaviourView(state.behaviours[field.id]);
  }

  /** The Calculation order dialog's rows while it is open in `state`. */
  static calculated(state: DesignState): CalculatedField[] | undefined {
    return state.ordering ? calculatedRows(state.calculations, state.fields ?? []) : undefined;
  }

  /** The stops of the page whose tab order `state` shows. */
  static tabStops(state: DesignState): DesignTabStop[] {
    return state.tabs === undefined ? [] : stopsOf(state.tabs, state.fields ?? []);
  }

  /** The flags the fields selected in `state` share. */
  static shared(state: DesignState): { required: boolean; readOnly: boolean } {
    return sharedFlags(FormDesignController.selectedFields(state));
  }

  /** Escape: puts the tool down, else clears the selection. */
  escape(): void {
    if (this.#state.tabOrder && this.#state.picked.length > 0) {
      this.#set({ picked: [] });
      return;
    }
    if (this.#state.tool !== undefined) this.useTool(undefined);
    else this.#choose([]);
    this.#viewer.element.focus({ preventScroll: true });
  }

  /** Escape anywhere puts a tool in hand down (the layer's own handles a selection). */
  #escapeTool(event: KeyboardEvent): void {
    if (event.key !== "Escape" || this.#state.tool === undefined || this.#state.question !== undefined) return;
    this.useTool(undefined);
    event.preventDefault();
  }

  // The tools.

  /** Takes `tool` in hand, or Select (undefined); the tool already in hand is put down. */
  useTool(tool: DesignTool | undefined): void {
    // The field tools pause while suggestions are reviewed (P07).
    if (tool !== undefined && this.#state.review !== undefined) return;
    const next = tool === this.#state.tool ? undefined : tool;
    if (next !== undefined && this.#state.tabOrder) this.toggleTabOrder();
    this.#layer?.setPlacing(next !== undefined, next === undefined ? undefined : defaultSize(next));
    this.#viewer.element.classList.toggle("lamina-design-placing", next !== undefined);
    if (next !== undefined) this.#choose([]);
    this.#set({ tool: next });
  }

  /** Snap to grid on or off. */
  toggleSnap(): void {
    const snap = !this.#state.snap;
    this.#layer?.setSnap(snap);
    this.#set({ snap });
  }

  /** Moves the focus to part of the inspector (the palette's Rename field, Set field label and Move field). */
  focusInspector(part: DesignFocus): void {
    const target = part === "position" ? "[data-design-field=position] input" : `[data-design-field=${part}] input`;
    requestAnimationFrame(() => document.querySelector<HTMLElement>(target)?.focus());
  }

  // What the layer asks.

  /** A tool drew on a page: one new field, as one step. */
  async #drawn(draw: DesignDraw): Promise<void> {
    // A tool picked and used at once, from the keyboard, can come before the fields are read.
    await this.#probing;
    const tool = this.#state.tool;
    const page = await pageFrame(this.#engine, draw.page);
    const size = this.#viewer.pageSizes()[draw.page];
    const fields = this.#state.fields;
    if (tool === undefined || page === undefined || size === undefined || fields === undefined) return;
    const at = draw.kind === "box" ? { rect: draw.rect } : { point: draw.point };
    const name = freeName(
      baseName(tool),
      fields.map((f) => f.name),
    );
    const widgets = widgetRects(tool, at, (rect) => insidePage(rect, size)).map((rect) => ({
      page: page.id,
      rect: userRect(page.toUser, rect),
    }));
    const label = WORDS.step("add", { kind: WORDS.kind(kindOf(tool)), name });
    this.useTool(undefined);
    this.#select = name;
    this.#focusNew = draw.kind === "point" && draw.key === true;
    if (!(await this.#change([createOp(tool, name, widgets, WORDS, this.#state.tagNew)], label, name))) {
      this.#select = undefined;
      this.#focusNew = false;
    } else this.#set({ announcement: laterMessage("form.design.step.add", { kind: WORDS.kind(kindOf(tool)), name }) });
  }

  /**
   * Widgets moved or resized: a drag is made at once, one step; key presses wait until they stop
   * for a moment, so a burst is one step and asks the save planner once.
   */
  async #moved(changes: readonly DesignChange[], source: "pointer" | "key"): Promise<void> {
    await this.#burst.add(changes, source);
  }

  /** Makes the moves waiting as one step. */
  async #make(places: readonly Place[], ask: boolean): Promise<void> {
    const ops: Op[] = [];
    for (const place of places) {
      const page = await pageFrame(this.#engine, place.page);
      if (page === undefined) continue;
      ops.push({ op: "moveWidget", args: { widget: place.widget, rect: userRect(page.toUser, place.rect) } } as Op);
    }
    const moved = new Set(places.map((p) => p.widget));
    const owners = (this.#state.fields ?? []).filter((f) => f.widgets.some((w) => moved.has(w.id)));
    const resized = places.length === 1 && this.#resized(places[0]);
    const label = moveLabel(
      WORDS,
      owners.map((f) => f.name),
      resized,
    );
    if (ops.length > 0) await this.#change(ops, label, owners[0]?.name ?? "", ask);
  }

  /** Whether `place` changed a widget's size, not only its place. */
  #resized(place: Place | undefined): boolean {
    if (place === undefined) return false;
    const was = (this.#state.fields ?? []).flatMap((f) => f.widgets).find((w) => w.id === place.widget)?.rect;
    if (was === undefined) return false;
    const [x0, y0, x1, y1] = place.rect;
    return Math.abs(x1 - x0 - (was[2] - was[0])) > 0.01 || Math.abs(y1 - y0 - (was[3] - was[1])) > 0.01;
  }

  // The inspector's changes.

  /** The one selected field the inspector edits. */
  #only(): FormField | undefined {
    const [field, ...more] = FormDesignController.selectedFields(this.#state);
    return more.length > 0 ? undefined : field;
  }

  /** Renames the selected field; a name another field has, or that can't be one, is said and the old name kept. */
  async rename(name: string): Promise<void> {
    await this.#burst.flush();
    const field = this.#only();
    const fields = this.#state.fields;
    if (field === undefined || fields === undefined || name === field.name) return;
    const problem = nameProblem(name, field, fields);
    if (problem !== undefined) {
      const message =
        problem.kind === "taken"
          ? laterMessage("form.design.nameTaken", { name: problem.other })
          : laterMessage("form.design.nameInvalid");
      this.#set({ nameError: message });
      return;
    }
    this.#set({ nameError: undefined });
    const op = { op: "renameField", args: { field: field.id, name } } as Op;
    await this.#change([op], WORDS.step("rename", { name: field.name, to: name }), field.name);
  }

  /** Sets the selected field's accessible label (`/TU`); an empty one removes it. */
  async setLabel(label: string): Promise<void> {
    await this.#burst.flush();
    const field = this.#only();
    if (field === undefined) return;
    const op = updateOp(field.id, { tooltip: label.trim() === "" ? null : label });
    await this.#change([op], WORDS.step("label", { name: field.name }), field.name);
  }

  /** Replaces the selected choice field's options. */
  async setOptions(options: readonly DesignOption[]): Promise<void> {
    await this.#burst.flush();
    const field = this.#only();
    if (field === undefined) return;
    const op = updateOp(field.id, optionsOp(options));
    await this.#change([op], WORDS.step("options", { name: field.name }), field.name);
  }

  /** Sets or clears a flag on every selected field, as one step. */
  async setFlag(bit: keyof typeof FLAGS, on: boolean): Promise<void> {
    await this.#burst.flush();
    const fields = FormDesignController.selectedFields(this.#state);
    const [first] = fields;
    if (first === undefined) return;
    const ops = fields.map((f) => updateOp(f.id, { flags: flagsWith(f, FLAGS[bit], on) }));
    await this.#change(
      ops,
      flagLabel(
        WORDS,
        fields.map((f) => f.name),
      ),
      first.name,
    );
  }

  /** Moves or resizes the selected field's first widget to the position typed. */
  async setGeometry(change: Partial<DesignGeometry>): Promise<void> {
    const field = this.#only();
    const widget = field?.widgets.find((w) => w.page !== undefined && w.rect !== undefined);
    if (field === undefined || widget?.rect === undefined || widget.page === undefined) return;
    const [x0, y0, x1, y1] = widget.rect;
    const x = change.x ?? x0;
    const y = change.y ?? y0;
    const rect: DesignRect = [x, y, x + (change.width ?? x1 - x0), y + (change.height ?? y1 - y0)];
    await this.#moved([{ widget: widget.id, page: widget.page, rect }], "pointer");
  }

  /** Sets what signing the selected signature field locks. */
  async setLock(lock: DesignLock): Promise<void> {
    await this.#burst.flush();
    const field = this.#only();
    if (field === undefined) return;
    const op = updateOp(field.id, lockOp(lock));
    await this.#change([op], WORDS.step("lock", { name: field.name }), field.name);
  }

  /** Prints the selected field, or hides it when the page is printed. A PDF/A file prints every field. */
  async setPrinted(print: boolean): Promise<void> {
    await this.#burst.flush();
    const field = this.#only();
    // PDF/A prints every field (ISO 19005-2 §6.3.2): a field there may be made to print, not hidden.
    if (field === undefined || (this.#state.pdfa && !print)) return;
    const op = updateOp(field.id, { print });
    await this.#change([op], WORDS.step("print", { name: field.name }), field.name);
  }

  /** Sets the selected push button's text. */
  async setCaption(caption: string): Promise<void> {
    await this.#burst.flush();
    const field = this.#only();
    if (field?.kind !== "pushButton") return;
    const op = updateOp(field.id, { caption: caption === "" ? null : caption });
    await this.#change([op], WORDS.step("caption", { name: field.name }), field.name);
  }

  /** Sets what the selected signature field asks its signer for. */
  async setSeed(seed: Partial<DesignSeed>): Promise<void> {
    await this.#burst.flush();
    const field = this.#only();
    if (field?.kind !== "signature") return;
    const op = updateOp(field.id, seedOp(field, seed));
    await this.#change([op], WORDS.step("seed", { name: field.name }), field.name);
  }

  /** Sets or removes the selected field's format, validation or calculation. */
  async setBehaviour(change: BehaviourChange): Promise<void> {
    await this.#burst.flush();
    const field = this.#only();
    if (field === undefined) return;
    const label = WORDS.step(changePart(change), { name: field.name });
    await this.#change([behaviourOp(field.id, change)], label, field.name);
  }

  /** Opens or closes the Calculation order dialog. */
  showCalculationOrder(open: boolean): void {
    this.#set({ ordering: open });
  }

  /** Runs the calculated fields `ids` in that order (`/CO`). */
  async setCalculationOrder(ids: readonly string[]): Promise<void> {
    await this.#burst.flush();
    const op = { op: "setCalculationOrder", args: { fields: [...ids] } } as Op;
    await this.#change([op], WORDS.step("calculationOrder", {}), "");
  }

  /** Copies the selected field under a new name, beside it. */
  async duplicate(): Promise<void> {
    await this.#burst.flush();
    const field = this.#only();
    const fields = this.#state.fields;
    if (field === undefined || fields === undefined) return;
    const widgets = [];
    for (const widget of field.widgets) {
      const page = widget.page === undefined ? undefined : await pageFrame(this.#engine, widget.page);
      const size = widget.page === undefined ? undefined : this.#viewer.pageSizes()[widget.page];
      if (page === undefined || size === undefined || widget.rect === undefined) continue;
      const rect = copiedRect(widget.rect as DesignRect, size);
      widgets.push({
        page: page.id,
        rect: userRect(page.toUser, rect),
        ...(widget.onState === undefined ? {} : { export: widget.onState }),
      });
    }
    if (widgets.length === 0) return;
    const name = copyName(
      field.name,
      fields.map((f) => f.name),
    );
    this.#select = name;
    if (
      !(await this.#change([copyOp(field, name, widgets, WORDS)], WORDS.step("duplicate", { name: field.name }), name))
    ) {
      this.#select = undefined;
    }
  }

  /** Deletes the selected fields, as one step, and puts the focus back in the list of fields (else on the page). */
  async deleteSelection(): Promise<void> {
    await this.#burst.flush();
    const fields = FormDesignController.selectedFields(this.#state);
    const [first] = fields;
    if (first === undefined) return;
    const names = fields.map((f) => f.name);
    const rows = FormDesignController.rows(this.#state);
    const gone = new Set(fields.map((f) => f.id));
    const at = Math.max(
      0,
      rows.findIndex((r) => gone.has(r.field)),
    );
    const ops = fields.map((f) => ({ op: "deleteField", args: { field: f.id } }) as Op);
    this.#choose([]);
    if (!(await this.#change(ops, deleteLabel(WORDS, names), first.name))) return;
    this.#set({
      announcement:
        names.length > 1
          ? laterMessage("form.design.deletedMany", { count: names.length })
          : laterMessage("form.design.deleted", { name: first.name }),
    });
    // On a later frame, once the list is drawn without the rows deleted: the row now at that place.
    requestAnimationFrame(() => {
      const kept = [...document.querySelectorAll<HTMLElement>(".paper-design-rows [data-field]")].filter(
        (row) => !gone.has(row.dataset.field ?? ""),
      );
      (kept[Math.min(at, kept.length - 1)] ?? this.#viewer.element).focus({ preventScroll: true });
    });
  }

  // Tab order and labels (P06).

  /** Tab order mode on or off: the field tools pause, and each widget shows its stop. */
  toggleTabOrder(): void {
    const on = !this.#state.tabOrder;
    if (on && this.#state.review !== undefined) return;
    if (on && this.#state.tool !== undefined) this.useTool(undefined);
    const page = this.#selectedPage() ?? this.#viewer.getState().currentPage;
    this.#set({ tabOrder: on, picked: [], tabPage: page, nearby: undefined });
    if (!on) {
      this.#layer?.setTabOrder(undefined);
      return;
    }
    void this.#readTabs()
      .then(() => this.#followSelection())
      .catch(reportError);
  }

  /** The page of the first widget selected, if any. */
  #selectedPage(): number | undefined {
    const [widget] = this.#state.selected;
    return (this.#state.fields ?? []).flatMap((f) => f.widgets).find((w) => w.id === widget)?.page;
  }

  /** Reads the shown page's tab order and draws its badges. */
  async #readTabs(): Promise<void> {
    const client = this.#client;
    if (client === undefined || !this.#state.tabOrder) return;
    const page = this.#state.tabPage;
    const tabs = await client.tabOrder(page);
    // Another page may have been chosen while this one was read.
    if (page !== this.#state.tabPage || !this.#state.tabOrder) return;
    this.#set({ tabs });
    this.#layer?.setTabOrder(this.#badges());
  }

  /** Every widget's badge on the page whose order is shown. */
  #badges(): ReadonlyMap<string, DesignBadge> {
    return badgesOf(FormDesignController.tabStops(this.#state), laterMessage("form.tabs.noLabelBadge"));
  }

  /** The selection moved: the list shows its page, and the inspector the text nearest it. */
  async #followSelection(): Promise<void> {
    const page = this.#selectedPage();
    if (page !== undefined && page !== this.#state.tabPage) {
      this.#set({ tabPage: page, picked: [] });
      await this.#readTabs();
    }
    const field = this.#only();
    const widget = field?.widgets.find((w) => w.page !== undefined && w.rect !== undefined);
    const client = this.#client;
    if (widget?.page === undefined || widget.rect === undefined || client === undefined) return;
    const runs = await client.textRuns(widget.page);
    // The selection may have moved on while the text was read.
    if (this.#only()?.id !== field?.id) return;
    this.#set({ nearby: nearbyText(runs, widget.rect as DesignRect) });
  }

  /**
   * Every widget of the shown page in tab order, a widget of no field the form lists included: a
   * custom order names each of them.
   */
  #stopWidgets(): string[] {
    return (this.#state.tabs?.widgets ?? []).map((w) => w.widget);
  }

  /** Sets the shown page's tab order: a named order, or its widgets in this order. One step. */
  async setTabs(order: "rows" | "columns" | "structure" | readonly string[]): Promise<void> {
    await this.#burst.flush();
    const page = await pageFrame(this.#engine, this.#state.tabPage);
    if (page === undefined) return;
    await this.#change([tabOp(page.id, order)], WORDS.step("tabOrder", { page: this.#state.tabPage + 1 }), "");
  }

  /** A widget clicked in tab order mode is the next stop of this run of clicks. */
  async #pick(widget: string): Promise<void> {
    if (this.#state.pdfua) return;
    // A widget on another page starts that page's run: its order is read first.
    const page = (this.#state.fields ?? []).flatMap((f) => f.widgets).find((w) => w.id === widget)?.page;
    if (page !== undefined && page !== this.#state.tabPage) {
      this.#set({ tabPage: page, picked: [] });
      await this.#readTabs();
    }
    const widgets = this.#stopWidgets();
    if (!widgets.includes(widget)) return;
    const picked = [...this.#state.picked.filter((w) => w !== widget), widget];
    this.#set({ picked });
    await this.setTabs(pickedOrder(widgets, picked));
  }

  /** Moves a stop one place up (-1) or down (1). */
  async moveStop(widget: string, by: -1 | 1): Promise<void> {
    if (this.#state.pdfua) return;
    await this.setTabs(movedBy(this.#stopWidgets(), widget, by));
  }

  /** Puts the selected field's stop at `stop` (1-based) on its page. */
  async setStop(stop: number): Promise<void> {
    if (this.#state.pdfua) return;
    const widget = this.#state.selected.find((w) => this.#stopWidgets().includes(w));
    if (widget !== undefined) await this.setTabs(placedAt(this.#stopWidgets(), widget, stop - 1));
  }

  /** Selects a stop from the list, keeping the focus there. */
  selectStop(widget: string): void {
    this.#choose([widget]);
  }

  /** Fills the selected field's label with the text nearest it. */
  async useNearby(): Promise<void> {
    const text = this.#state.nearby;
    if (text !== undefined) await this.setLabel(text);
  }

  /** Whether new fields are tagged for screen readers in a tagged file. */
  setTagNew(on: boolean): void {
    this.#set({ tagNew: on });
  }

  /** Selects the next field without a label, shows its page and puts the focus on its label. */
  focusNextUnlabelled(): void {
    const fields = this.#state.fields ?? [];
    const next = nextUnlabelled(fields, this.#only()?.id);
    const widget = next?.widgets.find((w) => w.page !== undefined);
    if (widget?.page === undefined) return;
    this.#choose([widget.id]);
    this.#viewer.goToPage(widget.page, { anchor: "center" });
    this.focusInspector("label");
  }

  // Suggested fields (P07).

  /**
   * Detect fields: starts a review of every page's suggestions, or ends the one on (asking first
   * when some aren't reviewed). Nothing is added to the file until a suggestion is accepted.
   */
  async detect(): Promise<void> {
    if (this.#state.review !== undefined) {
      this.canLeave(() => undefined);
      return;
    }
    // Taken first, so leaving while the moves waiting are made cancels this run too.
    const detecting = ++this.#detecting;
    await this.#burst.flush();
    await this.#probing;
    const client = this.#client;
    if (client === undefined || detecting !== this.#detecting || this.#layer === undefined) return;
    if (this.#state.tool !== undefined) this.useTool(undefined);
    if (this.#state.tabOrder) this.toggleTabOrder();
    this.#choose([]);
    const pages = this.#viewer.pageSizes().length;
    this.#made.clear();
    const covered = (this.#state.fields ?? []).length > 0;
    this.#set({
      review: {
        running: pages,
        items: [],
        current: undefined,
        chosen: [],
        covered,
        nameError: undefined,
        leaving: undefined,
      },
    });
    // The suggestions are listed in the Fields tab (P07): it opens with them.
    this.#layout.setRailTab(FIELDS_TAB);
    this.#layout.setRailOpen(true);
    const items: Suggestion[] = [];
    const taken = (this.#state.fields ?? []).map((f) => f.name);
    for (let page = 0; page < pages; page++) {
      const found = await orElse(client.suggestFields(page), []);
      // Ended, or started again, while this page was read.
      if (detecting !== this.#detecting || this.#state.review === undefined) return;
      items.push(...fromDetected(page, found, [...taken, ...items.map((s) => s.name)]));
    }
    const first = items[0];
    this.#setReview({ running: undefined, items, current: first?.id });
    this.#inspect();
    if (first !== undefined) this.#viewer.goToPage(first.page, { anchor: "center" });
  }

  /** The review's rows, in order, with what the rows and the page show. */
  static suggestionRows(state: DesignState): SuggestionRow[] {
    return (state.review?.items ?? []).map(rowOf);
  }

  /** The suggestion the inspector shows in `state`, with its place on its page and why it is there. */
  static currentSuggestion(state: DesignState): SuggestionView | undefined {
    const review = state.review;
    const s = review?.items.find((i) => i.id === review.current);
    if (review === undefined || s === undefined) return undefined;
    const onPage = review.items.filter((i) => i.page === s.page);
    return {
      ...rowOf(s),
      index: onPage.indexOf(s) + 1,
      count: onPage.length,
      reason: reasonOf(s),
      name: s.name,
      tooltip: s.tooltip,
      pattern: s.pattern,
    };
  }

  /** The page the review's toolbar acts on: the current suggestion's, else `inView`, the page in view. */
  #reviewPage(inView = this.#viewer.getState().currentPage): number {
    const review = this.#state.review;
    const current = review?.items.find((i) => i.id === review.current);
    return current?.page ?? inView;
  }

  /** The tally for the toolbar of the page it acts on, with `inView` in view: "Page 1: 12 suggestions · 4 accepted · 1 rejected". */
  reviewTally(inView: number): string {
    const page = this.#reviewPage(inView);
    const items = (this.#state.review?.items ?? []).filter((i) => i.page === page);
    const count = tally(items);
    return laterCountMessage(
      items.length,
      { one: "form.suggest.tally.one", many: "form.suggest.tally.many" },
      { page: page + 1, accepted: count.accepted, rejected: count.rejected },
    );
  }

  /** Chooses suggestion `id`: the inspector shows it; with `add` it joins (or leaves) the suggestions chosen. */
  selectSuggestion(id: string, add = false): void {
    const review = this.#state.review;
    const item = review?.items.find((i) => i.id === id);
    if (review === undefined || item === undefined) return;
    const chosen = add
      ? review.chosen.includes(id)
        ? review.chosen.filter((c) => c !== id)
        : [...new Set([...review.chosen, ...(review.current === undefined ? [] : [review.current]), id])]
      : [id];
    if (this.#state.selected.length > 0) this.#choose([]);
    this.#setReview({ current: id, chosen, nameError: undefined });
    this.#inspect();
    this.#viewer.goToPage(item.page, { anchor: "center" });
  }

  /** Changes the current suggestion's type, name, label or date pattern before it is accepted. */
  editSuggestion(change: { type?: SuggestionKind; name?: string; tooltip?: string; pattern?: string }): void {
    const review = this.#state.review;
    const item = review?.items.find((i) => i.id === review.current);
    if (review === undefined || item === undefined || item.status !== "pending") return;
    if (change.name !== undefined) {
      const problem = suggestionNameProblem(change.name, item, review.items, this.#state.fields ?? []);
      if (problem !== undefined) {
        this.#setReview({ nameError: problem });
        return;
      }
    }
    const edited: Suggestion = { ...item, ...change };
    this.#setReview({ items: review.items.map((i) => (i === item ? edited : i)), nameError: undefined });
  }

  /** Accepts suggestion `id` (the current one when left out): its field is made, as one step, and the next is shown. */
  async accept(id = this.#state.review?.current): Promise<void> {
    const item = this.#state.review?.items.find((i) => i.id === id && i.status === "pending");
    if (item === undefined) return;
    const shown = id === this.#state.review?.current;
    if ((await this.#makeFields([item], WORDS_ACCEPT.one(item.name))) && shown) this.next();
  }

  /** Accepts every pending suggestion on the toolbar's page, as one step. */
  async acceptPage(): Promise<void> {
    const page = this.#reviewPage();
    const items = (this.#state.review?.items ?? []).filter((i) => i.page === page && i.status === "pending");
    if (items.length === 0) return;
    await this.#makeFields(items, WORDS_ACCEPT.many(items.length));
  }

  /** Makes the fields of `items` as one step; resolves whether it was made. */
  async #makeFields(items: readonly Suggestion[], label: string): Promise<boolean> {
    await this.#burst.flush();
    const ops: Op[] = [];
    for (const item of items) {
      const page = await pageFrame(this.#engine, item.page);
      if (page === undefined) return false;
      const widgets = item.boxes.map((b) => ({ page: page.id, rect: userRect(page.toUser, b.rect) }));
      ops.push(acceptOp(item, widgets, WORDS, this.#state.tagNew));
    }
    const [first] = items;
    if (first === undefined) return false;
    for (const item of items) this.#made.set(item.id, undefined);
    if (!(await this.#change(ops, label, first.name))) {
      for (const item of items) this.#made.delete(item.id);
      return false;
    }
    const fields = this.#state.fields ?? [];
    for (const item of items) this.#made.set(item.id, fields.find((f) => f.name === item.name)?.id);
    this.#set({
      announcement:
        items.length > 1
          ? WORDS_ACCEPT.many(items.length)
          : laterMessage("form.design.step.add", {
              kind: laterMessage(`form.suggest.kind.${first.type}`),
              name: first.name,
            }),
    });
    return true;
  }

  /** Rejects suggestion `id` (the current one when left out): it is hidden from the page, and its row can restore it. */
  reject(id = this.#state.review?.current): void {
    const review = this.#state.review;
    if (review === undefined || id === undefined) return;
    this.#status((i) => i.id === id && i.status === "pending", "rejected");
    if (id === review.current) this.next();
  }

  /** Rejects every pending suggestion on the toolbar's page. */
  rejectPage(): void {
    const page = this.#reviewPage();
    this.#status((i) => i.page === page && i.status === "pending", "rejected");
  }

  /** Puts rejected suggestion `id` back in the review. */
  restore(id: string): void {
    const review = this.#state.review;
    if (review === undefined) return;
    this.#setReview({
      items: restored(
        review.items,
        id,
        (this.#state.fields ?? []).map((f) => f.name),
      ),
    });
  }

  /** Merges the check box suggestions `ids` (the ones chosen when left out) into one radio group suggestion. */
  group(ids: readonly string[] = this.#state.review?.chosen ?? []): void {
    const review = this.#state.review;
    if (review === undefined) return;
    const items = grouped(
      review.items,
      ids,
      (this.#state.fields ?? []).map((f) => f.name),
    );
    if (items.length === review.items.length) return;
    const merged = items.find((i) => ids.includes(i.id));
    this.#setReview({ items, current: merged?.id ?? review.current, chosen: [] });
  }

  /** Shows the next suggestion still to review after the current one, else the next one. */
  next(): void {
    const review = this.#state.review;
    if (review === undefined) return;
    const items = review.items;
    const at = items.findIndex((i) => i.id === review.current);
    const after = [...items.slice(at + 1), ...items.slice(0, Math.max(0, at))];
    const next = after.find((i) => i.status === "pending") ?? items[at + 1] ?? items[0];
    if (next !== undefined) this.selectSuggestion(next.id);
  }

  /** Sets the status of every suggestion `which` picks. */
  #status(which: (item: Suggestion) => boolean, status: Suggestion["status"]): void {
    const review = this.#state.review;
    if (review === undefined) return;
    this.#setReview({ items: review.items.map((i) => (which(i) ? { ...i, status } : i)) });
  }

  /**
   * Whether Form design can be left now: yes when no suggestion waits for a review; otherwise the
   * leaving question opens and `resume` goes on once the person agrees.
   */
  canLeave(resume: () => void): boolean {
    const review = this.#state.review;
    if (review === undefined) return true;
    const pending = tally(review.items).pending;
    // Nothing waits, or nothing has been found yet: there is nothing to lose.
    if (review.running !== undefined || pending === 0) {
      this.#endReview();
      return true;
    }
    this.#resume = resume;
    this.#setReview({ leaving: pending });
    return false;
  }

  /** The leaving question's answer: leave the suggestions (`yes`), or keep reviewing. */
  answerLeave(yes: boolean): void {
    const resume = this.#resume;
    this.#resume = undefined;
    this.#setReview({ leaving: undefined });
    if (!yes) return;
    this.#endReview();
    resume?.();
  }

  /** Ends the review: the suggestions go from the page and the list. */
  #endReview(): void {
    this.#detecting += 1;
    this.#made.clear();
    this.#resume = undefined;
    if (this.#state.review === undefined) return;
    this.#layer?.setSuggestions([]);
    const open = this.#layout.getState().inspector?.id === FORM_DESIGN_INSPECTOR;
    this.#set({ review: undefined });
    if (open && this.#state.selected.length === 0) this.#layout.closeInspector();
  }

  /** The fields as read now: a suggestion whose field an undo took away is pending again, and a redo accepts it again. */
  #reconcile(): void {
    const review = this.#state.review;
    if (review === undefined || this.#made.size === 0) return;
    const fields = this.#state.fields ?? [];
    let changed = false;
    const items = review.items.map((i) => {
      if (!this.#made.has(i.id)) return i;
      // The field it made, renamed or not; else one of its name, as a redo makes it again.
      const field = fields.find((f) => f.id === this.#made.get(i.id)) ?? fields.find((f) => f.name === i.name);
      if (field !== undefined) this.#made.set(i.id, field.id);
      const status = field !== undefined ? "accepted" : "pending";
      if (status === i.status) return i;
      changed = true;
      return { ...i, status } as Suggestion;
    });
    if (changed) this.#setReview({ items });
  }

  /** Changes the review, and the suggestions the page outlines. */
  #setReview(change: Partial<Review>): void {
    const review = this.#state.review;
    if (review === undefined) return;
    const next = { ...review, ...change };
    this.#set({ review: next });
    this.#layer?.setSuggestions(
      marksOf(next),
      new Set([...next.chosen, ...(next.current === undefined ? [] : [next.current])]),
    );
  }

  // Applying.

  /**
   * Applies `ops` as one undo step, after asking when saving them would break a signature. The
   * layer and the fields are read again whether it went in or not, so what is shown is what the
   * file holds. Resolves whether the change was made.
   */
  async #change(ops: Op[], label: string, name: string, ask = true): Promise<boolean> {
    await this.#probing;
    try {
      if (!(await this.#conflicts.confirm(ops, name, ask))) return false;
      await this.#textCopy.ready();
      this.#applying += 1;
      try {
        await this.#viewer.edits.apply(ops, label);
      } finally {
        this.#applying -= 1;
      }
      return true;
    } catch (error) {
      reportError(error);
      return false;
    } finally {
      await this.#read();
    }
  }

  /** The conflict dialog's answer: Apply anyway (`yes`) or Cancel. */
  answer(yes: boolean): void {
    this.#conflicts.answer(yes);
  }

  #set(change: Partial<DesignState>): void {
    this.#state = { ...this.#state, ...change };
    for (const listener of [...this.#listeners]) listener();
  }
}

/** Says a Form design call failed, in the console: the edit session's own toasts say why an edit did. */
export function reportError(error: unknown): void {
  console.error("Form design failed", error);
}

/** The undo step of accepting suggestions. */
const WORDS_ACCEPT = {
  one: (name: string) => laterMessage("form.suggest.step.accept", { name }),
  many: (count: number) => laterMessage("form.suggest.step.acceptPage", { count }),
};

/** Why lamina suggests `s`, in words: what it saw, the label beside it, and what the label asks for. */
export function reasonOf(s: Suggestion): string {
  const known = ["closedBox", "shadedBox", "captionedCell", "comb", "underline", "underscores", "dots", "smallSquare"];
  const seen = laterMessage(
    `form.suggest.seen.${known.includes(s.reason) ? s.reason : "unknown"}` as "form.suggest.seen.unknown",
  );
  const first =
    s.label === undefined
      ? laterMessage("form.suggest.alone", { seen })
      : laterMessage("form.suggest.beside", { seen, label: s.label });
  const reads =
    s.type === "date"
      ? laterMessage("form.suggest.readsDate")
      : s.type === "signature"
        ? laterMessage("form.suggest.readsSignature")
        : s.type === "radio" && s.boxes.length > 1
          ? laterMessage("form.suggest.readsChoice")
          : undefined;
  return reads === undefined ? first : `${first} ${reads}`;
}

/** What the page outlines of `review`: each pending suggestion's boxes, with its type tag. */
function marksOf(review: Review): SuggestionMark[] {
  return review.items
    .filter((s) => s.status === "pending")
    .flatMap((s) => {
      const tag = suggestionTag({ kind: s.type as SuggestionKind, boxes: s.boxes.length, multiline: s.multiline });
      const label = laterMessage("form.suggest.markLabel", {
        type: laterMessage(`form.suggest.kind.${s.type}`),
        title: s.label ?? s.name,
      });
      return s.boxes.map((b, i) => ({ id: s.id, page: s.page, rect: b.rect, tag: i === 0 ? tag : "", label }));
    });
}

/** What is wrong with `name` for suggestion `item`: invalid, or a field or another suggestion has it. */
function suggestionNameProblem(
  name: string,
  item: Suggestion,
  items: readonly Suggestion[],
  fields: readonly FormField[],
): string | undefined {
  // biome-ignore lint/suspicious/noControlCharactersInRegex: a name holds none
  if (name === "" || name.split(".").some((p) => p === "") || /[\u0000-\u001f\u007f]/.test(name)) {
    return laterMessage("form.design.nameInvalid");
  }
  const taken = [
    ...fields.map((f) => f.name),
    ...items.filter((i) => i !== item && i.status !== "rejected").map((i) => i.name),
  ];
  const other = taken.find((t) => t === name || t.startsWith(`${name}.`) || name.startsWith(`${t}.`));
  return other === undefined ? undefined : laterMessage("form.suggest.nameTaken", { name: other });
}

/** The row of suggestion `s` in the Fields tab: titled by its label, else its name. */
function rowOf(s: Suggestion): SuggestionRow {
  return {
    id: s.id,
    page: s.page,
    title: s.label ?? s.name,
    kind: s.type,
    boxes: s.boxes.length,
    multiline: s.multiline,
    status: s.status,
  };
}
