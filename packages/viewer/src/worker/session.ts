// The edit session's history (E1 plan §5, ADR 0006 §4 and §7): what the interface lists of the op
// log the model keeps. The model holds the undo records; this holds a step per transaction, with
// its label, pages (by ID, so a step still names its pages after later edits move them) and time, and where the document stands among them. edit.ts moves both
// together, so the steps done are always the model's undo stack and the steps undone its redo
// stack, up to the same depth. The package exports it as `@laminapdf/viewer/edit-history` for an
// editor whose model lives elsewhere: the desktop app's, in its engine process.
//
// Positions are counted from the document as opened: position p (absolute) is the state after the
// p-th step ever made. `saved` is the absolute position the last save wrote, so the semantic dirty
// state is the distance from it, even once the depth limit has dropped the steps back to it (undo
// can't reach it then, but every step since still counts). It is lost when the saved document is
// on no path from here any more: a new edit cleared the steps that led to it, or one was skipped.

import { type EditHistory, type EditStep, HISTORY_DEPTH, type RevertedStep } from "../protocol.js";

/** One document's history. */
export interface Session {
  /** The steps kept, oldest first. */
  readonly steps: EditStep[];
  /** How many of `steps` are done. */
  position: number;
  /** How many of the oldest steps the depth limit dropped. */
  dropped: number;
  /** The absolute position of the last save (0: the file as opened); undefined once it is on no path from here. */
  saved: number | undefined;
  /** The next step's ID. */
  nextId: number;
  /** The most steps kept. */
  readonly depth: number;
}

/** An empty history for a document just opened, keeping `depth` steps. */
export function newSession(depth = HISTORY_DEPTH): Session {
  return { steps: [], position: 0, dropped: 0, saved: 0, nextId: 1, depth };
}

/** The absolute position the document is at. */
const at = (session: Session) => session.dropped + session.position;

/** Where each page is: page IDs in document order. */
export type PageOrder = ReadonlyMap<string, number>;

/** `ids` as a {@link PageOrder}. */
export function orderOf(ids: readonly string[]): PageOrder {
  return new Map(ids.map((id, index) => [id, index]));
}

/**
 * `step` with its pages named where they are in `order`: a step keeps its pages' IDs, so one moved
 * since is named at its new place, and one deleted since is left out. Without an order, as recorded.
 */
export function placed(step: EditStep, order: PageOrder | undefined): EditStep {
  if (order === undefined) return step;
  const pages: number[] = [];
  for (const id of step.pageIds) {
    const index = order.get(id);
    if (index !== undefined) pages.push(index);
  }
  return pages.length === step.pages.length && pages.every((p, i) => p === step.pages[i]) ? step : { ...step, pages };
}

/** What the interface reads of `session`, its steps' pages named where they are in `order`. */
export function historyOf(session: Session, diverged: boolean, order?: PageOrder): EditHistory {
  return {
    steps: session.steps.map((step) => placed(step, order)),
    position: session.position,
    dropped: session.dropped,
    unsaved: unsaved(session),
    diverged,
  };
}

/**
 * Transactions between the document now and the saved one: the distance between their positions,
 * or, with the saved document on no path from here, every step done (at least one: it differs).
 */
function unsaved(session: Session): number {
  if (session.saved === undefined) return Math.max(1, session.position);
  return Math.abs(at(session) - session.saved);
}

/**
 * Forgets the steps undone: a new transaction cleared the model's redo stack. A save among them
 * can no longer be reached.
 */
export function clearRedo(session: Session): void {
  session.steps.length = session.position;
  if (session.saved !== undefined && session.saved > at(session)) session.saved = undefined;
}

/** A page a step touched: its ID, kept, and its index when the step was made. */
export interface TouchedPage {
  readonly id: string;
  readonly index: number;
}

/**
 * Records a transaction the model committed: the steps undone go, and the oldest past the depth,
 * each told to `dropped` (done steps that can't be undone any more).
 */
export function record(
  session: Session,
  label: string,
  pages: readonly TouchedPage[],
  time: number,
  dropped?: (step: EditStep) => void,
): EditStep {
  clearRedo(session);
  const step: EditStep = {
    id: session.nextId++,
    label,
    pages: pages.map((page) => page.index),
    pageIds: pages.map((page) => page.id),
    at: time,
  };
  session.steps.push(step);
  session.position += 1;
  while (session.steps.length > session.depth) {
    const oldest = session.steps.shift() as EditStep;
    session.position -= 1;
    session.dropped += 1;
    dropped?.(oldest);
  }
  return step;
}

/**
 * The steps that only asked the next save to rewrite the file (a sanitise that found nothing to
 * remove but earlier versions), each with what made it (`T`: its ops or op log), to make it again
 * on a redo. The model keeps no undo entry for such a step, only the request, so undoing one drops
 * the request (`cancelRewrite`) unless another step still asks for it: one done before it, or one
 * the depth limit dropped, which can't be undone any more. A save with the request pending rewrites
 * the file, which empties the history ({@link clearHistory}): {@link RewriteSteps.clear} then.
 *
 * @since 0.9.0
 */
export class RewriteSteps<T> {
  readonly #made = new Map<number, T>();
  /** How many such steps the depth limit dropped since the history last emptied. */
  #dropped = 0;
  /** What made the newest such step the depth limit dropped: it stands for good. */
  #floor: T | undefined;

  /** Step `id` only asked for the rewrite; `made` makes it again. */
  add(id: number, made: T): void {
    this.#made.set(id, made);
  }

  /** Whether step `id` only asked for the rewrite. */
  has(id: number): boolean {
    return this.#made.has(id);
  }

