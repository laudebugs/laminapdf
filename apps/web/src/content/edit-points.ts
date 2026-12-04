// The points of a path a page already draws (Paper A05, "Edit points"): where its anchors and
// Bézier handles are, and the new outline each change makes (move a point or a handle, make a
// point smooth or a corner, add one, delete one). Apart from the DOM so Node can test it. An
// outline is the library's `PathOutline`: steps in page space, points from the top-left of the page.

import type { PathOutline, PathStep } from "@laminapdf/sdk";
import type { Point } from "./geometry.ts";

/** Two handles within this many points of straight through their point count as smooth. */
const SMOOTH_TOLERANCE = 0.05;

/** The fewest points an outline keeps: a line needs two. */
export const LEAST_POINTS = 2;

/** One anchor of an outline and the handles that shape the curves on either side of it. */
export interface Anchor {
  /** The index of the step that ends at it, in the outline's steps. */
  readonly step: number;
  readonly at: Point;
  /** The handle that shapes the curve arriving at the anchor, when that segment is a curve. */
  readonly inHandle?: Point;
  /** The handle that shapes the curve leaving the anchor, when that segment is a curve. */
  readonly outHandle?: Point;
  /** Smooth when both handles lie on one line through the anchor, on opposite sides. */
  readonly kind: "corner" | "smooth";
}

/** Which handle of an anchor. */
export type HandleSide = "in" | "out";

type Step = PathStep;
type Pair = [number, number];

const point = ([x, y]: Pair): Point => ({ x, y });
const pair = (p: Point): Pair => [p.x, p.y];

/** The anchor a step ends at, if it has one (a close doesn't). */
function endOf(step: Step | undefined): Point | undefined {
  if (step === undefined || typeof step === "string") return undefined;
  if ("move" in step) return point(step.move);
  if ("line" in step) return point(step.line);
  if ("curve" in step) return { x: step.curve[4], y: step.curve[5] };
  return undefined;
}

/** The steps of `outline`, as the library reads them. */
function stepsOf(outline: PathOutline): readonly Step[] {
  return outline.steps;
}

const isCurve = (step: Step | undefined): step is Extract<Step, { curve: unknown }> =>
  step !== undefined && typeof step !== "string" && "curve" in step;

const minus = (a: Point, b: Point): Point => ({ x: a.x - b.x, y: a.y - b.y });
const plus = (a: Point, b: Point): Point => ({ x: a.x + b.x, y: a.y + b.y });
const scaled = (a: Point, by: number): Point => ({ x: a.x * by, y: a.y * by });
const length = (a: Point): number => Math.hypot(a.x, a.y);

/** The anchor `index` of `steps` (the step that ends at it), with its handles. */
function anchorAt(steps: readonly Step[], index: number): Anchor | undefined {
  const at = endOf(steps[index]);
  if (at === undefined) return undefined;
  const arriving = steps[index];
  const leaving = steps[index + 1];
  const inHandle = isCurve(arriving) ? { x: arriving.curve[2], y: arriving.curve[3] } : undefined;
  const outHandle = isCurve(leaving) ? { x: leaving.curve[0], y: leaving.curve[1] } : undefined;
  return {
    step: index,
    at,
    ...(inHandle === undefined ? {} : { inHandle }),
    ...(outHandle === undefined ? {} : { outHandle }),
    kind:
      inHandle !== undefined && outHandle !== undefined && straightThrough(at, inHandle, outHandle)
        ? "smooth"
        : "corner",
  };
}

/** Whether `inHandle` and `outHandle` are on opposite sides of `at`, on one line. */
function straightThrough(at: Point, inHandle: Point, outHandle: Point): boolean {
  const a = minus(inHandle, at);
  const b = minus(outHandle, at);
  const la = length(a);
  const lb = length(b);
  if (la < SMOOTH_TOLERANCE || lb < SMOOTH_TOLERANCE) return false;
  const cross = (a.x * b.y - a.y * b.x) / (la * lb);
  const dot = (a.x * b.x + a.y * b.y) / (la * lb);
  return Math.abs(cross) < 1e-3 && dot < 0;
}

/** Every anchor of `outline`, in drawing order. */
export function anchorsOf(outline: PathOutline): Anchor[] {
  const steps = stepsOf(outline);
  return steps.flatMap((_, i) => anchorAt(steps, i) ?? []);
}

/** `outline` with `steps` in place of its own. */
function withSteps(steps: readonly Step[]): PathOutline {
  return { steps: [...steps] } as PathOutline;
}

/** `steps` with the step at `index` replaced. */
function replaced(steps: readonly Step[], index: number, step: Step): Step[] {
  return steps.map((s, i) => (i === index ? step : s));
}

/** A step ending at `to`, of the same kind as `like` (a move stays a move), keeping `like`'s own curve handles. */
function endingAt(like: Step, to: Point): Step {
  if (typeof like !== "string" && "move" in like) return { move: pair(to) };
  if (typeof like !== "string" && "line" in like) return { line: pair(to) };
  if (isCurve(like)) return { curve: [like.curve[0], like.curve[1], like.curve[2], like.curve[3], to.x, to.y] };
  return like;
}

