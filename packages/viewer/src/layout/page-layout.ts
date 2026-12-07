// The viewer's page layout: pages in rows, one a row in a continuous column, two a row side by side,
// or the one page shown, each sized from its displayed size in points (ADR 0027: `/Rotate` applied)
// times the zoom, turned by the view rotation, with a gap between pages. Row tops are prefix sums,
// so finding the page at a scroll position is a binary search and a zoom, rotation or arrangement
// change costs one O(n) pass. No DOM: the view reads it.
import { isQuarterTurn, type ViewRotation } from "@laminapdf/render";

/** A page's displayed size in points. */
export interface PageSize {
  readonly width: number;
  readonly height: number;
}

/** View rotation, clockwise, on top of the page's own `/Rotate`: the render backends' own type. */
export type Rotation = ViewRotation;

/** CSS pixels per point at 100 % ("actual size"): 96 CSS px per inch, 72 pt per inch. */
export const CSS_PX_PER_PT = 96 / 72;

/** `size` as displayed after a view rotation: width and height swap at 90° and 270°. */
export function rotated(size: PageSize, rotation: Rotation): PageSize {
  return isQuarterTurn(rotation) ? { width: size.height, height: size.width } : size;
}

/** Whether `value` is a view rotation (0, 90, 180 or 270). */
export function isRotation(value: number): value is Rotation {
  return value === 0 || value === 90 || value === 180 || value === 270;
}

/**
 * How pages are arranged: `continuous`, one scrolling column; `two-up`, side by side in pairs as a
 * book opens; `single`, one page at a time (`page`), with the others off the scroll area.
 *
 * @since 0.10.0
 */
export type PageArrangement = "continuous" | "two-up" | "single";

/** Whether `value` names a {@link PageArrangement}. */
export function isPageArrangement(value: unknown): value is PageArrangement {
  return value === "continuous" || value === "two-up" || value === "single";
}

/** How to lay pages out: the zoom as CSS px per point, the view rotation, the gap and the arrangement. */
export interface LayoutOptions {
  /** CSS pixels per point (100 % is {@link CSS_PX_PER_PT}). */
  readonly scale: number;
  readonly rotation?: Rotation;
  /** CSS pixels between pages, and above the first and below the last. */
  readonly gap?: number;
  /** One column (the default), pairs side by side, or one page at a time. */
  readonly arrangement?: PageArrangement;
  /** `two-up`: the first page alone, then (2, 3), (4, 5)…, as a book with a cover (the default). */
  readonly coverAlone?: boolean;
  /** `single`: the page shown. */
  readonly page?: number;
}

/** The pages of each row, as `[first, last]`: one row a page, pairs, or the one page shown. */
function rowsOf(n: number, arrangement: PageArrangement, coverAlone: boolean, page: number): [number, number][] {
  if (n === 0) return [];
  if (arrangement === "single") {
    const shown = Math.min(n - 1, Math.max(0, Math.trunc(page)));
    return [[shown, shown]];
  }
  if (arrangement === "continuous") return Array.from({ length: n }, (_, i): [number, number] => [i, i]);
  const rows: [number, number][] = [];
  let i = 0;
  if (coverAlone) rows.push([i, i++]);
  for (; i < n; i += 2) rows.push([i, Math.min(n - 1, i + 1)]);
  return rows;
}

/**
 * Page geometry in CSS pixels for one zoom, rotation and arrangement. Pages sit in rows: one a row
 * in a column, two a row side by side (each centred in its row's height), or the one page shown.
 * Row tops are prefix sums, so finding the row at a scroll position is a binary search, and a
 * zoom, rotation or arrangement change costs one O(n) pass. A page in no row (every page but the
 * one shown, in `single`) sits above the content, where the scroll area doesn't reach.
 */
export class PageLayout {
  readonly scale: number;
  readonly rotation: Rotation;
  readonly gap: number;
  readonly arrangement: PageArrangement;
  /** Each page's box width and height in CSS px. */
  readonly widths: Float64Array;
  readonly heights: Float64Array;
  /** `tops[i]` is page i's top edge; `tops[n]` is the bottom of the last gap (the content height). */
  readonly tops: Float64Array;
  /** The widest row's width in CSS px (a page's, in one column). */
  readonly maxWidth: number;
  /** Elementary steps the last build and searches took (tests assert the cost by count, not time). */
  operations = 0;
  /** Each row's top edge; `#rowTops[rows]` is the content height. */
  readonly #rowTops: Float64Array;
  /** Each row's first page. */
  readonly #rowFirst: Int32Array;
  /** Each row's width in CSS px. */
  readonly #rowWidths: Float64Array;
  /** Each page's row, -1 for a page in none. */
  readonly #rowOf: Int32Array;
  /** Each page's left edge within its row. */
  readonly #inRow: Float64Array;