  /** What made step `id`, to make it again on a redo. */
  made(id: number): T | undefined {
    return this.#made.get(id);
  }

  /** The depth limit dropped step `step`, done: a rewrite it asked for stands for good. Pass it to {@link record}. */
  readonly dropped = (step: EditStep): void => {
    const made = this.#made.get(step.id);
    if (!this.#made.delete(step.id)) return;
    this.#dropped += 1;
    this.#floor = made;
  };

  /**
   * What made the newest step the depth limit dropped, done for good: what stands once every step
   * still in the history is undone. Undefined when none was dropped.
   *
   * @since 0.9.0
   */
  floor(): T | undefined {
    return this.#floor;
  }

  /**
   * Whether a step still asks for the rewrite once `session` stands at `position`: a rewrite-only
   * step among the first `position` steps (but `except`), or one the depth limit dropped.
   */
  asked(session: Session, position: number, except?: number): boolean {
    if (this.#dropped > 0) return true;
    return session.steps.slice(0, position).some((step) => step.id !== except && this.#made.has(step.id));
  }

  /** Whether undoing step `id`, the newest done, drops the rewrite: nothing else still asks for it. */
  cancels(session: Session, id: number): boolean {
    return !this.asked(session, session.position, id);
  }

  /** Forgets step `id`: the file holds it (a restarted engine opened it). */
  delete(id: number): void {
    this.#made.delete(id);
  }

  /** Forgets every step: the history emptied. */
  clear(): void {
    this.#made.clear();
    this.#dropped = 0;
    this.#floor = undefined;
  }
}

/** How the model's undo or redo of one step went. */
export type Outcome = RevertedStep["outcome"];

/**
 * Moves back over the newest done step, which the model just undid with `outcome`. A skipped
 * undo restored nothing and left no redo entry: the step goes, and the document stays where it
 * was, after it.
 */
export function stepBack(session: Session, outcome: Outcome): RevertedStep {
  const index = session.position - 1;
  const step = session.steps[index];
  if (step === undefined) throw new Error("there is no step to undo");
  if (outcome === "skipped") {
    // The state before the step can't be reached any more; the one after it is where we are.
    removeStep(session, index, "undo");
    return { step, way: "undo", outcome };
  }
  session.position -= 1;
  return { step: mark(session, index, "undo", outcome), way: "undo", outcome };
}

/**
 * Moves forward over the oldest undone step, which the model just redid with `outcome`. A skipped
 * redo left no undo entry: the step goes, and the document stays where it was, before it.
 */
export function stepForward(session: Session, outcome: Outcome): RevertedStep {
  const index = session.position;
  const step = session.steps[index];
  if (step === undefined) throw new Error("there is no step to redo");
  if (outcome === "skipped") {
    removeStep(session, index, "redo");
    return { step, way: "redo", outcome };
  }
  session.position += 1;
  return { step: mark(session, index, "redo", outcome), way: "redo", outcome };
}

/** Marks step `index` partly restored by its `way`, or not, after an undo or redo that went `outcome`. */
function mark(session: Session, index: number, way: "undo" | "redo", outcome: Outcome): EditStep {
  const { partial: _, ...step } = session.steps[index] as EditStep;
  const next: EditStep = outcome === "partial" ? { ...step, partial: way } : step;
  session.steps[index] = next;
  return next;
}

/**
 * Takes out step `index`, which the model no longer has. Its two states become one: after it for
 * an undo that restored nothing, before it for such a redo; the other can't be reached.
 */
export function removeStep(session: Session, index: number, way: "undo" | "redo"): void {
  const before = session.dropped + index;
  session.steps.splice(index, 1);
  if (index < session.position) session.position -= 1;
  const { saved } = session;
  if (saved === undefined) return;
  const lost = way === "undo" ? before : before + 1;
  if (saved === lost) session.saved = undefined;
  else if (saved > before) session.saved = saved - 1;
}

/**
 * Undoes or redoes steps until `target` of them are done, calling `revert` for each move (which
 * makes it in the model and says how it went) with the number of moves left, this one included;
 * `done` collects each move as it is made, so a caller can take them back when one fails. A
 * skipped redo takes its step out without moving the position, so the target, among the steps
 * after it, is one lower.
 */
export async function walkTo(
  session: Session,
  target: number,
  revert: (way: "undo" | "redo", left: number) => Promise<Outcome>,
  done: RevertedStep[],
): Promise<void> {
  let goal = Math.max(0, Math.min(session.steps.length, Math.trunc(target)));
  while (session.position !== goal) {
    const way = session.position > goal ? "undo" : "redo";
    const outcome = await revert(way, Math.abs(goal - session.position));
    done.push(way === "undo" ? stepBack(session, outcome) : stepForward(session, outcome));
    if (way === "redo" && outcome === "skipped") goal -= 1;
  }
}

/** Records the document now as the one saved, for a save that writes the file. */
export function markSaved(session: Session): void {
  session.saved = at(session);
}

/** Empties the history and records the document now as the one saved: a save that couldn't keep it. */
export function clearHistory(session: Session): void {
  session.steps.length = 0;
  session.position = 0;
  session.dropped = 0;
  session.saved = 0;
}

/** A copy of `session` to go back to when a move fails half way. */
export function snapshot(session: Session): Session {
  return { ...session, steps: [...session.steps] };
}

/** Puts `session` back as `kept` was. */
export function restore(session: Session, kept: Session): void {
  session.steps.length = 0;
  session.steps.push(...kept.steps);
  session.position = kept.position;
  session.dropped = kept.dropped;
  session.saved = kept.saved;
  session.nextId = kept.nextId;
}
