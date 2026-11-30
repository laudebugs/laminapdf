// The arithmetic of form design (Paper P05), with nothing to draw: moving and resizing a field's
// rectangle by a handle or a key, snapping it to the page grid and to the edges of other fields,
// and turning what a pointer or an arrow key does on screen into the page's own directions. A
// rectangle is in page space (ADR 0027): left, top, right, bottom, in points from the displayed
// page's top-left, which is how the form layer and the worker's widgets are written.

/** A rectangle in page space: left, top, right, bottom. */
export type DesignRect = readonly [number, number, number, number];

/** The eight handles of a selected field, from the top left clockwise. */
export const DESIGN_HANDLES = ["nw", "n", "ne", "e", "se", "s", "sw", "w"] as const;

/** One of the eight handles. */
export type DesignHandle = (typeof DESIGN_HANDLES)[number];

/** A page's size in points as shown. */
export interface PageBox {
  readonly width: number;
  readonly height: number;
}

/** A line a drag snapped to: vertical (`x`) or horizontal (`y`) across the page. */
export interface DesignGuide {
  readonly axis: "x" | "y";
  readonly at: number;
}

/** The grid a field snaps to, in points: a sixth of an inch. */
export const DESIGN_GRID = 6;
/** How near an edge gets before it snaps to another field's edge, in points. */
const SNAP_DISTANCE = 4;
/** The smallest side a field keeps, in points. */
export const DESIGN_MIN_SIDE = 4;
/** What one arrow key moves, in points, and with Shift. */
export const NUDGE = 1;
export const NUDGE_BIG = 10;

/** The size of `rect`: width and height. */
export function sizeOf([x0, y0, x1, y1]: DesignRect): { readonly width: number; readonly height: number } {
  return { width: x1 - x0, height: y1 - y0 };
}

/** The point of `rect` a handle sits at. */
export function handlePoint([x0, y0, x1, y1]: DesignRect, handle: DesignHandle): readonly [number, number] {
  const mx = (x0 + x1) / 2;
  const my = (y0 + y1) / 2;
  switch (handle) {
    case "nw":
      return [x0, y0];
    case "n":
      return [mx, y0];
    case "ne":
      return [x1, y0];
    case "e":
      return [x1, my];
    case "se":
      return [x1, y1];
    case "s":
      return [mx, y1];
    case "sw":
      return [x0, y1];
    default:
      return [x0, my];
  }
}

/** `rect` moved by (`dx`, `dy`). */
export function movedRect([x0, y0, x1, y1]: DesignRect, dx: number, dy: number): DesignRect {
  return [x0 + dx, y0 + dy, x1 + dx, y1 + dy];
}

/** `rect` with the edges `handle` holds moved by (`dx`, `dy`), no side smaller than `min`. */
export function resizedRect(
  rect: DesignRect,
  handle: DesignHandle,
  dx: number,
  dy: number,
  min = DESIGN_MIN_SIDE,
): DesignRect {
  let [x0, y0, x1, y1] = rect;
  if (handle.includes("w")) x0 = Math.min(x0 + dx, x1 - min);
  if (handle.includes("e")) x1 = Math.max(x1 + dx, x0 + min);
  if (handle.includes("n")) y0 = Math.min(y0 + dy, y1 - min);
  if (handle.includes("s")) y1 = Math.max(y1 + dy, y0 + min);
  return [x0, y0, x1, y1];
}

/** What a screen vector is in the page's own directions, in a view turned `rotation` degrees clockwise. */
export function turnBack(dx: number, dy: number, rotation: number): readonly [number, number] {
  switch (((rotation % 360) + 360) % 360) {
    case 90:
      return [dy, 0 - dx];
    case 180:
      return [0 - dx, 0 - dy];
    case 270:
      return [0 - dy, dx];
    default:
      return [dx, dy];
  }
}

/** The handle at the bottom right of the screen when the view is turned `rotation` clockwise. */
export function screenBottomRight(rotation: number): DesignHandle {
  const handles = { 0: "se", 90: "ne", 180: "nw", 270: "sw" } as const;
  return handles[(((rotation % 360) + 360) % 360) as 0 | 90 | 180 | 270 satisfies keyof typeof handles];
}

/** `rect` after an arrow key: moved by `step` on screen, or with `resize` grown (right, down) or shrunk (left, up). */
export function nudgedRect(
  rect: DesignRect,
  screen: readonly [number, number],
  resize: boolean,
  rotation: number,
): DesignRect {
  const [dx, dy] = turnBack(screen[0], screen[1], rotation);
  return resize ? resizedRect(rect, screenBottomRight(rotation), dx, dy) : movedRect(rect, dx, dy);
}

