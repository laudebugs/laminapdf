// What Redact mode reads from the marks and from what they take, as plain data: each mark's box,
// state and fill, the counts and the next mark to review, the areas the preview asks the worker
// about, and the preview's boxes made from the worker's answer. The preview draws only what
// `redactionSelection` returned: the boxes it fills are the stretches' boxes and the areas over no
// text, and every glyph it takes is blanked, so no glyph the apply would remove stays readable.

import type { RedactArea, RedactMark, RedactSelection } from "@laminapdf/sdk";
import type { RedactFill, RedactReview, RedactRow } from "@laminapdf/ui/editing";

/** A box in page space: left, top, right, bottom, in points from the page's top-left. */
export type Box = readonly [number, number, number, number];

/** A point in page space. */
export type Point = readonly [number, number];

/** The axis-aligned box around a quad's four corners (eight numbers). */
export function quadBox(quad: readonly number[]): Box {
  const xs = [quad[0], quad[2], quad[4], quad[6]].map((v) => v ?? 0);
  const ys = [quad[1], quad[3], quad[5], quad[7]].map((v) => v ?? 0);
  return [Math.min(...xs), Math.min(...ys), Math.max(...xs), Math.max(...ys)];
}

/** The box around every box of `boxes`, or undefined for none. */
export function boundsOf(boxes: readonly Box[]): Box | undefined {
  if (boxes.length === 0) return undefined;
  return [
    Math.min(...boxes.map((b) => b[0])),
    Math.min(...boxes.map((b) => b[1])),
    Math.max(...boxes.map((b) => b[2])),
    Math.max(...boxes.map((b) => b[3])),
  ];
}

/** A mark's review state: anything the worker doesn't name is to review. */
export function reviewOf(mark: Pick<RedactMark, "review">): RedactReview {
  return mark.review === "accepted" || mark.review === "rejected" ? mark.review : "toReview";
}

/** Whether a mark covers text quads or an area. */
function kindOf(mark: Pick<RedactMark, "mark">): "text" | "area" {
  return mark.mark.area.type === "text" ? "text" : "area";
}

/** A mark's fill as `#rrggbb`: black when it has none. */
function fillColour(mark: Pick<RedactMark, "mark">): string {
  return (mark.mark.look?.fill ?? "#000000").toLowerCase();
}

/** A mark's fill as the inspector names it, or undefined for another colour. */
export function fillName(mark: Pick<RedactMark, "mark">): RedactFill | undefined {
  const colour = fillColour(mark);
  return colour === "#000000" ? "black" : colour === "#ffffff" ? "white" : undefined;
}

/** Each fill's value. */
export const FILL_VALUES: Readonly<Record<RedactFill, string>> = { black: "#000000", white: "#ffffff" };

/** How many marks are in each state. */
export function countsOf(marks: readonly Pick<RedactMark, "review">[]): Readonly<Record<RedactReview, number>> {
  const counts = { toReview: 0, accepted: 0, rejected: 0 };
  for (const mark of marks) counts[reviewOf(mark)] += 1;
  return counts;
}

/** The next mark to review after `after` in page order, wrapping round; undefined when none is. */
export function nextToReview<M extends Pick<RedactMark, "id" | "review">>(
  marks: readonly M[],
  after: string | undefined,
): M | undefined {
  const from = marks.findIndex((m) => m.id === after);
  for (let step = 1; step <= marks.length; step++) {
    const mark = marks[(from + step + marks.length) % marks.length];
    if (mark !== undefined && reviewOf(mark) === "toReview") return mark;
  }
  return undefined;
}

/** The accepted marks' areas on page `page`, by fill: what the preview asks the worker to take. */
export function acceptedAreas(marks: readonly RedactMark[], page: number): Map<string, RedactArea[]> {
  const byFill = new Map<string, RedactArea[]>();
  for (const mark of marks) {
    if (mark.page !== page || reviewOf(mark) !== "accepted") continue;
    const fill = fillColour(mark);
    byFill.set(fill, [...(byFill.get(fill) ?? []), mark.mark.area]);
  }
  return byFill;
}

