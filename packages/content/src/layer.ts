// Edit mode's marks over each page (Paper A01, A02): the selected object's frame with its eight
// handles and the turning handle, the dashed snap guides while a drag is near one, the outline of
// what a tool is drawing, and the box text is typed into. It is a viewer layer (`PageLayer`), a
// DOM overlay above the page, so a drag moves only the overlay and the page redraws once, when
// the edit is made. Handles are marks for the pointer (`aria-hidden`): every handle's
// action also has an inspector field and a key (WCAG 2.5.7). Positions are fractions of the page
// as shown, so they follow the zoom and the view's turn with no work. Its styles are
// `@laminapdf/content/layer.css`, which the app that mounts Edit mode imports.

import type { PathOutline } from "@laminapdf/sdk";
import { laterMessage } from "@laminapdf/ui/editing";
import type { Viewer } from "@laminapdf/viewer";
import type { Anchor } from "./edit-points.ts";
import {
  type Box,
  corners,
  type Guide,
  HANDLES,
  type HandleName,
  handlePoint,
  type Matrix,
  type Point,
  turnPoint,
} from "./geometry.ts";
import {
  type Shape,
  ShapeGroup,
  SVG_NS,
  writeAttribute,
  writeHidden,
  writeStyle,
  writeStyles,
  writeText,
} from "./kept-dom.ts";
import { lineWidth } from "./text-measure.ts";

/** What the layer asks of Edit mode. */
export interface LayerHost {
  /** Page `page`'s size in points as shown (before the view's turn), once known. */
  pageSize(page: number): { readonly width: number; readonly height: number } | undefined;
  /** A pointer went down on a handle (`turn` for the turning handle) of the selection. */
  onHandle(handle: HandleName | "turn", event: PointerEvent): void;
  /** A pointer went down on an anchor (`anchor`) or on one of the selected anchor's handles of the path whose points are edited. */
  onPoint(kind: PointKind, step: number, event: PointerEvent): void;
  /** The text being typed changed. */
  onType(text: string): void;
  /** The box typed into got the focus. */
  onTypeResume(): void;
  /** Typing ends: Escape, a click away, or a tool change. */
  onTypeEnd(why: "escape" | "away", next: Element | null): void;
  /** The text typed into a line of the page's own text changed. */
  onRunType(text: string): void;
  /** A key that ends or moves typing in a line of the page's own text. */
  onRunKey(key: "enter" | "escape" | "tab" | "shift-tab"): void;
  /** The line of the page's own text lost the focus. */
  onRunBlur(next: Element | null): void;
}

/** What a pointer can take hold of while a path's points are edited. */
type PointKind = "anchor" | "in" | "out";

/** The points of the path being edited (Paper A05, Edit points): its outline, every anchor, and the selected anchor's handles. */
export interface PointsView {
  readonly page: number;
  readonly outline: PathOutline;
  readonly anchors: readonly Anchor[];
  /** The step of the selected anchor. */
  readonly selected: number;
}

/** What is outlined while a tool draws. */
export type Draft =
  | { readonly page: number; readonly kind: "box"; readonly box: Box }
  | { readonly page: number; readonly kind: "ellipse"; readonly box: Box }
  | { readonly page: number; readonly kind: "line"; readonly from: Point; readonly to: Point }
  | { readonly page: number; readonly kind: "polygon"; readonly points: readonly Point[]; readonly closed: boolean };

/** The box text is typed into. */
export interface EditorView {
  readonly page: number;
  /** In page space: its left, top and width; the height follows the text. */
  readonly rect: Box;
  readonly text: string;
  readonly label: string;
  /** CSS for the text, at 1 point = 1 unit. */
  readonly style: {
    readonly family: string;
    readonly size: number;
    readonly color: string;
    readonly bold: boolean;
    readonly italic: boolean;
    readonly align: "left" | "center" | "right";
  };
}

/** The box a line of the page's own text is typed into: over the line, in its look. */
export interface RunEditorView {
  readonly page: number;
  /** The line's box in page space. */
  readonly box: Box;
  readonly text: string;
  /** Bumped when the text is set from outside the box, so the box shows it. */
  readonly version: number;
  readonly label: string;
  readonly family: string;
  /** In points. */
  readonly size: number;
  readonly bold: boolean;
  readonly italic: boolean;
}

