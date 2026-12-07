// Form design's layer (Paper P05): every field's widgets on the page in design style, a dashed edge
// and a tint with the field's name, as buttons that select; the selected field's eight handles and
// its size chip; the guides a drag snaps to; and the draft of a field being drawn with a tool. A
// drag moves only this overlay, and the host makes one edit when the pointer is released. Handles
// are marks for the pointer (`aria-hidden`): every one has a key (Alt and the arrows) and an input
// in the inspector (WCAG 2.5.7). It sits in the page's box as the form layer does, so it follows
// zoom and rotation.

import type { Rotation } from "../layout/page-layout.js";
import type { PageLayer } from "../view/viewer.js";
import { placeBox, zoomView } from "./box.js";
import {
  DESIGN_HANDLES,
  type DesignGuide,
  type DesignHandle,
  type DesignRect,
  handlePoint,
  insidePage,
  movedRect,
  NUDGE,
  NUDGE_BIG,
  nudgedRect,
  type PageBox,
  resizedRect,
  sizeOf,
  snapMove,
  snapPoint,
  snapResize,
  spanning,
  turnBack,
} from "./form-design-geometry.js";

/** One widget the layer draws. */
export interface DesignItem {
  /** The widget's ID. */
  readonly widget: string;
  /** Its field's ID. */
  readonly field: string;
  /** The 0-based page that shows it. */
  readonly page: number;
  /** Where it is, in page space. */
  readonly rect: DesignRect;
  /** The name drawn in its box. */
  readonly name: string;
  /** What assistive technology says of it, without its state: "repair_type, dropdown". */
  readonly label: string;
  /** A signature's lock covers it: it draws with a lock, and a change asks first. */
  readonly locked: boolean;
}

/**
 * A field the page seems to ask for, outlined while suggestions are reviewed (Paper P07): a dashed
 * box with its type tag, as a button that selects it.
 *
 * @since 0.10.0
 */
export interface SuggestionMark {
  readonly id: string;
  /** The 0-based page that shows it. */
  readonly page: number;
  /** Where it would go, in page space. */
  readonly rect: DesignRect;
  /** The type tag drawn on it: "Date", "Check boxes · 2". */
  readonly tag: string;
  /** What assistive technology says of it: "Suggested date field, Date first noticed". */
  readonly label: string;
}

/** The words the layer's marks carry. */
export interface DesignWords {
  /** Added to a selected widget's name. */
  readonly selected: string;
  /** Added to a locked widget's name. */
  readonly locked: string;
  /** The size chip: "218 × 20 pt". */
  readonly size: (width: number, height: number) => string;
  /** What a key move says: "repair_type is at 101, 105 pt, 218 × 20 pt". */
  readonly moved: (name: string, x: number, y: number, width: number, height: number) => string;
  /** The placement a tool in hand shows for the keyboard, named: "Place the field at 72, 72 pt: …". */
  readonly ghost: (x: number, y: number) => string;
  /** What a key move of the placement says: "At 73, 72 pt". */
  readonly ghostAt: (x: number, y: number) => string;
}

/** A widget's mark in tab order mode: its place in the order, and a note such as "No label". */
export interface DesignBadge {
  /** 1-based. */
  readonly stop: number;
  /** Drawn beside the number when present. */
  readonly note?: string | undefined;
}

/** A field's new place, made by a drag or a key. */
export interface DesignChange {
  readonly widget: string;
  readonly page: number;
  readonly rect: DesignRect;
}

/** Where a tool drew: a rectangle dragged out, or a click (the tool's own size is the host's). */
export type DesignDraw =
  | { readonly kind: "box"; readonly page: number; readonly rect: DesignRect }
  | {
      readonly kind: "point";
      readonly page: number;
      readonly point: readonly [number, number];
      /** The keyboard placed it: the host puts the focus on the field made. */
      readonly key?: true;
    };

/** What the layer asks of its host. */
export interface FormDesignOptions {
  readonly words: DesignWords;
  /** The selection changed: these widgets are selected now. */
  readonly onSelect: (widgets: readonly string[]) => void;
  /**
   * A drag or a key moved or resized these widgets: the host makes one edit. Key presses come one
   * by one, each from where the last left the widget (`source` is "key"), so the host can make a
   * burst of them one step.
   */
  readonly onChange: (changes: readonly DesignChange[], source: "pointer" | "key") => void;
  /** Something a person who can't see the page should hear (a polite live region says it). */
  readonly onAnnounce: (text: string) => void;
  /** A tool drew on a page. */
  readonly onDraw: (draw: DesignDraw) => void;
  /** Delete or Backspace on a selected widget. */
  readonly onDelete: () => void;
  /** Escape: the host clears the selection or puts the tool down. */
  readonly onEscape: () => void;
  /** In tab order mode, a widget was clicked: the host makes it the next stop. */
  readonly onPick?: (widget: string) => void;
  /** A suggestion was chosen; `add` when Shift was held. */
  readonly onSuggestion?: (id: string, add: boolean) => void;
  /** Delete or Backspace on a suggestion's outline: the host rejects it. */
  readonly onSuggestionReject?: (id: string) => void;
}