/** The pages that have an accepted mark, in order. */
export function acceptedPages(marks: readonly RedactMark[]): number[] {
  return [...new Set(marks.filter((m) => reviewOf(m) === "accepted").map((m) => m.page))].sort((a, b) => a - b);
}

/** What the preview draws on one page. */
export interface PagePreview {
  /** Solid boxes, each in its mark's fill. */
  readonly fills: readonly { readonly colour: string; readonly boxes: readonly Box[] }[];
  /** The page's own colour over each glyph taken that no solid box covers. */
  readonly blanks: readonly Box[];
}

/** Whether `inner` lies inside `outer`. */
function inside(inner: Box, outer: Box): boolean {
  return inner[0] >= outer[0] && inner[1] >= outer[1] && inner[2] <= outer[2] && inner[3] <= outer[3];
}

/** The selection's warning for text on the page it couldn't read (a font missing or unreadable). */
const UNREADABLE = "unreadable-text";

/**
 * The preview of one page from the worker's selections, one per fill: exactly what they take. A
 * page with text the selection couldn't read is "failed": it is covered and says so, never drawn
 * with less than applying would take.
 */
export function previewOf(
  selections: readonly { readonly colour: string; readonly selection: RedactSelection }[],
): PagePreview | "failed" {
  if (selections.some(({ selection }) => selection.warnings.includes(UNREADABLE))) return "failed";
  const fills = selections.map(({ colour, selection }) => ({
    colour,
    boxes: [...selection.stretches.map((s) => quadBox(s.covers)), ...selection.areas.map(quadBox)],
  }));
  const solid = fills.flatMap((f) => f.boxes);
  const blanks = selections
    .flatMap(({ selection }) => selection.glyphs.map(quadBox))
    .filter((glyph) => !solid.some((box) => inside(glyph, box)));
  return { fills, blanks };
}

/** The fixed-width boxes applying draws for a mark's stretches of text. */
export function snappedOf(mark: Pick<RedactMark, "stretches">): Box[] {
  return mark.stretches.flatMap((s) => (s.snapped === undefined ? [] : [quadBox(s.snapped)]));
}

/** The smallest area a drag marks, in points: a click isn't a mark. */
const SMALLEST = 2;

/** The box a drag from `from` to `to` draws, or undefined while it is too small to mark. */
export function dragArea(from: Point, to: Point): Box | undefined {
  const box: Box = [
    Math.min(from[0], to[0]),
    Math.min(from[1], to[1]),
    Math.max(from[0], to[0]),
    Math.max(from[1], to[1]),
  ];
  return box[2] - box[0] < SMALLEST || box[3] - box[1] < SMALLEST ? undefined : box;
}

/** The box the keyboard starts from: 144 by 36 points in the middle of a page `width` by `height`. */
export function startBox(width: number, height: number): Box {
  const w = Math.min(144, width);
  const h = Math.min(36, height);
  return [(width - w) / 2, (height - h) / 2, (width + w) / 2, (height + h) / 2];
}

/** How far an arrow key moves or sizes the box: 1 point, 10 with Shift. */
const STEP = { plain: 1, shift: 10 };

/** The arrow keys' directions. */
const ARROWS: Readonly<Record<string, Point>> = {
  ArrowLeft: [-1, 0],
  ArrowRight: [1, 0],
  ArrowUp: [0, -1],
  ArrowDown: [0, 1],
};

/**
 * The box after arrow `key`: moved, or with `resize` grown or shrunk from its right and bottom
 * edges; kept on a page `width` by `height` and never smaller than the smallest mark. Undefined for
 * a key that isn't an arrow.
 */
