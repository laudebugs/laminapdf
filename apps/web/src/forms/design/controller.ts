// Form design (Paper P05): the layer over the open document's fields, the field tools, and what
// the inspector, the Fields tab and the keys change. Each user action is one op list applied as
// one undo step (`createField`, `moveWidget`, `updateFieldDef`, `renameField`, `deleteField`).
//
// On a file a signature protects, saving the change would break it, so before an op goes in the
// save planner is asked (`wouldViolate`): a certification or a lock the op breaks opens the
// conflict dialog, naming the field; Apply anyway keeps the change and shows the banner. Entering
// the mode changes nothing and asks nothing. The text copy the new appearances need is made when
// the first change is, not on entering, so opening the mode reads only the fields.

import type { FormField, Op } from "@laminapdf/sdk";
import type { ShellLayout } from "@laminapdf/ui";
import {
  type DesignFieldView,
  type DesignGeometry,
  type DesignLock,
  type DesignOption,
  type DesignRow,
  type DesignTool,
  laterMessage,
} from "@laminapdf/ui/editing";
import {
  type DesignChange,
  type DesignDraw,
  type DesignRect,
  FormDesignLayer,
  insidePage,
  type Viewer,
  type ViewerClient,
} from "@laminapdf/viewer";
import type { Engine } from "../../session.ts";
import { ConflictGate, type ConflictQuestion } from "../conflict.ts";
import { pageFrame } from "../page-frame.ts";
import { setEntryGate } from "../pending.ts";
import { accessFrom, type FormBanner, probeOps } from "../rules.ts";
import { TextCopy } from "../text-copy.ts";
import { Burst } from "./burst.ts";
import { FORM_DESIGN_INSPECTOR } from "./ids.ts";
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
  sharedFlags,
  stillThere,
  updateOp,
  userRect,
  widgetRects,
} from "./rules.ts";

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
}

/** The words the rules and the layer carry, from the catalogue. */
const WORDS: FieldWords = {
  option: (n) => laterMessage("form.design.option", { n }),
  button: laterMessage("form.design.tool.button"),
  kind: (kind) => laterMessage(`form.design.kind.${kind}`),
  signed: laterMessage("form.design.signed"),
  step: (id, values) => laterMessage(`form.design.step.${id}`, values),
};

/** The spot in the inspector a command moves the focus to. */
export type DesignFocus = "name" | "label" | "position";

/** Form design's controller for one viewer. */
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
    this.#set({ tool: undefined, selected: [], question: undefined, nameError: undefined });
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
    });
    layer.setSnap(this.#state.snap);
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
      this.#set({ locks, banner });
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
      if (reading !== this.#reading) return;
      const { locks } = this.#state;
      const made = this.#select === undefined ? undefined : fields.find((f) => f.name === this.#select);
      const first = made?.widgets.find((w) => w.page !== undefined)?.id;
      this.#select = undefined;
      this.#layer?.setItems(designItems(fields, locks, WORDS));
      this.#set({ fields });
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
    this.#set({ selected: widgets, nameError: undefined });
    this.#inspect();
  }

  /** Selects `widgets`, on the page and here. */
  #choose(widgets: readonly string[]): void {
    this.#layer?.setSelection(widgets);
    this.#selected(widgets);
  }

  /** Opens the inspector while something is selected, and closes it when nothing is. */
  #inspect(): void {
    const open = this.#layout.getState().inspector?.id === FORM_DESIGN_INSPECTOR;
    if (this.#state.selected.length > 0) this.#layout.openInspector({ id: FORM_DESIGN_INSPECTOR, selection: true });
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

  /** The flags the fields selected in `state` share. */
  static shared(state: DesignState): { required: boolean; readOnly: boolean } {
    return sharedFlags(FormDesignController.selectedFields(state));
  }

  /** Escape: puts the tool down, else clears the selection. */
  escape(): void {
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
    // A date field is a text field with a date format, which nothing writes yet: ignored, whatever is in hand.
    if (tool === "date") return;
    const next = tool === this.#state.tool ? undefined : tool;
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
    if (!(await this.#change([createOp(tool, name, widgets, WORDS)], label, name))) {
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