/** What Edit text draws: outlines of the lines that can be edited, the pick and the box typed into. */
export interface TextView {
  /** Every line of text that can be edited, by page: dashed outlines. */
  readonly outlines: ReadonlyMap<number, readonly Box[]>;
  /** The picked lines. */
  readonly picked: readonly { readonly page: number; readonly box: Box }[];
  /** The line under the pointer. */
  readonly hover?: { readonly page: number; readonly box: Box };
  readonly editor?: RunEditorView;
}

/** What the layer draws. */
export interface LayerView {
  readonly selection?: {
    readonly page: number;
    readonly frame: Matrix;
    readonly handles: readonly HandleName[];
    readonly turn: boolean;
    /** Locked: the frame shows but there are no handles. */
    readonly locked: boolean;
  };
  readonly guides?: { readonly page: number; readonly guides: readonly Guide[] };
  /** The box of the object under the pointer: a 1 px outline, no handles. */
  readonly hover?: { readonly page: number; readonly box: Box };
  readonly draft?: Draft;
  readonly editor?: EditorView;
  readonly text?: TextView;
  readonly points?: PointsView;
}

/** A page's size: in points as the document has it, or in CSS px as the viewer shows it. */
interface Size {
  readonly width: number;
  readonly height: number;
}

/** The size drawn with on a page whose size isn't known: its view is empty, so nothing asks for a point of it. */
const NO_SIZE: Size = { width: 0, height: 0 };

/** A line between two points of the page as shown: a stem, a snap guide. */
interface Segment {
  readonly from: Point;
  readonly to: Point;
}

/** The SVG of one page's overlay, part by part in painting order, each kept from frame to frame. */
interface Shapes {
  /** The selection's frame and the turning handle's stem. */
  readonly selection: ShapeGroup;
  /** The outline of the path whose points are edited, and the selected anchor's stems. */
  readonly points: ShapeGroup;
  readonly hover: ShapeGroup;
  readonly guides: ShapeGroup;
  readonly draft: ShapeGroup;
  /** Edit text's dashed outlines of the lines that can be edited. */
  readonly outlines: ShapeGroup;
  readonly textHover: ShapeGroup;
  readonly picks: ShapeGroup;
}

/** The font a line of the page's own text is typed in, and the line's width: what the box is fitted to. */
interface RunFit {
  /** In CSS px, as are `least`. */
  readonly size: number;
  readonly family: string;
  readonly bold: boolean;
  readonly italic: boolean;
  /** The line's width: the box is never narrower. */
  readonly least: number;
}

/** One page's overlay. */
interface Slot {
  readonly root: HTMLElement;
  readonly shapes: Shapes;
  readonly handles: Map<HandleName | "turn", HTMLElement>;
  /** The marks for the anchors and handles of the points being edited, made as they are needed. */
  readonly points: HTMLElement[];
  readonly editor: HTMLTextAreaElement;
  /** The box a line of the page's own text is typed into. */
  readonly runEditor: HTMLInputElement;
  runFit: RunFit | undefined;
  readonly labels: HTMLElement;
  /** The rectangle of the added box the editor last showed: another one is another box. */
  box: EditorView["rect"] | undefined;
  /** The version of the text the run editor last showed. */
  shown: number;
  /** The page's CSS width as the viewer last gave it (0 before it has): the scale is read from it, not from the layout. */
  width: number;
  /** The view's turn the slot was last drawn at: a turn that keeps the page's size draws every part again too. */
  rotation: number;
}

/** What of a view is on one page. */
interface PageParts {
  readonly selection: LayerView["selection"];
  readonly points: PointsView | undefined;
  readonly hover: Box | undefined;
  readonly guides: readonly Guide[] | undefined;
  readonly draft: Draft | undefined;
  readonly editor: EditorView | undefined;
  readonly outlines: readonly Box[] | undefined;
  readonly textHover: Box | undefined;
  readonly picks: readonly Box[];
  readonly runEditor: RunEditorView | undefined;
}

/** A point of the page (page space) as a fraction of the page as shown, in a view turned by `rotation`. */
function shownFraction(point: Point, size: Size, rotation: number): Point {
  const x = point.x / size.width;
  const y = point.y / size.height;
  switch (rotation) {
    case 90:
      return { x: 1 - y, y: x };
    case 180:
      return { x: 1 - x, y: 1 - y };
    case 270:
      return { x: y, y: 1 - x };
    default:
      return { x, y };
  }
}

/**
 * The layer's DOM, one overlay per mounted page. A view is drawn in the next animation frame, so
 * the many pointer moves a frame can bring write the DOM once; `flush` draws at once. Only the
 * pages the view names, or the last view drawn named, are drawn, and each part of a page's overlay
 * keeps its nodes and writes only what changed.
 */