export function nudge(
  box: Box,
  key: string,
  options: { readonly shift: boolean; readonly resize: boolean; readonly width: number; readonly height: number },
): Box | undefined {
  const arrow = ARROWS[key];
  if (arrow === undefined) return undefined;
  const step = options.shift ? STEP.shift : STEP.plain;
  const [dx, dy] = [arrow[0] * step, arrow[1] * step];
  const [x0, y0, x1, y1] = box;
  if (options.resize) {
    return [
      x0,
      y0,
      Math.min(options.width, Math.max(x0 + SMALLEST, x1 + dx)),
      Math.min(options.height, Math.max(y0 + SMALLEST, y1 + dy)),
    ];
  }
  const mx = Math.min(options.width - x1, Math.max(-x0, dx));
  const my = Math.min(options.height - y1, Math.max(-y0, dy));
  return [x0 + mx, y0 + my, x1 + mx, y1 + my];
}

/**
 * The review rows of `marks`, in page order: each quotes the whole words applying takes (its
 * stretches), and says where an area covers text, the scan may not line up, text couldn't be read
 * or the page can't be previewed.
 */
export function rowsOf(state: {
  readonly marks: readonly RedactMark[];
  readonly previews: ReadonlyMap<number, PagePreview | "failed">;
}): RedactRow[] {
  return state.marks.map((mark) => ({
    id: mark.id,
    page: mark.page,
    text: mark.stretches
      .map((s) => s.text.trim())
      .filter((t) => t !== "")
      .join(" "),
    kind: kindOf(mark),
    review: reviewOf(mark),
    snapped: snappedOf(mark).length,
    touchesSignature: mark.touchesSignature,
    ocr: mark.warnings.includes("ocr-may-not-line-up"),
    unreadable: mark.warnings.includes(UNREADABLE),
    unpreviewable: state.previews.get(mark.page) === "failed",
  }));
}

/** A box's left, top, width and height in whole points: what the hint says as the keys move it. */
export function boxFigures(box: Box): {
  readonly x: number;
  readonly y: number;
  readonly width: number;
  readonly height: number;
} {
  return {
    x: Math.round(box[0]),
    y: Math.round(box[1]),
    width: Math.round(box[2] - box[0]),
    height: Math.round(box[3] - box[1]),
  };
}

/**
 * The places in a page's `/Annots` of its redaction marks: while Redact is the mode the page is
 * drawn without their own appearance (the file's red outline), so the layer's solid or dashed
 * outline is the only one, and the state it shows can be read.
 */
export function appearancePlaces(records: readonly { readonly index: number; readonly subtype: string }[]): number[] {
  return records.filter((r) => r.subtype === "Redact").map((r) => r.index);
}

/** Whether boxes `a` and `b` overlap by a positive area: a shared edge doesn't count. */
function overlaps(a: readonly number[], b: Box): boolean {
  const [ax0 = 0, ay0 = 0, ax1 = 0, ay1 = 0] = a;
  const [x0, x1] = [Math.min(ax0, ax1), Math.max(ax0, ax1)];
  const [y0, y1] = [Math.min(ay0, ay1), Math.max(ay0, ay1)];
  return Math.min(x1, b[2]) > Math.max(x0, b[0]) && Math.min(y1, b[3]) > Math.max(y0, b[1]);
}

/**
 * The places in a page's `/Annots` of the annotations an accepted mark's box (`boxes`) meets:
 * applying removes such an annotation whole, so the preview draws the page without it. The marks
 * themselves and pop-ups (drawn by their parent) aren't among them.
 */
export function goingPlaces(
  records: readonly {
    readonly index: number;
    readonly subtype: string;
    readonly rect?: readonly number[] | undefined;
  }[],
  boxes: readonly Box[],
): number[] {
  return records
    .filter((r) => r.subtype !== "Redact" && r.subtype !== "Popup" && r.rect !== undefined)
    .filter((r) => boxes.some((box) => overlaps(r.rect ?? [], box)))
    .map((r) => r.index);
}