/** What the layer needs of the viewer it sits in. */
export interface DesignViewer {
  /** Each page's size in points as the page is laid out, before the view's turn, by page index. */
  pageSizes(): readonly (PageBox | undefined)[];
  /** The view now: the pages' rotation in degrees and, when it knows, the page in view. */
  getState(): { readonly rotation: number; readonly currentPage?: number };
}

/** A drag in progress. */
type Drag =
  | { readonly kind: "move"; readonly origin: ReadonlyMap<string, DesignRect> }
  | { readonly kind: "resize"; readonly widget: string; readonly handle: DesignHandle; readonly from: DesignRect }
  | { readonly kind: "draw"; readonly from: readonly [number, number] };

/** One mounted page. */
interface PageView {
  readonly slot: HTMLElement;
  readonly box: HTMLDivElement;
  readonly surface: HTMLDivElement;
  readonly widgets: Map<string, HTMLButtonElement>;
  readonly handles: Map<DesignHandle, HTMLElement>;
  readonly chip: HTMLElement;
  readonly marks: HTMLElement;
  /** The tab order badges: outside the widgets' buttons, so a button's text stays its name. */
  readonly badges: HTMLElement;
  /** The placement a tool in hand shows for the keyboard. */
  readonly ghost: HTMLButtonElement;
  /** The suggestions' outlines, over the widgets. */
  readonly suggestions: HTMLElement;
  size: PageBox | undefined;
}

/** How far a pointer travels before a press is a drag, in CSS px. */
const DRAG_START = 3;
/** The least size of a handle's hit area, in CSS px (WCAG 2.5.8). */
const HANDLE_TARGET = 24;
/** A handle's hit area under a finger, in CSS px: the touch target (design language §8.7). */
const HANDLE_TARGET_TOUCH = 44;

/** The side of the drawn square a handle's hit area keeps over its point, in CSS px. */
const HANDLE_SQUARE = 8;

/** A handle's hit area now: larger while the main pointer is a finger. */
function handleTarget(): number {
  const coarse = typeof matchMedia === "function" && matchMedia("(pointer: coarse)").matches;
  return coarse ? HANDLE_TARGET_TOUCH : HANDLE_TARGET;
}

/** Which way a handle faces out of the field: -1, 0 or 1 across and down. */
function outward(handle: DesignHandle): readonly [number, number] {
  return [
    handle.includes("w") ? -1 : handle.includes("e") ? 1 : 0,
    handle.includes("n") ? -1 : handle.includes("s") ? 1 : 0,
  ];
}
/** The arrow keys and the screen vector each moves by. */
const ARROWS: Readonly<Record<string, readonly [number, number]>> = {
  ArrowLeft: [-1, 0],
  ArrowRight: [1, 0],
  ArrowUp: [0, -1],
  ArrowDown: [0, 1],
};

/** The form design layer of one viewer. Add it with `viewer.addLayer(layer)`. */
export class FormDesignLayer implements PageLayer {
  readonly name = "formdesign";
  readonly #viewer: DesignViewer;
  readonly #options: FormDesignOptions;
  readonly #pages = new Map<number, PageView>();
  #items: readonly DesignItem[] = [];
  #selected: readonly string[] = [];
  /** Where widgets are while a drag or a draw is on: widget ID to rectangle. */
  #live = new Map<string, DesignRect>();
  #guides: readonly DesignGuide[] = [];
  #draft: { readonly page: number; readonly rect: DesignRect } | undefined;
  #placing = false;
  /** Where the keyboard places the tool in hand: its page and rectangle, while one is. */
  #ghost: { readonly page: number; readonly rect: DesignRect } | undefined;
  #snap = true;
  /** Ends the drag in progress as a cancel, while one is. */
  #endDrag: (() => void) | undefined;
  /** The widget that takes the focus once its page is drawn again. */
  #refocus: string | undefined;
  /** Each widget's badge while tab order mode is on; undefined while it is off. */
  #badges: ReadonlyMap<string, DesignBadge> | undefined;
  /** The suggestions shown, while they are reviewed. */
  #suggestions: readonly SuggestionMark[] = [];
  /** The suggestions chosen. */
  #chosen: ReadonlySet<string> = new Set();

  constructor(viewer: DesignViewer, options: FormDesignOptions) {
    this.#viewer = viewer;
    this.#options = options;
  }