export class ContentLayer {
  readonly name = "content";
  readonly #viewer: Viewer;
  readonly #host: LayerHost;
  readonly #slots = new Map<number, Slot>();
  /** The view to draw. */
  #view: LayerView = {};
  /** The view the overlays show: the pages it names are drawn again to take its marks off. */
  #drawn: LayerView = {};
  /** Pages mounted, zoomed or invalidated since the last frame: drawn whatever the views name. */
  readonly #stale = new Set<number>();
  /** The animation frame that draws the view, while one is asked for. */
  #frame: number | undefined;
  #stop: (() => void) | undefined;

  constructor(viewer: Viewer, host: LayerHost) {
    this.#viewer = viewer;
    this.#host = host;
  }

  /** Mounts the layer in the viewer. */
  attach(): void {
    this.#stop = this.#viewer.addLayer(this);
  }

  /** Takes it out again. */
  detach(): void {
    this.#stop?.();
    this.#stop = undefined;
    if (this.#frame !== undefined) cancelAnimationFrame(this.#frame);
    this.#frame = undefined;
    this.#slots.clear();
    this.#stale.clear();
    this.#drawn = {};
  }

  /** The page's overlay element, to measure it against the pointer. */
  rectOf(page: number): DOMRect | undefined {
    return this.#slots.get(page)?.root.getBoundingClientRect();
  }

  /** The text being typed, as it stands in the box. */
  typed(): string {
    this.flush();
    for (const slot of this.#slots.values()) if (slot.root.dataset.typing === "") return slot.editor.value;
    return "";
  }

  /** The box text is typed into measured, in page points: its content's height. */
  typedHeight(page: number): number {
    this.flush();
    const slot = this.#slots.get(page);
    const size = this.#host.pageSize(page);
    if (slot === undefined || size === undefined) return 0;
    const scale = this.#scale(slot, size);
    return scale === 0 ? 0 : slot.editor.scrollHeight / scale;
  }

  /** Puts the caret in the box. */
  focusEditor(): void {
    this.flush();
    for (const slot of this.#slots.values()) {
      if (slot.root.dataset.typing === "") {
        slot.editor.focus({ preventScroll: true });
        const end = slot.editor.value.length;
        slot.editor.setSelectionRange(end, end);
      }
    }
  }

  /** Puts `text` into the box at the caret. */
  insertAtCaret(text: string): void {
    this.flush();
    for (const slot of this.#slots.values()) {
      if (slot.root.dataset.typing !== "") continue;
      const e = slot.editor;
      const [from, to] = [e.selectionStart, e.selectionEnd];
      e.setRangeText(text, from, to, "end");
      e.dispatchEvent(new Event("input", { bubbles: true }));
      e.focus({ preventScroll: true });
    }
  }

  /**
   * Draws `view` in the next animation frame. A box to type into that opens, closes or moves to
   * another line does so at once: the next key must reach the box, and the text, the view now has.
   */
  show(view: LayerView): void {
    const [line, drawnLine] = [view.text?.editor, this.#drawn.text?.editor];
    const typingChanged =
      view.editor?.rect !== this.#drawn.editor?.rect ||
      line?.page !== drawnLine?.page ||
      line?.version !== drawnLine?.version ||
      String(line?.box) !== String(drawnLine?.box);
    this.#view = view;
    this.#askFrame();
    if (typingChanged) this.flush();
  }

  /** Draws the view now, if a frame was to draw it: for what must be on screen, or measured, at once. */
  flush(): void {
    if (this.#frame === undefined) return;
    cancelAnimationFrame(this.#frame);
    this.#frame = undefined;
    const pages = new Set([...pagesOf(this.#view), ...pagesOf(this.#drawn), ...this.#stale]);
    this.#stale.clear();
    this.#drawn = this.#view;
    for (const page of pages) {
      const slot = this.#slots.get(page);
      if (slot !== undefined) this.#draw(page, slot);
    }
  }

  #askFrame(): void {
    this.#frame ??= requestAnimationFrame(() => this.flush());
  }

  onMount(page: number, element: HTMLElement): void {
    const root = document.createElement("div");
    root.className = "lamina-content";
    const svg = document.createElementNS(SVG_NS, "svg");
    svg.setAttribute("class", "lamina-content-svg");
    svg.setAttribute("viewBox", "0 0 1 1");
    svg.setAttribute("preserveAspectRatio", "none");
    svg.setAttribute("aria-hidden", "true");
    const labels = document.createElement("div");
    labels.className = "lamina-content-labels";
    labels.setAttribute("aria-hidden", "true");
    const editor = this.#makeEditor(() => this.#fit(slot));
    const handles = new Map<HandleName | "turn", HTMLElement>();
    root.append(svg, labels);
    for (const name of [...HANDLES, "turn" as const]) {
      const handle = document.createElement("div");
      handle.className = name === "turn" ? "lamina-content-handle lamina-content-turn" : "lamina-content-handle";
      handle.dataset.contentHandle = name;
      handle.setAttribute("aria-hidden", "true");
      handle.hidden = true;
      handle.addEventListener("pointerdown", (event) => {
        if (event.button !== 0) return;
        event.preventDefault();
        event.stopPropagation();
        this.#host.onHandle(name, event);
      });
      handles.set(name, handle);
      root.append(handle);
    }
    const runEditor = this.#makeRunEditor(() => this.#fitRun(slot));
    root.append(editor, runEditor);
    element.append(root);
    const slot: Slot = {
      root,
      shapes: makeShapes(svg),
      handles,
      points: [],
      editor,
      runEditor,
      runFit: undefined,
      labels,
      box: undefined,
      shown: -1,
      width: 0,
      rotation: 0,
    };
    this.#slots.set(page, slot);
    this.#stale.add(page);
    this.#askFrame();
  }

  /** The box for typing an added text box's text; `fit` grows it to what is typed. */
  #makeEditor(fit: () => void): HTMLTextAreaElement {
    const editor = document.createElement("textarea");
    editor.className = "lamina-content-editor";
    editor.spellcheck = true;
    editor.rows = 1;
    editor.hidden = true;
    editor.addEventListener("input", () => {
      this.#host.onType(editor.value);
      fit();
    });
    editor.addEventListener("keydown", (event) => {
      if (event.key === "Escape") {
        event.preventDefault();
        event.stopPropagation();
        this.#host.onTypeEnd("escape", null);
      }
    });
    editor.addEventListener("focus", () => this.#host.onTypeResume());
    editor.addEventListener("blur", (event) => {
      // A box taken off the page loses the focus too; there is nothing of its to end.
      if (!editor.hidden) this.#host.onTypeEnd("away", event.relatedTarget as Element | null);
    });
    return editor;
  }

  /** The one-line box for typing into the page's own text; its keys end or move the typing, and `fit` widens it to what is typed. */
  #makeRunEditor(fit: () => void): HTMLInputElement {
    const input = document.createElement("input");
    input.type = "text";
    input.className = "lamina-content-editor lamina-content-run-editor";
    input.spellcheck = false;
    input.autocomplete = "off";
    // The notice in the inspector (a substitution, text that can't be saved) describes the box.
    input.setAttribute("aria-describedby", "lamina-text-notice");
    input.addEventListener("input", () => {
      this.#host.onRunType(input.value);
      fit();
    });
    input.addEventListener("keydown", (event) => {
      const key = runKeyOf(event);
      if (key === undefined || event.isComposing) return;
      event.preventDefault();
      event.stopPropagation();
      this.#host.onRunKey(key);
    });
    input.addEventListener("blur", (event) => this.#host.onRunBlur(event.relatedTarget as Element | null));
    input.hidden = true;
    return input;
  }

  /** Widens the box to its text, never narrower than the line it covers. */
  #fitRun(slot: Slot): void {
    const fit = slot.runFit;
    if (fit === undefined) return;
    const wide = lineWidth(slot.runEditor.value, fit.size, fit.family, fit.bold, fit.italic);
    writeStyle(slot.runEditor, "inline-size", `${Math.max(fit.least, Math.ceil(wide) + 6)}px`);
  }

  /** Puts the caret in the box typed into a line of the page's own text. */
  focusRunEditor(): void {
    this.flush();
    for (const slot of this.#slots.values()) {
      if (slot.runEditor.hidden) continue;
      slot.runEditor.focus({ preventScroll: true });
      slot.runEditor.select();
    }
  }

  onUnmount(page: number): void {
    this.#slots.get(page)?.root.remove();
    this.#slots.delete(page);
    this.#stale.delete(page);
  }

  onZoom(page: number, _element: HTMLElement, size: Size): void {
    const slot = this.#slots.get(page);
    if (slot === undefined) return;
    slot.width = size.width;
    for (const group of Object.values(slot.shapes)) group.forget();
    this.#stale.add(page);
    this.#askFrame();
  }

  /**
   * The page's content changed (an edit). The overlay draws the view, not the page, so the slot
   * stays, and with it the box being typed into, its focus and its caret; a new size is a zoom.
   */
  onInvalidate(page: number, element: HTMLElement, size: Size): void {
    this.onZoom(page, element, size);
  }

  /** CSS px per point on `slot`'s page. */
  #scale(slot: Slot, size: Size): number {
    const shownWidth = this.#viewer.getState().rotation % 180 === 0 ? size.width : size.height;
    // Before the viewer has given the page's size, the layout has it.
    const cssWidth = slot.width > 0 ? slot.width : slot.root.clientWidth;
    return shownWidth === 0 ? 0 : cssWidth / shownWidth;
  }

  /** Grows the box to the text typed in it, up to the bottom of the page. */
  #fit(slot: Slot): void {
    slot.editor.style.blockSize = "auto";
    slot.editor.style.blockSize = `${slot.editor.scrollHeight}px`;
  }

  #draw(page: number, slot: Slot): void {
    const size = this.#host.pageSize(page);
    // Without the page's size, nothing is drawn on it.
    const parts = partsOn(size === undefined ? {} : this.#view, page);
    const pageSize = size ?? NO_SIZE;
    const rotation = this.#viewer.getState().rotation;
    if (rotation !== slot.rotation) {
      slot.rotation = rotation;
      for (const group of Object.values(slot.shapes)) group.forget();
    }
    const at = (p: Point) => shownFraction(p, pageSize, rotation);
    const { selection, points } = parts;
    const turn = selection === undefined ? undefined : this.#turnStem(slot, selection, pageSize, at);
    slot.shapes.selection.draw(selection, () => (selection === undefined ? [] : selectionShapes(selection, turn, at)));
    this.#placeHandles(slot, selection, turn, at);
    slot.shapes.points.draw(points, () => (points === undefined ? [] : pointShapes(points, at)));
    this.#placeMarks(slot, points, at);
    slot.shapes.hover.draw(parts.hover, () =>
      parts.hover === undefined ? [] : [boxShape(parts.hover, "lamina-content-hover", at)],
    );
    slot.shapes.guides.draw(parts.guides, () => (parts.guides ?? []).map((guide) => guideShape(guide, pageSize, at)));
    this.#placeGuideLabels(slot, parts.guides ?? [], pageSize, at);
    slot.shapes.draft.draw(parts.draft, () => (parts.draft === undefined ? [] : [draftShape(parts.draft, at)]));
    slot.shapes.outlines.draw(parts.outlines, () => outlineShapes(parts.outlines ?? [], at));
    slot.shapes.textHover.draw(parts.textHover, () =>
      parts.textHover === undefined ? [] : [boxShape(parts.textHover, "lamina-content-hover", at)],
    );
    slot.shapes.picks.draw(parts.picks, () => parts.picks.map((box) => boxShape(box, "lamina-content-frame", at)));
    this.#showEditor(slot, parts.editor, pageSize, at);
    this.#showRunEditor(slot, parts.runEditor, pageSize, at);
  }

  /** Where the turning handle's stem runs, when the selection has one: 24 points beyond the top edge, which is 24 CSS px at 100 %. */
  #turnStem(
    slot: Slot,
    selection: NonNullable<LayerView["selection"]>,
    size: Size,
    at: (p: Point) => Point,
  ): Segment | undefined {
    if (selection.locked || !selection.turn) return undefined;
    const beyond = turnPoint(selection.frame, 24 / (this.#scale(slot, size) || 1));
    return { from: at(handlePoint(selection.frame, "n")), to: at(beyond) };
  }

  /** The selection's handles and the turning handle at the end of `turn`; the rest hidden. */
  #placeHandles(
    slot: Slot,
    selection: LayerView["selection"],
    turn: { readonly to: Point } | undefined,
    at: (p: Point) => Point,
  ): void {
    const shown = new Map<HandleName | "turn", Point>();
    if (selection !== undefined && !selection.locked) {
      for (const name of selection.handles) shown.set(name, at(handlePoint(selection.frame, name)));
    }
    if (turn !== undefined) shown.set("turn", turn.to);
    for (const [name, handle] of slot.handles) {
      const point = shown.get(name);
      if (point === undefined) writeHidden(handle, true);
      else place(handle, point);
    }
  }

  /** The mark number `n` for an anchor or a handle, made the first time it is needed. */
  #mark(slot: Slot, n: number): HTMLElement {
    const known = slot.points[n];
    if (known !== undefined) return known;
    const mark = document.createElement("div");
    mark.setAttribute("aria-hidden", "true");
    mark.addEventListener("pointerdown", (event) => {
      if (event.button !== 0) return;
      event.preventDefault();
      event.stopPropagation();
      // #placeMarks writes `data-point`, always a PointKind.
      this.#host.onPoint(mark.dataset.point as PointKind, Number(mark.dataset.step), event);
    });
    slot.points[n] = mark;
    slot.root.append(mark);
    return mark;
  }

  /** The anchors of the path being edited as squares and the selected anchor's handles as circles; marks left over hidden. */
  #placeMarks(slot: Slot, view: PointsView | undefined, at: (p: Point) => Point): void {
    let n = 0;
    const put = (kind: PointKind, step: number, to: Point, selected: boolean): void => {
      const mark = this.#mark(slot, n);
      n += 1;
      writeAttribute(
        mark,
        "class",
        `lamina-content-point lamina-content-point-${kind}${selected ? " is-selected" : ""}`,
      );
      writeAttribute(mark, "data-point", kind);
      writeAttribute(mark, "data-step", String(step));
      place(mark, at(to));
    };
    for (const anchor of view?.anchors ?? []) {
      const selected = anchor.step === view?.selected;
      if (selected) {
        if (anchor.inHandle !== undefined) put("in", anchor.step, anchor.inHandle, false);
        if (anchor.outHandle !== undefined) put("out", anchor.step, anchor.outHandle, false);
      }
      put("anchor", anchor.step, anchor.at, selected);
    }
    for (const mark of slot.points.slice(n)) writeHidden(mark, true);
  }

  /** The label of each snap guide a drag is on, in the margin where the guide starts. */
  #placeGuideLabels(slot: Slot, guides: readonly Guide[], size: Size, at: (p: Point) => Point): void {
    // The labels box holds only the labels made here.
    const kept = [...slot.labels.children] as HTMLElement[];
    guides.forEach((guide, i) => {
      let label = kept[i];
      if (label === undefined) {
        label = document.createElement("span");
        label.className = "lamina-content-guide-label";
        slot.labels.append(label);
      }
      writeText(label, laterMessage(`content.guide.${guide.kind}`));
      place(label, guideEnds(guide, size, at).from);
    });
    for (const extra of kept.slice(guides.length)) extra.remove();
  }

  /** Shows the box text is typed into, sized to the page's scale, or hides it. */
  #showEditor(slot: Slot, editor: EditorView | undefined, size: Size, at: (p: Point) => Point): void {
    const e = slot.editor;
    const typing = editor !== undefined;
    if ((slot.root.dataset.typing === "") !== typing) {
      if (typing) slot.root.dataset.typing = "";
      else delete slot.root.dataset.typing;
    }
    if (editor === undefined) {
      if (!e.hidden) {
        e.hidden = true;
        // At once, not when the browser gets to it: a box opened next must be given its own text.
        e.blur();
      }
      return;
    }
    const [x0, y0, x1] = editor.rect;
    const origin = at({ x: x0, y: y0 });
    const scale = this.#scale(slot, size);
    // A view turned a quarter or more turns the typed text with the page: about the box's top-left corner.
    const turn = this.#viewer.getState().rotation;
    writeHidden(e, false);
    const restyled = writeStyles(e, {
      ...turnedAt(origin, turn),
      "inline-size": `${(x1 - x0) * scale}px`,
      "font-family": editor.style.family,
      "font-size": `${editor.style.size * scale}px`,
      color: editor.style.color,
      "font-weight": editor.style.bold ? "700" : "400",
      "font-style": editor.style.italic ? "italic" : "normal",
      "text-align": editor.style.align,
    });
    writeAttribute(e, "aria-label", editor.label);
    // Another box takes its own text, focused or not; the same one keeps what it holds, which is
    // what was typed, even without the focus (the inspector or the symbol picker has it) and even
    // when the keys came without an input event, as WebKitGTK's and WebView2's WebDriver send them.
    const another = slot.box !== editor.rect;
    if (another) e.value = editor.text;
    slot.box = editor.rect;
    // Fitting reads the box's layout, so only a box whose look or text changed is fitted again.
    if (restyled || another) this.#fit(slot);
  }