/** The step `step` with its first control point at `to` (a curve only). */
function withFirstHandle(step: Step, to: Point): Step {
  return isCurve(step) ? { curve: [to.x, to.y, step.curve[2], step.curve[3], step.curve[4], step.curve[5]] } : step;
}

/** The step `step` with its second control point at `to` (a curve only). */
function withSecondHandle(step: Step, to: Point): Step {
  return isCurve(step) ? { curve: [step.curve[0], step.curve[1], to.x, to.y, step.curve[4], step.curve[5]] } : step;
}

/** `outline` with the anchor at `index` moved to `to`, its handles moving with it. */
export function movePoint(outline: PathOutline, index: number, to: Point): PathOutline {
  const steps = stepsOf(outline);
  const anchor = anchorAt(steps, index);
  if (anchor === undefined) return outline;
  const by = minus(to, anchor.at);
  let next = replaced(steps, index, endingAt(steps[index] as Step, to));
  const arriving = next[index];
  if (isCurve(arriving) && anchor.inHandle !== undefined) {
    next = replaced(next, index, withSecondHandle(arriving, plus(anchor.inHandle, by)));
  }
  const leaving = next[index + 1];
  if (isCurve(leaving) && anchor.outHandle !== undefined) {
    next = replaced(next, index + 1, withFirstHandle(leaving, plus(anchor.outHandle, by)));
  }
  return withSteps(next);
}

/**
 * `outline` with one handle of the anchor at `index` moved to `to`. A smooth point keeps its other
 * handle on the same line, at the length it had.
 */
export function moveHandle(outline: PathOutline, index: number, side: HandleSide, to: Point): PathOutline {
  const steps = stepsOf(outline);
  const anchor = anchorAt(steps, index);
  if (anchor === undefined) return outline;
  const set = (list: Step[], which: HandleSide, at: Point): Step[] =>
    which === "in"
      ? replaced(list, index, withSecondHandle(list[index] as Step, at))
      : replaced(list, index + 1, withFirstHandle(list[index + 1] as Step, at));
  let next = set([...steps], side, to);
  const other = side === "in" ? anchor.outHandle : anchor.inHandle;
  if (anchor.kind === "smooth" && other !== undefined) {
    const away = minus(anchor.at, to);
    const span = length(away);
    if (span > 1e-9) {
      const mirrored = plus(anchor.at, scaled(away, length(minus(other, anchor.at)) / span));
      next = set(next, side === "in" ? "out" : "in", mirrored);
    }
  }
  return withSteps(next);
}

/** The anchor before `index` in drawing order, wrapping round, or `index` when there is one anchor. */
export function previousOf(outline: PathOutline, index: number): number {
  const all = anchorsOf(outline);
  const at = all.findIndex((a) => a.step === index);
  return all[(at - 1 + all.length) % all.length]?.step ?? index;
}

/** The anchor after `index` in drawing order, wrapping round. */
export function nextOf(outline: PathOutline, index: number): number {
  const all = anchorsOf(outline);
  const at = all.findIndex((a) => a.step === index);
  return all[(at + 1) % all.length]?.step ?? index;
}

/** The step before `index` that has an end, which a segment into `index` starts from. */
function before(steps: readonly Step[], index: number): Point | undefined {
  for (let i = index - 1; i >= 0; i--) {
    const end = endOf(steps[i]);
    if (end !== undefined) return end;
  }
  return undefined;
}

/** A segment from `from` to `to` as a curve with its handles a third of the way along. */
function asCurve(from: Point, to: Point): [Point, Point] {
  const along = scaled(minus(to, from), 1 / 3);
  return [plus(from, along), minus(to, along)];
}

/** `outline` with the anchor at `index` smooth (its handles in line, a third of the way to its neighbours) or a corner (its handles on the point). */
export function setKind(outline: PathOutline, index: number, kind: "corner" | "smooth"): PathOutline {
  const steps = stepsOf(outline);
  const anchor = anchorAt(steps, index);
  if (anchor === undefined || anchor.kind === kind) return outline;
  let next = [...steps];
  if (kind === "corner") {
    if (isCurve(next[index])) next = replaced(next, index, withSecondHandle(next[index] as Step, anchor.at));
    if (isCurve(next[index + 1])) next = replaced(next, index + 1, withFirstHandle(next[index + 1] as Step, anchor.at));
    return withSteps(next);
  }
  const previous = before(steps, index);
  const following = endOf(steps[index + 1]);
  if (previous === undefined || following === undefined) return outline;
  const direction = minus(following, previous);
  const span = length(direction) || 1;
  const unit = scaled(direction, 1 / span);
  const inHandle = minus(anchor.at, scaled(unit, length(minus(anchor.at, previous)) / 3));
  const outHandle = plus(anchor.at, scaled(unit, length(minus(following, anchor.at)) / 3));
  const arriving = next[index] as Step;
  next = replaced(
    next,
    index,
    isCurve(arriving)
      ? withSecondHandle(arriving, inHandle)
      : { curve: [...pair(asCurve(previous, anchor.at)[0]), ...pair(inHandle), anchor.at.x, anchor.at.y] },
  );
  const leaving = next[index + 1] as Step;
  next = replaced(
    next,
    index + 1,
    isCurve(leaving)
      ? withFirstHandle(leaving, outHandle)
      : { curve: [...pair(outHandle), ...pair(asCurve(anchor.at, following)[1]), following.x, following.y] },
  );
  return withSteps(next);
}