  /** Shows `items`, the widgets as read now; a drag in progress ends. */
  setItems(items: readonly DesignItem[]): void {
    const focused = this.#focusedWidget();
    if (focused !== undefined) this.#refocus = focused;
    this.#items = items;
    this.#live = new Map();
    this.#guides = [];
    this.#selected = this.#selected.filter((id) => items.some((i) => i.widget === id));
    for (const [page, view] of this.#pages) this.#render(page, view);
  }

  /** Selects `widgets` (the host chose them, for instance from the Fields tab). */
  setSelection(widgets: readonly string[]): void {
    this.#selected = widgets;
    for (const [page, view] of this.#pages) this.#layout(page, view);
  }

  /**
   * Whether a tool is on: a press on the page draws a field instead of selecting. A tool in hand
   * also shows a placement for the keyboard, `size` points across, which takes the focus: the
   * arrow keys move it and Enter places the field there.
   */
  setPlacing(on: boolean, size: readonly [number, number] = [100, 20]): void {
    this.#placing = on;
    this.#ghost = on ? this.#startGhost(size) : undefined;
    for (const [page, view] of this.#pages) {
      view.box.classList.toggle("lamina-design-placing", on);
      this.#layout(page, view);
    }
    if (this.#ghost !== undefined) this.#pages.get(this.#ghost.page)?.ghost.focus({ preventScroll: true });
  }

  /** The placement's first place: the page in view (else the first mounted), a little in from its corner. */
  #startGhost(size: readonly [number, number]): { page: number; rect: DesignRect } | undefined {
    const shown = this.#viewer.getState().currentPage;
    const page =
      shown !== undefined && this.#pages.has(shown) ? shown : [...this.#pages.keys()].sort((a, b) => a - b)[0];
    const points = page === undefined ? undefined : this.#viewer.pageSizes()[page];
    if (page === undefined || points === undefined) return undefined;
    return { page, rect: insidePage([72, 72, 72 + size[0], 72 + size[1]], points) };
  }

  /**
   * Tab order mode on with each widget's badge, or off (undefined). While it is on, a click on a
   * widget selects it and is handed to `onPick`, and nothing moves or resizes.
   */
  setTabOrder(badges: ReadonlyMap<string, DesignBadge> | undefined): void {
    this.#badges = badges;
    for (const [page, view] of this.#pages) {
      view.box.classList.toggle("lamina-design-tab-order", badges !== undefined);
      this.#layout(page, view);
    }
  }

  /** Outlines `marks` on their pages, `chosen` drawn as selected; none clears them. */
  setSuggestions(marks: readonly SuggestionMark[], chosen: ReadonlySet<string> = new Set()): void {
    this.#suggestions = marks;
    this.#chosen = chosen;
    for (const [page, view] of this.#pages) this.#renderSuggestions(page, view);
  }

  /** Snapping to the grid and other fields' edges on or off. */
  setSnap(on: boolean): void {
    this.#snap = on;
  }

  /** Focuses widget `id`'s button and brings it into view; false when its page isn't mounted. */
  focusWidget(id: string): boolean {
    const button = this.#button(id);
    if (button === undefined) {
      this.#refocus = id;
      return false;
    }
    button.focus({ preventScroll: true });
    button.scrollIntoView({ block: "nearest", inline: "nearest" });
    return true;
  }

  /** Clears every page: the layer is going. */
  destroy(): void {
    this.#endDrag?.();
    for (const [page, view] of [...this.#pages]) this.onUnmount(page, view.slot);
  }

  onMount(page: number, slot: HTMLElement): void {
    const box = document.createElement("div");
    box.className = "lamina-design-layer";
    box.classList.toggle("lamina-design-placing", this.#placing);
    box.classList.toggle("lamina-design-tab-order", this.#badges !== undefined);
    Object.assign(box.style, {
      position: "absolute",
      left: "0",
      top: "0",
      transformOrigin: "0 0",
      pointerEvents: "none",
    });
    const surface = document.createElement("div");
    surface.className = "lamina-design-surface";
    const marks = document.createElement("div");
    marks.className = "lamina-design-marks";
    const badges = document.createElement("div");
    badges.className = "lamina-design-badges";
    badges.setAttribute("aria-hidden", "true");
    const ghost = document.createElement("button");
    ghost.type = "button";
    ghost.className = "lamina-design-ghost";
    ghost.dataset.ghost = "";
    ghost.hidden = true;
    const suggestions = document.createElement("div");
    suggestions.className = "lamina-design-suggestions";
    const chip = document.createElement("span");
    chip.className = "lamina-design-chip";
    chip.setAttribute("aria-hidden", "true");
    const handles = new Map<DesignHandle, HTMLElement>();
    for (const handle of DESIGN_HANDLES) {
      const el = document.createElement("span");
      el.className = "lamina-design-handle";
      el.dataset.handle = handle;
      el.setAttribute("aria-hidden", "true");
      handles.set(handle, el);
    }
    box.append(surface, marks, badges, suggestions, ghost, ...handles.values(), chip);
    slot.append(box);
    const view: PageView = {
      slot,
      box,
      surface,
      widgets: new Map(),
      handles,
      chip,
      marks,
      badges,
      ghost,
      suggestions,
      size: undefined,
    };
    box.addEventListener("pointerdown", (event) => this.#down(page, view, event));
    box.addEventListener("keydown", (event) => this.#key(event));
    box.addEventListener("click", (event) => this.#click(event));
    box.addEventListener("focusin", (event) => this.#focused(event));
    this.#pages.set(page, view);
    this.#render(page, view);
    this.#renderSuggestions(page, view);
  }

  onUnmount(page: number, _slot: HTMLElement): void {
    const view = this.#pages.get(page);
    if (view === undefined) return;
    const focused = view.box.contains(document.activeElement) ? this.#focusedWidget() : undefined;
    if (focused !== undefined) this.#refocus = focused;
    view.box.remove();
    this.#pages.delete(page);
  }

  onZoom(page: number, _slot: HTMLElement, size: PageBox): void {
    zoomView(this.#pages, page, size, (p, view) => this.#layout(p, view));
  }

  /** The widgets of `page`, as the button of each is made. */
  #render(page: number, view: PageView): void {
    for (const button of view.widgets.values()) button.remove();
    view.widgets.clear();
    for (const item of this.#items) {
      if (item.page !== page) continue;
      const button = document.createElement("button");
      button.type = "button";
      button.className = "lamina-design-widget";
      button.dataset.widgetId = item.widget;
      button.dataset.fieldId = item.field;
      const name = document.createElement("span");
      name.className = "lamina-design-name";
      name.textContent = item.name;
      button.append(name);
      view.widgets.set(item.widget, button);
      view.box.insertBefore(button, view.marks);
    }
    this.#layout(page, view);
    const id = this.#refocus;
    const button = id === undefined ? undefined : view.widgets.get(id);
    if (button !== undefined) {
      this.#refocus = undefined;
      button.focus({ preventScroll: true });
    }
  }

  /**
   * The suggestions' outlines on `page`: each a button, with its tag beside it outside the button,
   * as decoration, so the button's name is the label alone (the rows say the type too).
   */
  #renderSuggestions(page: number, view: PageView): void {
    // The outlines are made again: the one focused keeps the focus.
    const focused = document.activeElement;
    const refocus =
      focused instanceof HTMLElement && view.suggestions.contains(focused) ? focused.dataset.suggestion : undefined;
    view.suggestions.replaceChildren();
    for (const mark of this.#suggestions) {
      if (mark.page !== page) continue;
      const button = document.createElement("button");
      button.type = "button";
      button.className = "lamina-design-suggestion";
      button.dataset.suggestion = mark.id;
      button.dataset.selected = this.#chosen.has(mark.id) ? "true" : "false";
      button.setAttribute("aria-label", mark.label);
      place(button, mark.rect);
      view.suggestions.append(button);
      if (mark.id === refocus) button.focus({ preventScroll: true });
      if (mark.tag === "") continue;
      const tag = document.createElement("span");
      tag.className = "lamina-design-suggestion-tag";
      tag.setAttribute("aria-hidden", "true");
      tag.textContent = mark.tag;
      Object.assign(tag.style, { left: `${mark.rect[0]}px`, top: `${mark.rect[1]}px` });
      view.suggestions.append(tag);
    }
  }

  /** Places every mark of `page` from the items, the selection and what a drag shows now. */
  #layout(page: number, view: PageView): void {
    const points = this.#viewer.pageSizes()[page];
    if (points === undefined || view.size === undefined) return;
    const rotation = this.#viewer.getState().rotation as Rotation;
    placeBox(view.box, points, view.size, rotation);
    const scale = this.#scale(view);
    view.box.style.setProperty("--lamina-px", `${1 / scale}px`);
    const rects = this.#rectsOn(page);
    view.badges.replaceChildren();
    for (const item of this.#items) {
      const button = view.widgets.get(item.widget);
      if (button === undefined) continue;
      const selected = this.#selected.includes(item.widget);
      place(button, rects.get(item.widget) ?? item.rect);
      button.dataset.selected = selected ? "true" : "false";
      button.dataset.locked = item.locked ? "true" : "false";
      button.setAttribute("aria-label", this.#nameOf(item, selected));
      const mark = this.#badges?.get(item.widget);
      if (mark !== undefined) view.badges.append(badge(rects.get(item.widget) ?? item.rect, mark));
    }
    this.#layoutHandles(view, rects, scale);
    this.#layoutMarks(page, view);
    this.#layoutGhost(page, view);
  }

  /** The accessible name of `item`: its label, then "selected" and "locked" when they are so. */
  #nameOf(item: DesignItem, selected: boolean): string {
    const { words } = this.#options;
    return [item.label, ...(selected ? [words.selected] : []), ...(item.locked ? [words.locked] : [])].join(", ");
  }

  /** Every widget's rectangle on `page`: the item's, or where a drag has it. */
  #rectsOn(page: number): Map<string, DesignRect> {
    const rects = new Map<string, DesignRect>();
    for (const item of this.#items)
      if (item.page === page) rects.set(item.widget, this.#live.get(item.widget) ?? item.rect);
    return rects;
  }

  /** The handles and the size chip of the one selected widget on the page; hidden otherwise. */
  #layoutHandles(view: PageView, rects: ReadonlyMap<string, DesignRect>, scale: number): void {
    // Nothing resizes in tab order mode.
    const [only] = this.#selected.length === 1 && this.#badges === undefined ? this.#selected : [];
    const rect = only === undefined ? undefined : rects.get(only);
    const target = handleTarget() / scale;
    // A target larger than the desktop's would cover a short field and its neighbours, so it moves
    // out of the field, keeping only the drawn square over the handle's point: a finger on the field
    // still moves it.
    const shift = target > HANDLE_TARGET / scale ? (target - HANDLE_SQUARE / scale) / 2 : 0;
    for (const [handle, el] of view.handles) {
      el.hidden = rect === undefined;
      if (rect === undefined) continue;
      const [x, y] = handlePoint(rect, handle);
      const [dx, dy] = outward(handle);
      Object.assign(el.style, { left: `${x}px`, top: `${y}px`, width: `${target}px`, height: `${target}px` });
      el.style.setProperty("--lamina-handle-shift-x", `${dx * shift}px`);
      el.style.setProperty("--lamina-handle-shift-y", `${dy * shift}px`);
    }
    view.chip.hidden = rect === undefined;
    if (rect === undefined) return;
    const { width, height } = sizeOf(rect);
    view.chip.textContent = this.#options.words.size(Math.round(width), Math.round(height));
    Object.assign(view.chip.style, { left: `${rect[0]}px`, top: `${rect[3] + 4 / scale}px` });
  }

  /** The keyboard placement, on the page it is on. */
  #layoutGhost(page: number, view: PageView): void {
    const ghost = this.#ghost?.page === page ? this.#ghost : undefined;
    view.ghost.hidden = ghost === undefined;
    if (ghost === undefined) return;
    place(view.ghost, ghost.rect);
    view.ghost.setAttribute(
      "aria-label",
      this.#options.words.ghost(Math.round(ghost.rect[0]), Math.round(ghost.rect[1])),
    );
  }

  /** The guides and the draft of `page`. */
  #layoutMarks(page: number, view: PageView): void {
    view.marks.replaceChildren();
    const size = view.size === undefined ? undefined : this.#viewer.pageSizes()[page];
    for (const guide of this.#guides) {
      const line = document.createElement("div");
      line.className = "lamina-design-guide";
      line.dataset.axis = guide.axis;
      const at = `${guide.at}px`;
      if (guide.axis === "x") Object.assign(line.style, { left: at, top: "0", height: `${size?.height ?? 0}px` });
      else Object.assign(line.style, { top: at, left: "0", width: `${size?.width ?? 0}px` });
      view.marks.append(line);
    }
    if (this.#draft?.page !== page) return;
    const draft = document.createElement("div");
    draft.className = "lamina-design-draft";
    place(draft, this.#draft.rect);
    view.marks.append(draft);
  }

  /** CSS px per point on `view`'s page. */
  #scale(view: PageView): number {
    const points = this.#viewer.pageSizes()[this.#pageOf(view)];
    if (points === undefined || view.size === undefined) return 1;
    const turned = this.#viewer.getState().rotation % 180 !== 0;
    return view.size.width / (turned ? points.height : points.width);
  }

  #pageOf(view: PageView): number {
    for (const [page, v] of this.#pages) if (v === view) return page;
    return -1;
  }

  #button(id: string): HTMLButtonElement | undefined {
    for (const view of this.#pages.values()) {
      const button = view.widgets.get(id);
      if (button !== undefined) return button;
    }
    return undefined;
  }

  #focusedWidget(): string | undefined {
    return document.activeElement?.closest<HTMLElement>("[data-widget-id]")?.dataset.widgetId;
  }

  #select(widgets: readonly string[]): void {
    this.setSelection(widgets);
    this.#options.onSelect(widgets);
  }

  /** A widget took the focus by key: it is the selection, so the arrow keys act on it. */
  #focused(event: FocusEvent): void {
    const id = (event.target as HTMLElement).closest<HTMLElement>("[data-widget-id]")?.dataset.widgetId;
    if (id !== undefined && !this.#selected.includes(id)) this.#select([id]);
  }

  /** Enter and Space on a widget select it; a pointer click already did. */
  #click(event: MouseEvent): void {
    const suggestion = (event.target as HTMLElement).closest<HTMLElement>("[data-suggestion]")?.dataset.suggestion;
    if (suggestion !== undefined) {
      if (event.detail === 0) this.#options.onSuggestion?.(suggestion, false);
      return;
    }
    const id = (event.target as HTMLElement).closest<HTMLElement>("[data-widget-id]")?.dataset.widgetId;
    if (id !== undefined && event.detail === 0) this.#select([id]);
  }

  /** A pointer pressed on the page: a handle resizes, a widget selects and moves, the page draws or clears. */
  #down(page: number, view: PageView, event: PointerEvent): void {
    if (event.button !== 0) return;
    const target = event.target as HTMLElement;
    const suggestion = target.closest<HTMLElement>("[data-suggestion]")?.dataset.suggestion;
    if (suggestion !== undefined) {
      // A suggestion is chosen, never moved: it isn't in the file yet.
      event.preventDefault();
      this.#options.onSuggestion?.(suggestion, event.shiftKey);
      return;
    }
    const handle = target.closest<HTMLElement>("[data-handle]")?.dataset.handle as DesignHandle | undefined;
    const widget = target.closest<HTMLElement>("[data-widget-id]")?.dataset.widgetId;
    if (this.#badges !== undefined) {
      event.preventDefault();
      if (widget === undefined) return;
      this.#select([widget]);
      this.#options.onPick?.(widget);
      return;
    }
    if (this.#placing || (widget === undefined && handle === undefined)) {
      event.preventDefault();
      if (this.#placing) this.#startDraw(page, view, event);
      else if (this.#selected.length > 0) this.#select([]);
    } else if (handle !== undefined) this.#startResize(page, view, event, handle);
    else if (widget !== undefined) this.#startMove(page, view, event, widget);
  }

  #startResize(page: number, view: PageView, event: PointerEvent, handle: DesignHandle): void {
    const widget = this.#selected[0];
    const from = widget === undefined ? undefined : this.#rectsOn(page).get(widget);
    if (widget === undefined || from === undefined) return;
    this.#track(page, view, event, { kind: "resize", widget, handle, from });
  }

  /** A press on a widget selects it (Shift adds or takes it out) and starts moving the selection. */
  #startMove(page: number, view: PageView, event: PointerEvent, widget: string): void {
    const held = this.#selected.includes(widget);
    if (event.shiftKey) this.#select(held ? this.#selected.filter((w) => w !== widget) : [...this.#selected, widget]);
    else if (!held) this.#select([widget]);
    const origin = new Map<string, DesignRect>();
    for (const [id, rect] of this.#rectsOn(page)) if (this.#selected.includes(id)) origin.set(id, rect);
    if (origin.size > 0) this.#track(page, view, event, { kind: "move", origin });
  }

  #startDraw(page: number, view: PageView, event: PointerEvent): void {
    const at = this.#pointOn(view, event);
    if (at === undefined) return;
    this.#track(page, view, event, { kind: "draw", from: this.#snapped(page, at) });
  }

  /**
   * Follows the pointer until it is released, then hands over what it did. It listens on the
   * document, not on the element pressed, so a page drawn again under the pointer (an edit's
   * redraw, an undo) can't leave the drag with no end; a cancelled pointer, Escape, the window
   * losing the focus, and the layer going all end it as a cancel.
   */
  #track(page: number, view: PageView, down: PointerEvent, drag: Drag): void {
    this.#endDrag?.();
    (down.target as HTMLElement).setPointerCapture?.(down.pointerId);
    let travelled = false;
    const move = (event: PointerEvent) => {
      const dx = event.clientX - down.clientX;
      const dy = event.clientY - down.clientY;
      if (!travelled && Math.hypot(dx, dy) < DRAG_START) return;
      travelled = true;
      this.#drag(page, view, drag, event, [dx, dy]);
    };
    const end = (event: PointerEvent | undefined, cancelled: boolean) => {
      document.removeEventListener("pointermove", move);
      document.removeEventListener("pointerup", up);
      document.removeEventListener("pointercancel", cancel);
      document.removeEventListener("keydown", onEscape, true);
      window.removeEventListener("blur", lost);
      this.#endDrag = undefined;
      this.#finish(page, view, drag, event, travelled && !cancelled);
    };
    const up = (event: PointerEvent) => end(event, false);
    const cancel = () => end(undefined, true);
    const lost = () => end(undefined, true);
    const onEscape = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      event.stopPropagation();
      event.preventDefault();
      end(undefined, true);
    };
    document.addEventListener("pointermove", move);
    document.addEventListener("pointerup", up);
    document.addEventListener("pointercancel", cancel);
    document.addEventListener("keydown", onEscape, true);
    window.addEventListener("blur", lost);
    this.#endDrag = () => end(undefined, true);
  }

  /** The screen distance (`dx`, `dy` in CSS px) as points in the page's own directions. */
  #pageDelta(view: PageView, dx: number, dy: number): readonly [number, number] {
    const scale = this.#scale(view);
    return turnBack(dx / scale, dy / scale, this.#viewer.getState().rotation);
  }

  /** The other widgets' rectangles on `page`, which edges snap to. */
  #othersOn(page: number, except: ReadonlySet<string>): DesignRect[] {
    return this.#items.filter((i) => i.page === page && !except.has(i.widget)).map((i) => i.rect);
  }