  /** Shows the box a line is typed into: over the line, at its size at this zoom, in its look; or hides it. */
  #showRunEditor(slot: Slot, editor: RunEditorView | undefined, size: Size, at: (p: Point) => Point): void {
    const e = slot.runEditor;
    if (editor === undefined) {
      writeHidden(e, true);
      return;
    }
    const [x0, y0, x1, y1] = editor.box;
    const origin = at({ x: x0, y: y0 });
    const scale = this.#scale(slot, size);
    const turn = this.#viewer.getState().rotation;
    writeHidden(e, false);
    writeStyles(e, {
      ...turnedAt(origin, turn),
      "block-size": `${Math.max((y1 - y0) * scale, 4)}px`,
      "line-height": `${Math.max((y1 - y0) * scale - 2, 2)}px`,
      "font-family": editor.family,
      "font-size": `${editor.size * scale}px`,
      "font-weight": editor.bold ? "700" : "400",
      "font-style": editor.italic ? "italic" : "normal",
    });
    writeAttribute(e, "aria-label", editor.label);
    slot.runFit = {
      size: editor.size * scale,
      family: editor.family,
      bold: editor.bold,
      italic: editor.italic,
      least: (x1 - x0) * scale,
    };
    // The box shows the text the controller holds when it is set from outside (Revert) or is new.
    if (slot.shown !== editor.version || (e.value !== editor.text && document.activeElement !== e)) {
      e.value = editor.text;
      slot.shown = editor.version;
    }
    this.#fitRun(slot);
  }
}