/** The midpoint of the curve from `a` through `b` and `c` to `d`, and the two curves it splits it into. */
function splitCurve(a: Point, b: Point, c: Point, d: Point): { mid: Point; first: Step; second: Step } {
  const mid2 = (p: Point, q: Point): Point => scaled(plus(p, q), 0.5);
  const ab = mid2(a, b);
  const bc = mid2(b, c);
  const cd = mid2(c, d);
  const abc = mid2(ab, bc);
  const bcd = mid2(bc, cd);
  const mid = mid2(abc, bcd);
  return {
    mid,
    first: { curve: [ab.x, ab.y, abc.x, abc.y, mid.x, mid.y] },
    second: { curve: [bcd.x, bcd.y, cd.x, cd.y, d.x, d.y] },
  };
}

/** `outline` with a point added halfway along the segment after the anchor at `index`, and the index of the new anchor. */
export function addAfter(outline: PathOutline, index: number): { outline: PathOutline; index: number } {
  const steps = stepsOf(outline);
  const from = endOf(steps[index]);
  const following = steps[index + 1];
  const to = endOf(following);
  if (from === undefined || following === undefined) return { outline, index };
  if (to === undefined) {
    // A close: the segment back to the start of the part.
    const start = steps
      .slice(0, index + 1)
      .reverse()
      .find((s) => typeof s !== "string" && "move" in s);
    const home = endOf(start);
    if (home === undefined) return { outline, index };
    const mid = scaled(plus(from, home), 0.5);
    return {
      outline: withSteps([...steps.slice(0, index + 1), { line: pair(mid) }, ...steps.slice(index + 1)]),
      index: index + 1,
    };
  }
  if (isCurve(following)) {
    const split = splitCurve(
      from,
      { x: following.curve[0], y: following.curve[1] },
      { x: following.curve[2], y: following.curve[3] },
      to,
    );
    return {
      outline: withSteps([...steps.slice(0, index + 1), split.first, split.second, ...steps.slice(index + 2)]),
      index: index + 1,
    };
  }
  const mid = scaled(plus(from, to), 0.5);
  return {
    outline: withSteps([...steps.slice(0, index + 1), { line: pair(mid) }, ...steps.slice(index + 1)]),
    index: index + 1,
  };
}

/**
 * `outline` without the anchor at `index`, and the index of the anchor to select next. The path
 * keeps at least two points; a deleted first point hands its move to the next.
 */
export function removePoint(outline: PathOutline, index: number): { outline: PathOutline; index: number } {
  const steps = stepsOf(outline);
  if (anchorsOf(outline).length <= LEAST_POINTS || endOf(steps[index]) === undefined) return { outline, index };
  const following = steps[index + 1];
  const isMove = typeof steps[index] !== "string" && "move" in (steps[index] as object);
  if (isMove) {
    const to = endOf(following);
    if (to === undefined) return { outline, index };
    return { outline: withSteps([{ move: pair(to) }, ...steps.slice(index + 2)]), index: 0 };
  }
  // The segment that arrived at the point now runs on to what followed it: a curve keeps the handle at its start and the following one's at its end.
  const arriving = steps[index];
  if (isCurve(arriving) && isCurve(following)) {
    const joined: Step = {
      curve: [
        arriving.curve[0],
        arriving.curve[1],
        following.curve[2],
        following.curve[3],
        following.curve[4],
        following.curve[5],
      ],
    };
    return {
      outline: withSteps([...steps.slice(0, index), joined, ...steps.slice(index + 2)]),
      index: Math.max(index - 1, 0),
    };
  }
  return { outline: withSteps([...steps.slice(0, index), ...steps.slice(index + 1)]), index: Math.max(index - 1, 0) };
}

/** Whether `outline` has a point at step `index`. */
export function hasPoint(outline: PathOutline, index: number): boolean {
  return anchorAt(stepsOf(outline), index) !== undefined;
}

/** The anchors of `outline` a person can reach: the same as `anchorsOf`, with the handles of the one at `selected` only (the others stay quiet). */
export function visibleHandles(anchors: readonly Anchor[], selected: number): readonly Anchor[] {
  return anchors.filter((a) => a.step === selected);
}