  constructor(sizes: readonly PageSize[], options: LayoutOptions) {
    const { scale, rotation = 0, gap = 16, arrangement = "continuous", coverAlone = true, page = 0 } = options;
    if (!(scale > 0) || !Number.isFinite(scale)) throw new RangeError(`scale must be positive, got ${scale}`);
    this.scale = scale;
    this.rotation = rotation;
    this.gap = gap;
    this.arrangement = arrangement;
    const n = sizes.length;
    this.widths = new Float64Array(n);
    this.heights = new Float64Array(n);
    this.tops = new Float64Array(n + 1);
    this.#inRow = new Float64Array(n);
    this.#rowOf = new Int32Array(n).fill(-1);
    for (let i = 0; i < n; i++) {
      const shown = rotated(sizes[i] as PageSize, rotation);
      this.widths[i] = shown.width * scale;
      this.heights[i] = shown.height * scale;
      this.operations++;
    }
    const rows = rowsOf(n, arrangement, coverAlone, page);
    this.#rowTops = new Float64Array(rows.length + 1);
    this.#rowFirst = new Int32Array(rows.length);
    this.#rowWidths = new Float64Array(rows.length);
    let y = gap;
    let max = 0;
    for (let r = 0; r < rows.length; r++) {
      const [first, last] = rows[r] as [number, number];
      this.#rowTops[r] = y;
      this.#rowFirst[r] = first;
      const width = this.#placeRow(r, first, last, y);
      this.#rowWidths[r] = width;
      y += this.#rowHeight(first, last) + gap;
      if (width > max) max = width;
    }
    // A page in no row sits just above the content: mounted, so it can be drawn ahead, but never
    // scrolled to.
    for (let i = 0; i < n; i++) if (this.#rowOf[i] === -1) this.tops[i] = -((this.heights[i] as number) + gap);
    this.#rowTops[rows.length] = y;
    this.tops[n] = y;
    this.maxWidth = max;
  }

  /** The tallest of pages `first..last`. */
  #rowHeight(first: number, last: number): number {
    let height = 0;
    for (let i = first; i <= last; i++) height = Math.max(height, this.heights[i] as number);
    return height;
  }

  /**
   * Places pages `first..last` in row `r`, whose top is `top`: side by side with the gap between
   * them, each centred in the row's height. Returns the row's width.
   */
  #placeRow(r: number, first: number, last: number, top: number): number {
    const height = this.#rowHeight(first, last);
    let x = 0;
    for (let i = first; i <= last; i++) {
      this.#rowOf[i] = r;
      this.#inRow[i] = x;
      this.tops[i] = top + (height - (this.heights[i] as number)) / 2;
      x += (this.widths[i] as number) + (i < last ? this.gap : 0);
    }
    return x;
  }

  /** How many pages the layout holds. */
  get pageCount(): number {
    return this.widths.length;
  }

  /** The content height in CSS px (every row and gap). */
  get height(): number {
    return this.tops[this.pageCount] ?? 0;
  }

  /** Page `index`'s top edge in CSS px. */
  offsetOf(index: number): number {
    if (!Number.isInteger(index) || index < 0 || index >= this.pageCount) {
      throw new RangeError(`page ${index} is outside 0..${this.pageCount - 1}`);
    }
    return this.tops[index] as number;
  }

  /** The row at content offset `y`: the last row whose top is at or above it, clamped. */
  #rowAt(y: number): number {
    let lo = 0;
    let hi = this.#rowFirst.length - 1;
    while (lo < hi) {
      this.operations++;
      const mid = (lo + hi + 1) >> 1;
      if ((this.#rowTops[mid] as number) <= y) lo = mid;
      else hi = mid - 1;
    }
    return lo;
  }

  /** Row `r`'s last page. */
  #rowLast(r: number): number {
    return r + 1 < this.#rowFirst.length ? (this.#rowFirst[r + 1] as number) - 1 : this.#lastInRows();
  }

  /** The last page in any row. */
  #lastInRows(): number {
    const r = this.#rowFirst.length - 1;
    let last = this.#rowFirst[r] as number;
    while (last + 1 < this.pageCount && this.#rowOf[last + 1] === r) last++;
    return last;
  }

  /**
   * The page at content offset `y`: the first page of the last row whose top is at or above `y` (a
   * gap belongs to the row above it), clamped to the first and last row. -1 for an empty document.
   */
  pageAt(y: number): number {
    if (this.pageCount === 0) return -1;
    return this.#rowFirst[this.#rowAt(y)] as number;
  }

  /** The pages any part of whose rows lies in `[top, bottom)`, as an inclusive range. */
  rangeIn(top: number, bottom: number): { readonly first: number; readonly last: number } {
    if (this.pageCount === 0) return { first: -1, last: -1 };
    const first = this.#rowAt(top);
    // A range that ends in a gap ends at the row above it.
    const last = Math.max(first, this.#rowAt(Math.max(top, bottom - 1e-6)));
    return { first: this.#rowFirst[first] as number, last: this.#rowLast(last) };
  }

  /** Page `index`'s left edge in CSS px when rows are centred in a viewport `viewportWidth` wide. */
  leftOf(index: number, viewportWidth: number): number {
    const row = this.#rowOf[index] ?? -1;
    const rowWidth = row === -1 ? (this.widths[index] as number) : (this.#rowWidths[row] as number);
    return (this.contentWidth(viewportWidth) - rowWidth) / 2 + (this.#inRow[index] ?? 0);
  }

  /** The content width in CSS px for a viewport `viewportWidth` wide. */
  contentWidth(viewportWidth: number): number {
    return Math.max(viewportWidth, this.maxWidth + 2 * this.gap);
  }

  /** Page `index`'s row's pages, as an inclusive range; the page alone when it is in no row. */
  rowOf(index: number): { readonly first: number; readonly last: number } {
    const row = this.#rowOf[index] ?? -1;
    if (row === -1) return { first: index, last: index };
    return { first: this.#rowFirst[row] as number, last: this.#rowLast(row) };
  }
}

/**
 * The scroll offset in `after` that keeps the reader where they were at `top` in `before`, when
 * some pages changed size (an edit turned them): the page at `top` keeps its place under the
 * viewport's top edge, the distance into it scaled by its new height if it is one that changed.
 * Both layouts hold the same pages.
 */
export function keptTop(before: PageLayout, after: PageLayout, top: number): number {
  if (before.pageCount === 0 || after.pageCount !== before.pageCount) return top;
  const page = before.pageAt(top);
  const into = top - before.offsetOf(page);
  const was = before.heights[page] as number;
  const now = after.heights[page] as number;
  return Math.max(0, after.offsetOf(page) + (was > 0 ? (into * now) / was : into));
}