/** The parts of a page's SVG, made in painting order. */
function makeShapes(svg: SVGSVGElement): Shapes {
  return {
    selection: new ShapeGroup(svg),
    points: new ShapeGroup(svg),
    hover: new ShapeGroup(svg),
    guides: new ShapeGroup(svg),
    draft: new ShapeGroup(svg),
    outlines: new ShapeGroup(svg),
    textHover: new ShapeGroup(svg),
    picks: new ShapeGroup(svg),
  };
}

/** The pages `view` draws on. */
function pagesOf(view: LayerView): number[] {
  const { text } = view;
  const pages = [
    view.selection?.page,
    view.points?.page,
    view.hover?.page,
    view.guides?.page,
    view.draft?.page,
    view.editor?.page,
    ...(text?.outlines.keys() ?? []),
    ...(text?.picked.map((pick) => pick.page) ?? []),
    text?.hover?.page,
    text?.editor?.page,
  ];
  return pages.filter((page) => page !== undefined);
}

/**
 * What of `view` is on `page`. Edit text's outlines keep their array while the page's runs stand
 * (TextEditor keeps it), so their group skips them; the other parts are new objects each render,
 * and their groups write only the attributes that changed.
 */
function partsOn(view: LayerView, page: number): PageParts {
  const on = <T extends { readonly page: number }>(part: T | undefined): T | undefined =>
    part?.page === page ? part : undefined;
  const { text } = view;
  return {
    selection: on(view.selection),
    points: on(view.points),
    hover: on(view.hover)?.box,
    guides: on(view.guides)?.guides,
    draft: on(view.draft),
    editor: on(view.editor),
    outlines: text?.outlines.get(page),
    textHover: on(text?.hover)?.box,
    picks: (text?.picked ?? []).filter((pick) => pick.page === page).map((pick) => pick.box),
    runEditor: on(text?.editor),
  };
}

