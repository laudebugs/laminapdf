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
  type PageFrame,
  pageToUser,
  type Viewer,
  type ViewerClient,
} from "@laminapdf/viewer";
import type { Engine } from "../../session.ts";
import { accessFrom, type FormBanner, probeOps } from "../rules.ts";
import { FORM_DESIGN_INSPECTOR } from "./ids.ts";
import {
  baseName,
  copiedRect,
  copyName,
  copyOp,
  createOp,
  type DesignWords,
  designItems,
  designRows,
  FLAGS,
  flagsWith,
  freeName,
  inspectorField,
  kindOf,
  lockOp,
  nameProblem,
  optionsOp,
  sharedFlags,
  updateOp,
  userRect,
  widgetRects,
} from "./rules.ts";

/** A change waiting for the person's answer: the conflict dialog. */
export interface DesignQuestion {
  readonly label: string;
  readonly kind: "certified" | "locked";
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
  readonly question: DesignQuestion | undefined;
  /** What is wrong with the name last typed for the selected field. */
  readonly nameError: string | undefined;
}

/** The words the rules and the layer carry, from the catalogue. */
const WORDS: DesignWords = {
  option: (n) => laterMessage("form.design.option", { n }),
  button: laterMessage("form.design.tool.button"),
  kind: (kind) => laterMessage(`form.design.kind.${kind}`),
  signed: laterMessage("form.design.signed"),
};

