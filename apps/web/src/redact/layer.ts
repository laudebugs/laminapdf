// Redact mode's marks over each page (Paper G08): every redaction mark in a tint of the danger
// colour with a 1.5 px outline, solid once accepted, dashed while to review and muted and dashed
// once rejected, the selected one ringed, and the text under them still readable. Each mark is a
// focusable button named for what it marks and its state. An area mark over text also shows the
// fixed-width boxes applying will draw for that text. While the preview is on, the accepted marks
// give way to what applying draws: the page's own colour over every glyph taken and a solid box
// in the mark's fill; a page whose preview couldn't be made is covered, and says so. Everything is
// placed in page points inside one box that a CSS transform fits to the page, as the find
// highlights are, so a zoom or a turn moves none of it.

import { laterMessage } from "@laminapdf/ui/editing";
import { type PageLayer, placeBox, type Rotation } from "@laminapdf/viewer";
import { type Box, boundsOf, type PagePreview } from "./marks.ts";
import "./layer.css";

/** One mark as the layer draws it. */
export interface LayerMark {
  readonly id: string;
  readonly page: number;
  /** Its boxes in page space. */
  readonly boxes: readonly Box[];
  readonly review: "toReview" | "accepted" | "rejected";
  /** Its name for assistive technology. */
  readonly label: string;
  /** The fixed-width boxes applying draws for an area's text. */
  readonly snapped: readonly Box[];
}

/** What the layer draws. */
export interface RedactLayerView {
  readonly marks: readonly LayerMark[];
  readonly selected: string | undefined;
  /** The preview, by page, while it is on: what applying draws, or "failed" for a page it couldn't make. */
  readonly preview: ReadonlyMap<number, PagePreview | "failed"> | undefined;
  /** What a marking tool is drawing. */
  readonly draft: { readonly page: number; readonly boxes: readonly Box[] } | undefined;
  /** Whether the marks take the pointer: not while a marking tool is on. */
  readonly pickable: boolean;
}

/** What the layer asks of the mode. */
export interface RedactLayerHost {
  /** Page `page`'s size in points as shown (before the view's turn). */
  pageSize(page: number): { readonly width: number; readonly height: number } | undefined;
  rotation(): Rotation;
  /** Mark `id` was clicked, or Enter or Space pressed on it. */
  onSelect(id: string): void;
}

/** One mounted page's box. */
interface PageBox {
  readonly root: HTMLDivElement;
  size: { readonly width: number; readonly height: number } | undefined;
}

/** A div at `box` (page points) with `className`. */
function boxElement(className: string, box: Box, origin: Box | undefined = undefined): HTMLDivElement {
  const element = document.createElement("div");
  element.className = className;
  const [ox, oy] = origin === undefined ? [0, 0] : [origin[0], origin[1]];
  Object.assign(element.style, {
    left: `${box[0] - ox}px`,
    top: `${box[1] - oy}px`,
    width: `${box[2] - box[0]}px`,
    height: `${box[3] - box[1]}px`,
  });
  return element;
}

/** The redaction marks of one viewer. */
export class RedactLayer implements PageLayer {
  readonly name = "redact";
  readonly #host: RedactLayerHost;
  readonly #pages = new Map<number, PageBox>();
  #view: RedactLayerView = { marks: [], selected: undefined, preview: undefined, draft: undefined, pickable: true };

  constructor(host: RedactLayerHost) {
    this.#host = host;
  }

  onMount(page: number, slot: HTMLElement): void {
    const root = document.createElement("div");
    root.className = "web-redact-layer";
    slot.append(root);
    this.#pages.set(page, { root, size: undefined });
    this.#draw(page);
  }

  onUnmount(page: number): void {
    this.#pages.get(page)?.root.remove();
    this.#pages.delete(page);
  }

  onZoom(page: number, _slot: HTMLElement, size: { readonly width: number; readonly height: number }): void {
    const view = this.#pages.get(page);
    if (view === undefined) return;
    view.size = size;
    this.#place(page, view);
  }