/** The selection's frame, and the turning handle's stem when it has one. */
function selectionShapes(
  selection: NonNullable<LayerView["selection"]>,
  turn: Segment | undefined,
  at: (p: Point) => Point,
): Shape[] {
  const frame = polygon(corners(selection.frame).map(at), "lamina-content-frame");
  return turn === undefined ? [frame] : [frame, stem(turn.from, turn.to)];
}

/** The dashed outline of the path being edited, and the stems of the selected anchor's handles. */
function pointShapes(view: PointsView, at: (p: Point) => Point): Shape[] {
  const through = (x: number, y: number): string => {
    const p = at({ x, y });
    return `${p.x} ${p.y}`;
  };
  const d = view.outline.steps
    .map((step) => {
      if (typeof step === "string") return "Z";
      if ("move" in step) return `M ${through(...step.move)}`;
      if ("line" in step) return `L ${through(...step.line)}`;
      const [x1, y1, x2, y2, x, y] = step.curve;
      return `C ${through(x1, y1)} ${through(x2, y2)} ${through(x, y)}`;
    })
    .join(" ");
  const shapes: Shape[] = [{ tag: "path", attributes: { d, class: "lamina-content-path" } }];
  const selected = view.anchors.find((anchor) => anchor.step === view.selected);
  for (const handle of [selected?.inHandle, selected?.outHandle]) {
    if (selected !== undefined && handle !== undefined) shapes.push(stem(at(selected.at), at(handle)));
  }
  return shapes;
}