  #snapped(page: number, point: readonly [number, number]): readonly [number, number] {
    return this.#snap ? snapPoint(point, this.#othersOn(page, new Set()), true) : point;
  }

  /** Shows what the drag would make. */
  #drag(page: number, view: PageView, drag: Drag, event: PointerEvent, [dx, dy]: readonly [number, number]): void {
    const size = this.#viewer.pageSizes()[page];
    // Alt puts snapping aside for as long as it is held.
    const snap = this.#snap && !event.altKey;
    const [px, py] = this.#pageDelta(view, dx, dy);
    this.#guides = [];
    if (drag.kind === "move") {
      this.#live = this.#movedTo(page, drag.origin, px, py, snap, size);
    } else if (drag.kind === "resize") {
      const raw = resizedRect(drag.from, drag.handle, px, py);
      const result = snap
        ? snapResize(raw, drag.handle, this.#othersOn(page, new Set([drag.widget])), true)
        : { rect: raw, guides: [] };
      this.#guides = result.guides;
      this.#live = new Map([[drag.widget, result.rect]]);
    } else {
      const at = this.#pointOn(view, event);
      if (at !== undefined) this.#draft = { page, rect: spanning(drag.from, snap ? this.#snapped(page, at) : at) };
    }
    this.#layout(page, view);
  }

  /** The rectangles of a move by (`px`, `py`): the group moves together, pulled by its first widget. */
  #movedTo(
    page: number,
    origin: ReadonlyMap<string, DesignRect>,
    px: number,
    py: number,
    snap: boolean,
    size: PageBox | undefined,
  ): Map<string, DesignRect> {
    const [first] = origin.values();
    if (first === undefined) return new Map();
    let dx = px;
    let dy = py;
    if (snap) {
      const snapped = snapMove(movedRect(first, px, py), this.#othersOn(page, new Set(origin.keys())), true);
      dx = snapped.rect[0] - first[0];
      dy = snapped.rect[1] - first[1];
      this.#guides = snapped.guides;
    }
    const live = new Map<string, DesignRect>();
    for (const [id, rect] of origin)
      live.set(id, size === undefined ? movedRect(rect, dx, dy) : insidePage(movedRect(rect, dx, dy), size));
    return live;
  }

  /** The pointer's place in page space, or undefined when the page isn't measurable. */
  #pointOn(view: PageView, event: PointerEvent): readonly [number, number] | undefined {
    const bounds = view.slot.getBoundingClientRect();
    const points = this.#viewer.pageSizes()[this.#pageOf(view)];
    if (points === undefined || bounds.width === 0 || bounds.height === 0) return undefined;
    const fx = (event.clientX - bounds.left) / bounds.width;
    const fy = (event.clientY - bounds.top) / bounds.height;
    // The page's centre is the turn's: the vector from it turned back, then out from it again.
    const [tx, ty] = turnBack(fx - 0.5, fy - 0.5, this.#viewer.getState().rotation);
    const [x, y] = [tx + 0.5, ty + 0.5];
    return [x * points.width, y * points.height];
  }

  /** The pointer was released (or the drag was cancelled): hand over the change, or put everything back. */
  #finish(page: number, view: PageView, drag: Drag, event: PointerEvent | undefined, travelled: boolean): void {
    const live = this.#live;
    const draft = this.#draft;
    this.#guides = [];
    this.#draft = undefined;
    if (drag.kind === "draw") {
      this.#layout(page, view);
      if (travelled && draft !== undefined) this.#drawn({ kind: "box", page, rect: draft.rect });
      else if (!travelled && event?.type === "pointerup") {
        const at = this.#pointOn(view, event);
        if (at !== undefined) this.#drawn({ kind: "point", page, point: this.#snapped(page, at) });
      }
      return;
    }
    if (!travelled || live.size === 0) {
      this.#live = new Map();
      this.#layout(page, view);
      return;
    }
    // The rectangles stay where the drag left them until the host shows what the edit made.
    this.#layout(page, view);
    this.#options.onChange(
      [...live].map(([widget, rect]) => ({ widget, page, rect })),
      "pointer",
    );
  }

  #drawn(draw: DesignDraw): void {
    this.#options.onDraw(draw);
  }

  /**
   * A key on suggestion `id`'s outline. It isn't a widget, so the keys that move or delete the
   * selection pass it by: Delete rejects the suggestion, and Escape lets go as on a widget.
   */
  #suggestionKey(event: KeyboardEvent, id: string): void {
    if (event.key === "Delete" || event.key === "Backspace") {
      event.preventDefault();
      this.#options.onSuggestionReject?.(id);
    } else if (event.key === "Escape") {
      this.#options.onEscape();
    }
  }

  /** Arrow keys move the selection (Shift: 10 points), with Alt resize it; Delete removes it; Escape lets go. */
  #key(event: KeyboardEvent): void {
    if ((event.target as HTMLElement).closest("[data-ghost]") !== null) {
      this.#ghostKey(event);
      return;
    }
    const suggestion = (event.target as HTMLElement).closest<HTMLElement>("[data-suggestion]")?.dataset.suggestion;
    if (suggestion !== undefined) {
      this.#suggestionKey(event, suggestion);
      return;
    }
    const arrow = ARROWS[event.key];
    if (this.#badges !== undefined) {
      // Tab order mode moves and deletes nothing: Escape is the one key it takes.
      if (event.key === "Escape") this.#options.onEscape();
      return;
    }
    if (arrow === undefined) {
      if (event.key === "Delete" || event.key === "Backspace") {
        event.preventDefault();
        this.#options.onDelete();
      } else if (event.key === "Escape") this.#options.onEscape();
      return;
    }
    if (event.ctrlKey || event.metaKey || this.#selected.length === 0) return;
    event.preventDefault();
    this.#nudge(event, arrow);
  }

  /** Moves (or with Alt resizes) the selection by one arrow key press, from where the last press left it. */
  #nudge(event: KeyboardEvent, arrow: readonly [number, number]): void {
    const step = event.shiftKey ? NUDGE_BIG : NUDGE;
    const screen: readonly [number, number] = [arrow[0] * step, arrow[1] * step];
    const rotation = this.#viewer.getState().rotation;
    const changes: DesignChange[] = [];
    for (const item of this.#items) {
      if (!this.#selected.includes(item.widget)) continue;
      // From where the last key press left it: a second press before the edit shows starts there.
      const now = this.#live.get(item.widget) ?? item.rect;
      const moved = nudgedRect(now, screen, event.altKey, rotation);
      const size = this.#viewer.pageSizes()[item.page];
      const rect = size === undefined ? moved : insidePage(moved, size);
      this.#live.set(item.widget, rect);
      changes.push({ widget: item.widget, page: item.page, rect });
    }
    if (changes.length === 0) return;
    for (const [page, view] of this.#pages) this.#layout(page, view);
    const [first] = changes;
    const item = this.#items.find((i) => i.widget === first?.widget);
    if (first !== undefined && item !== undefined) {
      const [x0, y0, x1, y1] = first.rect;
      this.#options.onAnnounce(
        this.#options.words.moved(item.name, Math.round(x0), Math.round(y0), Math.round(x1 - x0), Math.round(y1 - y0)),
      );
    }
    this.#options.onChange(changes, "key");
  }

  /** The keys of the keyboard placement: arrows move it, Enter or Space places the field there, Escape puts the tool down. */
  #ghostKey(event: KeyboardEvent): void {
    const ghost = this.#ghost;
    if (ghost === undefined) return;
    const arrow = ARROWS[event.key];
    if (event.key === "Escape") this.#options.onEscape();
    else if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      this.#options.onDraw({ kind: "point", page: ghost.page, point: [ghost.rect[0], ghost.rect[1]], key: true });
    } else if (arrow !== undefined && !event.ctrlKey && !event.metaKey) {
      event.preventDefault();
      const step = event.shiftKey ? NUDGE_BIG : NUDGE;
      const size = this.#viewer.pageSizes()[ghost.page];
      const [dx, dy] = turnBack(arrow[0] * step, arrow[1] * step, this.#viewer.getState().rotation);
      const moved = movedRect(ghost.rect, dx, dy);
      const rect = size === undefined ? moved : insidePage(moved, size);
      this.#ghost = { page: ghost.page, rect };
      const view = this.#pages.get(ghost.page);
      if (view !== undefined) this.#layout(ghost.page, view);
      this.#options.onAnnounce(this.#options.words.ghostAt(Math.round(rect[0]), Math.round(rect[1])));
    }
  }
}

/** The badge of `mark`, on the top-left corner of widget box `rect`. Decoration: the order is the list's. */
function badge([x0, y0]: DesignRect, mark: DesignBadge): HTMLElement {
  const el = document.createElement("span");
  el.className = "lamina-design-badge";
  Object.assign(el.style, { left: `${x0}px`, top: `${y0}px` });
  const stop = document.createElement("span");
  stop.className = "lamina-design-badge-stop";
  stop.textContent = String(mark.stop);
  el.append(stop);
  if (mark.note !== undefined) {
    const note = document.createElement("span");
    note.className = "lamina-design-badge-note";
    note.textContent = mark.note;
    el.append(note);
  }
  return el;
}

/** Puts `el` at `rect` in the page's box. */
function place(el: HTMLElement, [x0, y0, x1, y1]: DesignRect): void {
  Object.assign(el.style, { left: `${x0}px`, top: `${y0}px`, width: `${x1 - x0}px`, height: `${y1 - y0}px` });
}