  /** Draws `view` on every mounted page. */
  show(view: RedactLayerView): void {
    this.#view = view;
    for (const page of this.#pages.keys()) this.#draw(page);
  }

  /** Every page placed again: the view turned. */
  replace(): void {
    for (const [page, view] of this.#pages) this.#place(page, view);
  }

  /** Puts the focus on mark `id`'s button, if its page is mounted. */
  focus(id: string): void {
    for (const { root } of this.#pages.values()) {
      root.querySelector<HTMLElement>(`[data-mark="${CSS.escape(id)}"]`)?.focus({ preventScroll: true });
    }
  }

  #place(page: number, view: PageBox): void {
    const points = this.#host.pageSize(page);
    if (points === undefined || view.size === undefined) return;
    const rotation = this.#host.rotation();
    placeBox(view.root, points, view.size, rotation);
    // One CSS pixel in the box's points, so outlines keep their width at every zoom.
    const turned = rotation === 90 || rotation === 270;
    const scale = view.size.width / (turned ? points.height : points.width);
    if (scale > 0) view.root.style.setProperty("--web-redact-px", `${1 / scale}px`);
  }

  #draw(page: number): void {
    const view = this.#pages.get(page);
    if (view === undefined) return;
    this.#place(page, view);
    const { marks, preview, draft, pickable, selected } = this.#view;
    const shown = preview?.get(page);
    if (pickable) view.root.dataset.pickable = "";
    else delete view.root.dataset.pickable;
    view.root.replaceChildren(
      ...this.#previewOf(shown),
      ...marks.filter((m) => m.page === page).flatMap((m) => this.#markOf(m, m.id === selected, preview !== undefined)),
      ...(draft === undefined || draft.page !== page ? [] : draft.boxes.map((b) => boxElement("web-redact-draft", b))),
    );
  }

  /** What the preview draws on a page: blanks and solid boxes, or the cover of a page it couldn't make. */
  #previewOf(shown: PagePreview | "failed" | undefined): HTMLElement[] {
    if (shown === undefined) return [];
    if (shown === "failed") {
      const cover = document.createElement("div");
      cover.className = "web-redact-unpreviewable";
      cover.textContent = laterMessage("redact.unpreviewable.page");
      return [cover];
    }
    return [
      ...shown.blanks.map((b) => boxElement("web-redact-blank", b)),
      ...shown.fills.flatMap((fill) =>
        fill.boxes.map((b) => {
          const element = boxElement("web-redact-fill", b);
          element.style.background = fill.colour;
          return element;
        }),
      ),
    ];
  }

  /** A mark's button with its boxes, and the fixed-width boxes of an area over text. */
  #markOf(mark: LayerMark, selected: boolean, previewing: boolean): HTMLElement[] {
    const bounds = boundsOf(mark.boxes);
    if (bounds === undefined) return [];
    const button = boxElement("web-redact-mark", bounds);
    button.dataset.mark = mark.id;
    button.dataset.review = mark.review;
    if (previewing && mark.review === "accepted") button.dataset.previewed = "";
    if (selected) button.dataset.selected = "";
    button.setAttribute("role", "button");
    button.setAttribute("aria-pressed", String(selected));
    button.setAttribute("aria-label", mark.label);
    button.tabIndex = 0;
    for (const box of mark.boxes) button.append(boxElement("web-redact-quad", box, bounds));
    if (!previewing) for (const box of mark.snapped) button.append(boxElement("web-redact-snapped", box, bounds));
    const select = (event: Event) => {
      event.preventDefault();
      event.stopPropagation();
      this.#host.onSelect(mark.id);
    };
    button.addEventListener("click", select);
    button.addEventListener("keydown", (event) => {
      if (event.key === "Enter" || event.key === " ") select(event);
    });
    return [button];
  }
}