/** Where a snap guide runs across the page, as shown. */
function guideEnds(guide: Guide, size: Size, at: (p: Point) => Point): Segment {
  const across = guide.axis === "x";
  return {
    from: at(across ? { x: guide.at, y: 0 } : { x: 0, y: guide.at }),
    to: at(across ? { x: guide.at, y: size.height } : { x: size.width, y: guide.at }),
  };
}

/** A snap guide a drag is on: a dashed line across the page. */
function guideShape(guide: Guide, size: Size, at: (p: Point) => Point): Shape {
  const { from, to } = guideEnds(guide, size, at);
  return line(from, to, "lamina-content-guide");
}

/** The outline of what a tool is drawing. */
function draftShape(draft: Draft, at: (p: Point) => Point): Shape {
  const className = "lamina-content-draft";
  switch (draft.kind) {
    case "box":
      return boxShape(draft.box, className, at);
    case "ellipse": {
      const [x0, y0, x1, y1] = draft.box;
      const a = at({ x: x0, y: y0 });
      const b = at({ x: x1, y: y1 });
      return {
        tag: "ellipse",
        attributes: {
          class: className,
          cx: String((a.x + b.x) / 2),
          cy: String((a.y + b.y) / 2),
          rx: String(Math.abs(b.x - a.x) / 2),
          ry: String(Math.abs(b.y - a.y) / 2),
        },
      };
    }
    case "line":
      return line(at(draft.from), at(draft.to), className);
    case "polygon": {
      const points = draft.points.map(at);
      return draft.closed
        ? polygon(points, className)
        : { tag: "polyline", attributes: { class: className, points: pointList(points) } };
    }
  }
}