/** `rect` kept inside the page: moved back in when it sticks out, never resized. */
export function insidePage(rect: DesignRect, page: PageBox): DesignRect {
  const { width, height } = sizeOf(rect);
  const x0 = Math.max(0, Math.min(rect[0], page.width - width));
  const y0 = Math.max(0, Math.min(rect[1], page.height - height));
  return [x0, y0, x0 + width, y0 + height];
}

/** The offset that brings one of `values` onto the nearest of `targets` within the snap distance; undefined when none is near. */
function nearest(values: readonly number[], targets: readonly number[]): { offset: number; at: number } | undefined {
  let best: { offset: number; at: number } | undefined;
  for (const value of values) {
    for (const at of targets) {
      const offset = at - value;
      if (Math.abs(offset) <= SNAP_DISTANCE && (best === undefined || Math.abs(offset) < Math.abs(best.offset))) {
        best = { offset, at };
      }
    }
  }
  return best;
}

/** The edges of `others` on one axis. */
function edgesOf(others: readonly DesignRect[], axis: "x" | "y"): number[] {
  return others.flatMap((r) => (axis === "x" ? [r[0], r[2]] : [r[1], r[3]]));
}

/**
 * How far to move on one axis for `values` (the moving edges, the first the one the grid holds):
 * onto another field's edge when one is near, else onto the grid when it is on.
 */
function snapAxis(
  values: readonly number[],
  others: readonly DesignRect[],
  axis: "x" | "y",
  grid: boolean,
): { offset: number; guide: DesignGuide | undefined } {
  const edge = nearest(values, edgesOf(others, axis));
  if (edge !== undefined) return { offset: edge.offset, guide: { axis, at: edge.at } };
  const first = values[0];
  if (!grid || first === undefined) return { offset: 0, guide: undefined };
  return { offset: Math.round(first / DESIGN_GRID) * DESIGN_GRID - first, guide: undefined };
}

/** What snapping made of a rectangle: the rectangle, and the guides it sits on. */
export interface Snapped {
  readonly rect: DesignRect;
  readonly guides: readonly DesignGuide[];
}

/** `rect` as a move leaves it, pulled onto other fields' edges (always) and the grid (when `grid`). */
export function snapMove(rect: DesignRect, others: readonly DesignRect[], grid: boolean): Snapped {
  const x = snapAxis([rect[0], rect[2]], others, "x", grid);
  const y = snapAxis([rect[1], rect[3]], others, "y", grid);
  return {
    rect: movedRect(rect, x.offset, y.offset),
    guides: [x.guide, y.guide].filter((g): g is DesignGuide => g !== undefined),
  };
}

/** `rect` as a resize by `handle` leaves it: only the edges the handle moves are pulled. */
export function snapResize(
  rect: DesignRect,
  handle: DesignHandle,
  others: readonly DesignRect[],
  grid: boolean,
): Snapped {
  let [x0, y0, x1, y1] = rect;
  const guides: DesignGuide[] = [];
  const pull = (axis: "x" | "y", value: number): number => {
    const { offset, guide } = snapAxis([value], others, axis, grid);
    if (guide !== undefined) guides.push(guide);
    return value + offset;
  };
  if (handle.includes("w")) x0 = Math.min(pull("x", x0), x1 - DESIGN_MIN_SIDE);
  if (handle.includes("e")) x1 = Math.max(pull("x", x1), x0 + DESIGN_MIN_SIDE);
  if (handle.includes("n")) y0 = Math.min(pull("y", y0), y1 - DESIGN_MIN_SIDE);
  if (handle.includes("s")) y1 = Math.max(pull("y", y1), y0 + DESIGN_MIN_SIDE);
  return { rect: [x0, y0, x1, y1], guides };
}

/** A point snapped the same way: the corner of a field being drawn. */
export function snapPoint(
  point: readonly [number, number],
  others: readonly DesignRect[],
  grid: boolean,
): readonly [number, number] {
  const x = snapAxis([point[0]], others, "x", grid).offset;
  const y = snapAxis([point[1]], others, "y", grid).offset;
  return [point[0] + x, point[1] + y];
}

/** The rectangle two corners span, either way round. */
export function spanning(a: readonly [number, number], b: readonly [number, number]): DesignRect {
  return [Math.min(a[0], b[0]), Math.min(a[1], b[1]), Math.max(a[0], b[0]), Math.max(a[1], b[1])];
}