/** A page as the ops take a place on it: its ID, its size in points and the map from page space to user space. */
interface PageAt {
  readonly id: string;
  readonly size: { readonly width: number; readonly height: number };
  readonly toUser: (point: readonly [number, number]) => { readonly x: number; readonly y: number };
}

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
  };
  readonly #listeners = new Set<() => void>();
  #stops: (() => void)[] = [];
  #current = false;
  #answer: ((yes: boolean) => void) | undefined;
  /** The person agreed to change a certified file: nothing asks again. */
  #agreedAll = false;
  /** The newest read, so an older one finishing late is dropped. */
  #reading = 0;
  /** The text copy the new appearances are drawn in, made at the first change. */
  #copy: Promise<void> | undefined;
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
    this.#answer?.(false);
    this.#set({ tool: undefined, selected: [], question: undefined, nameError: undefined });
    if (this.#layout.getState().inspector?.id === FORM_DESIGN_INSPECTOR) this.#layout.closeInspector();
  }

  #attach(): void {
    const layer = new FormDesignLayer(this.#viewer, {
      words: {
        selected: laterMessage("form.design.selected"),
        locked: laterMessage("form.design.locked"),
        size: (width, height) => laterMessage("form.design.size", { width, height }),
      },
      onSelect: (widgets) => this.#selected(widgets),
      onChange: (changes) => void this.#moved(changes).catch(reportError),
      onDraw: (draw) => void this.#drawn(draw).catch(reportError),
      onDelete: () => void this.deleteSelection().catch(reportError),
      onEscape: () => this.escape(),
    });
    layer.setSnap(this.#state.snap);
    layer.setPlacing(this.#state.tool !== undefined);
    this.#layer = layer;
    const onKey = (event: KeyboardEvent) => this.#escapeTool(event);
    document.addEventListener("keydown", onKey);
    this.#stops = [
      this.#viewer.addLayer(layer),
      () => layer.destroy(),
      () => document.removeEventListener("keydown", onKey),
      // An edit redraws the pages it touched: read the fields again.
      this.#viewer.on("invalidate", () => void this.#read()),
    ];
    void this.#probe();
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
    if (client === undefined) return;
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
      const kept = this.#state.selected.filter((id) => fields.some((f) => f.widgets.some((w) => w.id === id)));
      // A read that leaves the selection as it was changes nothing: a name's error stays up.
      if (first !== undefined) this.#choose([first]);
      else if (kept.length !== this.#state.selected.length) this.#choose(kept);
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
    this.#viewer.goToPage(row.page, { anchor: "center" });
    this.#layer?.focusWidget(row.widget);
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
    const next = tool === this.#state.tool ? undefined : tool;
    this.#layer?.setPlacing(next !== undefined);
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

  /** The page frame, the page's ID and its size in points, as the ops take a place on the page. */
  async #page(page: number): Promise<PageAt | undefined> {
    const info = this.#engine.getState().pages[page];
    const size = this.#viewer.pageSizes()[page];
    if (info === undefined || size === undefined) return undefined;
    const boxes = await this.#engine.pageBoxes(page);
    const frame: PageFrame = { crop: boxes.crop, rotate: info.rotation, unit: boxes.userUnit };
    return { id: info.id, size, toUser: (point) => pageToUser(frame, [point[0], point[1]]) };
  }

  /** A tool drew on a page: one new field, as one step. */
  async #drawn(draw: DesignDraw): Promise<void> {
    const tool = this.#state.tool;
    const page = await this.#page(draw.page);
    const fields = this.#state.fields;
    if (tool === undefined || page === undefined || fields === undefined) return;
    const at = draw.kind === "box" ? { rect: draw.rect } : { point: draw.point };
    const name = freeName(
      baseName(tool),
      fields.map((f) => f.name),
    );
    const widgets = widgetRects(tool, at, page.size).map((rect) => ({
      page: page.id,
      rect: userRect(page.toUser, rect),
    }));
    const label = laterMessage("form.design.step.add", { kind: WORDS.kind(kindOf(tool)), name });
    this.useTool(undefined);
    this.#select = name;
    if (!(await this.#change([createOp(tool, name, widgets, WORDS)], label, name))) this.#select = undefined;
  }

  /** A drag or a key moved or resized widgets: one step. */
  async #moved(changes: readonly DesignChange[]): Promise<void> {
    const ops: Op[] = [];
    for (const change of changes) {
      const page = await this.#page(change.page);
      if (page === undefined) continue;
      ops.push({ op: "moveWidget", args: { widget: change.widget, rect: userRect(page.toUser, change.rect) } } as Op);
    }
    const [one, ...more] = FormDesignController.selectedFields(this.#state);
    const name = one?.name ?? "";
    const resized = changes.length === 1 && this.#resized(changes[0]);
    const label =
      more.length > 0 || changes.length > 1
        ? laterMessage("form.design.step.moveMany", { count: changes.length })
        : laterMessage(resized ? "form.design.step.resize" : "form.design.step.move", { name });
    if (ops.length > 0) await this.#change(ops, label, name);
  }

  /** Whether `change` changed a widget's size, not only its place. */
  #resized(change: DesignChange | undefined): boolean {
    if (change === undefined) return false;
    const was = (this.#state.fields ?? []).flatMap((f) => f.widgets).find((w) => w.id === change.widget)?.rect;
    if (was === undefined) return false;
    const [x0, y0, x1, y1] = change.rect;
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
    await this.#change([op], laterMessage("form.design.step.rename", { name: field.name, to: name }), field.name);
  }

  /** Sets the selected field's accessible label (`/TU`); an empty one removes it. */
  async setLabel(label: string): Promise<void> {
    const field = this.#only();
    if (field === undefined) return;
    const op = updateOp(field.id, { tooltip: label.trim() === "" ? null : label });
    await this.#change([op], laterMessage("form.design.step.label", { name: field.name }), field.name);
  }

  /** Replaces the selected choice field's options. */
  async setOptions(options: readonly DesignOption[]): Promise<void> {
    const field = this.#only();
    if (field === undefined) return;
    const op = updateOp(field.id, optionsOp(options));
    await this.#change([op], laterMessage("form.design.step.options", { name: field.name }), field.name);
  }

  /** Sets or clears a flag on every selected field, as one step. */
  async setFlag(bit: keyof typeof FLAGS, on: boolean): Promise<void> {
    const fields = FormDesignController.selectedFields(this.#state);
    const [first] = fields;
    if (first === undefined) return;
    const ops = fields.map((f) => updateOp(f.id, { flags: flagsWith(f, FLAGS[bit], on) }));
    const label =
      fields.length === 1
        ? laterMessage("form.design.step.flags", { name: first.name })
        : laterMessage("form.design.step.moveMany", { count: fields.length });
    await this.#change(ops, label, first.name);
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
    await this.#moved([{ widget: widget.id, page: widget.page, rect }]);
  }

  /** Sets what signing the selected signature field locks. */
  async setLock(lock: DesignLock): Promise<void> {
    const field = this.#only();
    if (field === undefined) return;
    const op = updateOp(field.id, lockOp(lock));
    await this.#change([op], laterMessage("form.design.step.lock", { name: field.name }), field.name);
  }

  /** Copies the selected field under a new name, beside it. */
  async duplicate(): Promise<void> {
    const field = this.#only();
    const fields = this.#state.fields;
    if (field === undefined || fields === undefined) return;
    const shown = field.widgets.filter((w) => w.page !== undefined && w.rect !== undefined);
    const widgets = [];
    for (const widget of shown) {
      const page = widget.page === undefined ? undefined : await this.#page(widget.page);
      if (page === undefined || widget.rect === undefined) continue;
      const rect = copiedRect(widget.rect as DesignRect, page.size);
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
    const label = laterMessage("form.design.step.duplicate", { name: field.name });
    if (!(await this.#change([copyOp(field, name, widgets, WORDS)], label, name))) this.#select = undefined;
  }

  /** Deletes the selected fields, as one step. */
  async deleteSelection(): Promise<void> {
    const fields = FormDesignController.selectedFields(this.#state);
    const [first] = fields;
    if (first === undefined) return;
    const ops = fields.map((f) => ({ op: "deleteField", args: { field: f.id } }) as Op);
    const label =
      fields.length === 1
        ? laterMessage("form.design.step.delete", { name: first.name })
        : laterMessage("form.design.step.deleteMany", { count: fields.length });
    this.#choose([]);
    await this.#change(ops, label, first.name);
  }

  // Applying.

  /** The text copy new appearances are drawn in; a copy that fails is tried again. */
  #prepare(): Promise<void> {
    const client = this.#client;
    if (client === undefined) return Promise.reject(new Error("Form design has no document"));
    this.#copy ??= client.editInTextCopy().catch((e: unknown) => {
      this.#copy = undefined;
      throw e;
    });
    return this.#copy;
  }

  /**
   * Applies `ops` as one undo step, after asking when saving them would break a signature. The
   * layer and the fields are read again whether it went in or not, so what is shown is what the
   * file holds. Resolves whether the change was made.
   */
  async #change(ops: Op[], label: string, name: string): Promise<boolean> {
    try {
      if (!(await this.#confirm(ops, name))) return false;
      await this.#prepare();
      await this.#viewer.edits.apply(ops, label);
      return true;
    } catch (error) {
      reportError(error);
      return false;
    } finally {
      await this.#read();
    }
  }

  /** Whether `ops` may go in: asks when a certification or a lock breaks, and then shows the banner. */
  async #confirm(ops: Op[], name: string): Promise<boolean> {
    const client = this.#client;
    if (client === undefined || this.#agreedAll) return true;
    const violations = await client.wouldViolate(ops);
    if (violations.length === 0) return true;
    const locking = violations.some((v) => v.restriction === "fieldMdp" || v.restriction === "signedWidget");
    const yes = await this.#ask(name, locking ? "locked" : "certified");
    if (yes && this.#state.banner === undefined) {
      const kind = violations.some((v) => v.restriction === "usageRights") ? "usage-rights" : "certified";
      this.#set({ banner: { kind, violations } });
    }
    return yes;
  }

  /** Opens the conflict dialog for `label`; resolves to the person's answer. */
  #ask(label: string, kind: DesignQuestion["kind"]): Promise<boolean> {
    this.#answer?.(false);
    this.#set({ question: { label, kind } });
    return new Promise((resolve) => {
      this.#answer = (yes) => {
        this.#answer = undefined;
        this.#set({ question: undefined });
        if (yes && kind === "certified") this.#agreedAll = true;
        resolve(yes);
      };
    });
  }

  /** The conflict dialog's answer: Apply anyway (`yes`) or Cancel. */
  answer(yes: boolean): void {
    this.#answer?.(yes);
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