/** Edit text's dashed outlines of `boxes`, as one path; none without a box. */
function outlineShapes(boxes: readonly Box[], at: (p: Point) => Point): Shape[] {
  if (boxes.length === 0) return [];
  const d = boxes
    .map(
      (box) =>
        `M${boxCorners(box, at)
          .map((p) => `${p.x} ${p.y}`)
          .join("L")}Z`,
    )
    .join("");
  return [{ tag: "path", attributes: { d, class: "lamina-content-run-outline" } }];
}

/** The key that ends or moves typing in a line of the page's own text, if `event` is one. */
function runKeyOf(event: KeyboardEvent): "enter" | "escape" | "tab" | "shift-tab" | undefined {
  if (event.key === "Enter") return "enter";
  if (event.key === "Escape") return "escape";
  if (event.key === "Tab") return event.shiftKey ? "shift-tab" : "tab";
  return undefined;
}

/** The four corners of `box` as shown. */
function boxCorners([x0, y0, x1, y1]: Box, at: (p: Point) => Point): Point[] {
  return [
    { x: x0, y: y0 },
    { x: x1, y: y0 },
    { x: x1, y: y1 },
    { x: x0, y: y1 },
  ].map(at);
}

/** `box` outlined, as shown. */
function boxShape(box: Box, className: string, at: (p: Point) => Point): Shape {
  return polygon(boxCorners(box, at), className);
}

/** Points written as an SVG `points` list. */
function pointList(points: readonly Point[]): string {
  return points.map((p) => `${p.x},${p.y}`).join(" ");
}

function polygon(points: readonly Point[], className: string): Shape {
  return { tag: "polygon", attributes: { class: className, points: pointList(points) } };
}

function line(from: Point, to: Point, className: string): Shape {
  return {
    tag: "line",
    attributes: { class: className, x1: String(from.x), y1: String(from.y), x2: String(to.x), y2: String(to.y) },
  };
}

/** The thin line from `from` to `to` that ties a handle to what it turns or bends. */
function stem(from: Point, to: Point): Shape {
  return line(from, to, "lamina-content-stem");
}

/** The styles that put a typing box's top-left corner at `origin`, turned `turn` degrees with the view about that corner. */
function turnedAt(origin: Point, turn: number): Record<string, string> {
  return {
    "transform-origin": "0 0",
    transform: turn === 0 ? "" : `rotate(${turn}deg)`,
    left: `${origin.x * 100}%`,
    top: `${origin.y * 100}%`,
  };
}

/** Puts `element` at the fraction `at` of the page and shows it. */
function place(element: HTMLElement, at: Point): void {
  writeStyles(element, { left: `${at.x * 100}%`, top: `${at.y * 100}%` });
  writeHidden(element, false);
}
