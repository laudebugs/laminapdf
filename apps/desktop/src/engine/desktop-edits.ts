// The desktop's edit session: the history the web reader's document worker keeps
// (@laminapdf/viewer's edit-history), over the engine process, which makes each call. The engine
// applies an op log, an undo or a redo to its model, draws the pages from the edited file from
// then on, and takes the call back itself when that fails; this keeps the steps, their labels and
// the saved point, and turns the engine's report into the viewer's `EditResult`.

import type { EditHistory, EditResult, OpenedDocument, RevertedStep, ViewerEngine } from "@laminapdf/viewer";
import {
  clearHistory,
  clearRedo,
  historyOf,
  markSaved,
  newSession,
  orderOf,
  type PageOrder,
  placed,
  RewriteSteps,
  record,
  removeStep,
  restore,
  type Session,
  snapshot,
  walkTo,
} from "@laminapdf/viewer/edit-history";

/** A page as the viewer reads it. */
type PageInfo = OpenedDocument["pages"][number];

/** An op of `@laminapdf/sdk`, as the viewer's `applyEdit` takes it. */
type Op = Parameters<ViewerEngine["applyEdit"]>[0][number];

/** How an undo or redo went in the engine. */
type Reversal = "applied" | "partial" | "skipped";

/** What the engine is asked: `EditRequest` in Rust. */
export type EditRequest =
  | { readonly kind: "apply"; readonly log: string }
  | { readonly kind: "undo" }
  | { readonly kind: "redo" }
  /** Undoes or redoes `steps` transactions in one call, drawing the pages once after the last. */
  | { readonly kind: "walk"; readonly way: "undo" | "redo"; readonly steps: number }
  /** What a sanitise of `categories` (a JSON list) would remove, with nothing removed. */
  | { readonly kind: "previewSanitise"; readonly categories: string }
  /** Drops the rewrite a sanitise that removed only earlier versions asked for. */
  | { readonly kind: "cancelRewrite" }
  /** Drops the protect or removal of protection waiting for the save. */
  | { readonly kind: "cancelEncryption" }
  /** Redoes the protect or removal of protection the last `cancelEncryption` took back. */
  | { readonly kind: "redoProtection" }
  /** Gives the permissions password; `wrong-password` when it doesn't match. */
  | { readonly kind: "authenticateOwner"; readonly password: string }
  /** How the document is protected now. */
  | { readonly kind: "security" };

/** A page after an edit, as the main process reports it (`PageMeta` in Rust). */
export interface EditedPage {
  readonly id: string;
  readonly width: number;
  readonly height: number;
  readonly rotate: number;
}

/** What an edit call did: `EditOutcome` in Rust. */
export interface EditOutcome {
  readonly changed: boolean;
  readonly reversal: "applied" | "partial" | "skipped" | null;
  readonly touched: readonly string[];
  readonly pageOrder: readonly string[] | null;
  readonly pages: readonly EditedPage[];
  readonly createdOutlineItems: readonly string[];
  readonly createdAnnotations: readonly string[];
  readonly outlineRepaired: boolean;
  /** How each undo or redo of a walk went, in order; left out for any other call. */
  readonly walked?: readonly Reversal[];
  /** What a sanitise removed, or a preview would: the SDK's `SanitiseReport`. */
  readonly sanitised?: EditResult["sanitised"];
  /** How the document is protected, for a security call or a permissions password. */
  readonly security?: unknown;
}

/** The history of a document with no edits. */
export const NO_EDITS: EditHistory = historyOf(newSession(), false);

/** Why a document takes no more edits once a failed call couldn't be taken back. */
const DIVERGED = "an edit failed and couldn't be undone: the document and the pages drawn may differ; open it again";

/** The error a diverged document's edits are refused with, carrying the engine's code (`edit-diverged`). */
function diverged(cause?: unknown): Error & { readonly code: "edit-diverged" } {
  return Object.assign(new Error(DIVERGED, cause === undefined ? undefined : { cause }), {
    code: "edit-diverged" as const,
  });
}

/** The ops that change only the protection the next save writes, which no object holds. */
const PROTECTION_OPS: ReadonlySet<string> = new Set(["setEncryption", "removeEncryption"]);

/**
 * `log` without the passwords a protect carries: the webview keeps no password, so a protect's
 * step is kept with its log blank: the engine keeps the log for undo and redo (a restarted engine
 * can't make it again).
 */
function keptLog(ops: readonly Op[], log: string): string | undefined {
  return ops.some((op) => op.op === "setEncryption") ? undefined : log;
}

/** Ops that only move pages: the moved pages draw as they did, so none is drawn again. */
const MOVE_OPS: ReadonlySet<string> = new Set(["movePages", "reversePages"]);

/** One document's edit session, over `run`, which sends a call to its engine. */
export class DesktopEdits {
  readonly #run: (request: EditRequest) => Promise<EditOutcome>;
  readonly #session: Session = newSession();
  #order: PageOrder;
  #diverged = false;
  /** The calls in order: each starts once the one before it settled. */
  #queue: Promise<unknown> = Promise.resolve();
  /** The steps that only asked the next save to rewrite the file (a sanitise of earlier versions alone). */
  readonly #rewrites = new RewriteSteps<true>();
  /**
   * The steps that only changed the protection the next save writes (a protect or a removal): the
   * engine keeps no undo entry for them, but keeps their op logs, which undo and redo go back
   * over. The webview keeps no protect's log (it holds the passwords), so a restarted engine
   * can't make the step again.
   */
  readonly #security = new RewriteSteps<true>();
  /** The steps that changed the page list, and whether they only moved pages. */
  readonly #reorders = new Map<number, boolean>();
  /** Each step's op log, to apply again in a restarted engine. */
  readonly #logs = new Map<number, string>();
  /** The source documents (the main process's ids) each step's ops take pages from. */
  readonly #sources = new Map<number, readonly number[]>();
  /** Gives the engine the sources a step needs again, before the step is made again. */
  readonly #restore: (sources: readonly number[]) => Promise<void>;

  constructor(
    run: (request: EditRequest) => Promise<EditOutcome>,
    pages: readonly PageInfo[],
    restore: (sources: readonly number[]) => Promise<void> = () => Promise.resolve(),
  ) {
    this.#run = run;
    this.#restore = restore;
    this.#order = orderOf(pages.map((page) => page.id));
  }

  /** Records a rewrite-only step named `label`, made by op log `log`. */
  #rewrite(label: string, log: string): void {
    // The session forgets its undone steps here, but the engine's model, whose transaction changed
    // nothing, may keep their redo entries: harmless, since no step redoes past this one, and the
    // next edit that changes something clears them.
    const step = record(this.#session, label, [], Date.now(), this.#droppedBarrier);
    this.#keepLog(step.id, log);
    this.#rewrites.add(step.id, true);
  }

  /**
   * After op log `log` changed nothing: a sanitise that removed nothing but earlier versions asked
   * the next save for a rewrite, a step of its own which undo takes back (`cancelRewrite`); so does
   * a protect or a removal of protection (`cancelEncryption`).
   */
  #barrier(ops: readonly Op[], label: string, log: string, outcome: EditOutcome): void {
    if (outcome.sanitised !== undefined) this.#rewrite(label, log);
    else if (ops.length > 0 && ops.every((op) => PROTECTION_OPS.has(op.op))) this.#protection(label, ops, log);
  }

  /** Records a protect or a removal of protection named `label`; a protect's log isn't kept. */
  #protection(label: string, ops: readonly Op[], log: string): void {
    const step = record(this.#session, label, [], Date.now(), this.#droppedBarrier);
    const kept = keptLog(ops, log);
    if (kept !== undefined) this.#keepLog(step.id, kept);
    this.#security.add(step.id, true);
  }

  /** Tells both kinds of barrier step that the depth limit dropped `step`. */
  readonly #droppedBarrier = (step: Parameters<RewriteSteps<true>["dropped"]>[0]): void => {
    this.#rewrites.dropped(step);
    this.#security.dropped(step);
  };

  /**
   * Undoes or redoes a protection step: the engine keeps the op logs of the changes of protection
   * (a protect's holds its passwords, which the webview never keeps), so an undo drops the newest
   * and makes the one before it again, and a redo makes the one undone again.
   */
  async #moveProtection(way: "undo" | "redo"): Promise<void> {
    await this.#call({ kind: way === "undo" ? "cancelEncryption" : "redoProtection" });
  }

  /**
   * Undoes or redoes the rewrite-only step `id`: a redo sends its op log again (the document is as
   * it was then, so it changes nothing and asks for the rewrite again); an undo drops the rewrite,
   * unless another step still asks for it (`RewriteSteps.cancels`).
   */
  async #moveRewrite(id: number, way: "undo" | "redo"): Promise<void> {
    if (way === "redo") {
      await this.#call({ kind: "apply", log: this.#logs.get(id) ?? '{"v":1,"ops":[]}' });
      return;
    }
    if (!this.#rewrites.cancels(this.#session, id)) return;
    await this.#call({ kind: "cancelRewrite" });
  }

  /**
   * Undoes or redoes the next plain step of a move, each call one step, with `left` moves left in
   * it: the first call of a run asks the engine for the whole run in one walk, and the next calls
   * take its answers in turn. A move goes one way only, so the answers kept are the same way's.
   * `heard` gets each answer the engine sends.
   */
  #plainStepper(heard: (outcome: EditOutcome) => void): (way: "undo" | "redo", left: number) => Promise<Reversal> {
    let ready: Reversal[] = [];
    return async (way, left) => {
      const next = ready.shift();
      if (next !== undefined) return next;
      const steps = this.#plainRun(way, left);
      const outcome = await this.#call(steps === 1 ? { kind: way } : { kind: "walk", way, steps });
      const reversals = steps === 1 ? [outcome.reversal] : (outcome.walked ?? []);
      const [first, ...rest] = reversals;
      // A walk ends early when a move fails after a skipped one, and the next call makes that move
      // alone. No answer, or more than asked for: they disagree, which only a bug does.
      if (first === undefined || first === null || reversals.length > steps) {
        throw new Error(`the document has nothing to ${way}`);
      }
      heard(outcome);
      // `walked` holds no nulls: this only narrows the type.
      ready = rest.filter((reversal) => reversal !== null);
      return first;
    };
  }

  /**
   * How many of the next `left` steps an undo (`way`) or a redo moves over the engine can make in
   * one walk: the plain ones up to the first rewrite or protection step, which go one by one.
   */
  #plainRun(way: "undo" | "redo", left: number): number {
    const { steps, position } = this.#session;
    const indices = Array.from({ length: left }, (_, n) => (way === "undo" ? position - 1 - n : position + n));
    const special = indices.findIndex((index) => {
      const id = steps[index]?.id;
      return id !== undefined && (this.#rewrites.has(id) || this.#security.has(id));
    });
    // Asked only at a plain step, so at least that one.
    return Math.max(1, special < 0 ? indices.length : special);
  }

  /** The step an undo (`way`) or a redo moves over next. */
  #next(way: "undo" | "redo"): number | undefined {
    const { steps, position } = this.#session;
    return steps[way === "undo" ? position - 1 : position]?.id;
  }

  /** The history as the interface reads it. */
  history(): EditHistory {
    return historyOf(this.#session, this.#diverged, this.#order);
  }

  /**
   * Applies `ops` as one transaction, recorded as a step named `label`. `sources` are the
   * documents (the main process's ids) the ops take pages from: kept with the step, so a restarted
   * engine is given them again before the step is made again.
   */
  apply(ops: readonly Op[], label: string, sources: readonly number[] = []): Promise<EditResult> {
    return this.#serial(async () => {
      this.#editable();
      const log = JSON.stringify({ v: 1, ops });
      const outcome = await this.#applyLog(log);
      const sanitised = outcome.sanitised === undefined ? {} : { sanitised: outcome.sanitised };
      if (!outcome.changed) {
        this.#barrier(ops, label, log, outcome);
        return { pages: [], history: this.history(), ...sanitised };
      }
      clearRedo(this.#session);
      const pages = pagesOf(outcome);
      const moves = ops.length > 0 && ops.every((op) => MOVE_OPS.has(op.op));
      const moved = this.#moved(pages);
      const step = record(this.#session, label, listed(pages, outcome.touched), Date.now(), this.#droppedBarrier);
      // A protect applied with another change: its passwords aren't kept, so the step isn't made again.
      const kept = keptLog(ops, log);
      if (kept !== undefined) this.#keepLog(step.id, kept);
      if (sources.length > 0) this.#sources.set(step.id, sources);
      if (moved) this.#reorders.set(step.id, moves);
      return {
        ...this.#result(pages, moves ? [] : outcome.touched, moved),
        createdOutlineItems: outcome.createdOutlineItems,
        createdAnnotations: outcome.createdAnnotations,
        outlineRepaired: outcome.outlineRepaired,
        ...sanitised,
      };
    });
  }

  /**
   * What a sanitise of `categories` would remove, with nothing removed: no step, no change. Runs
   * after the calls before it.
   */
  previewSanitise(categories: readonly string[]): Promise<NonNullable<EditResult["sanitised"]>> {
    return this.#serial(async () => {
      this.#editable();
      const outcome = await this.#run({ kind: "previewSanitise", categories: JSON.stringify(categories) });
      if (outcome.sanitised === undefined) throw new Error("the engine sent no sanitise report");
      return outcome.sanitised;
    });
  }

  /** How the document is protected now, as the engine answers (`security` JSON). Runs after the calls before it. */
  security(): Promise<unknown> {
    return this.#serial(async () => (await this.#run({ kind: "security" })).security);
  }

  /**
   * Gives the permissions password, which lifts the file's limits; rejects with the engine's
   * `wrong-password` when it doesn't match. The webview keeps nothing. Runs after the calls before it.
   */
  authenticateOwner(password: string): Promise<unknown> {
    return this.#serial(async () => (await this.#run({ kind: "authenticateOwner", password })).security);
  }

  /**
   * A copy with a change a signature refused was made: applying the change cleared the engine's
   * redo stack, so the steps undone here can't be redone. Runs after the calls before it.
   */
  undoneCleared(): Promise<EditHistory> {
    return this.#serial(() => {
      clearRedo(this.#session);
      return Promise.resolve(this.history());
    });
  }

  /**
   * The document was saved, its file now holding every step done: the history marks that point
   * saved, or starts empty when the save couldn't keep it (`historyCleared`). Runs after the calls
   * before it.
   */
  saved(historyCleared: boolean): Promise<EditHistory> {
    return this.#serial(() => {
      if (historyCleared) {
        clearHistory(this.#session);
        this.#logs.clear();
        this.#sources.clear();
        this.#reorders.clear();
        this.#rewrites.clear();
        this.#security.clear();
      } else {
        markSaved(this.#session);
      }
      return Promise.resolve(this.history());
    });
  }

  /**
   * Makes the edits again in an engine that restarted and opened the file as it is on disk: the
   * steps after the last save (the file holds those before), then undoes those that were undone.
   * The steps the file holds can't be undone in the new engine, so they leave the history.
   * Undefined when there was nothing to make again.
   *
   * @throws when a step fails, or the file isn't a point the history can go on from (the depth
   *   limit dropped steps it lacks, or steps it holds were undone): the document is then marked
   *   diverged, since it can't be what the history says.
   */
  replay(): Promise<EditResult | undefined> {
    return this.#serial(async () => {
      const { steps, position } = this.#session;
      let last: EditOutcome | undefined;
      let inFile = 0;
      try {
        inFile = this.#stepsInFile();
        if (steps.length === inFile && position === inFile) {
          this.#forgetFirst(inFile);
          return undefined;
        }
        last = await this.#applyAgain(steps.slice(inFile));
        last = (await this.#undoAgain(steps, position)) ?? last;
      } catch (e) {
        this.#diverged = true;
        throw diverged(e);
      }
      this.#forgetFirst(inFile);
      if (last === undefined) return undefined;
      const pages = pagesOf(last);
      // Every page may differ from the file as opened: all of them are drawn again.
      return this.#result(
        pages,
        pages.map((page) => page.id),
        this.#moved(pages),
      );
    });
  }

  /** Applies the op logs of `steps` again, oldest first; the last outcome, if any. */
  async #applyAgain(steps: readonly { readonly id: number }[]): Promise<EditOutcome | undefined> {
    let last: EditOutcome | undefined;
    for (const step of steps) {
      const log = this.#logs.get(step.id);
      if (log === undefined) throw new Error("a step has no op log");
      await this.#restore(this.#sources.get(step.id) ?? []);
      last = await this.#run({ kind: "apply", log });
    }
    return last;
  }

  /** Undoes the steps of `steps` from `position` on, newest first; the last outcome, if any. */
  async #undoAgain(steps: readonly { readonly id: number }[], position: number): Promise<EditOutcome | undefined> {
    let last: EditOutcome | undefined;
    const rewriteKept = this.#rewrites.asked(this.#session, position);
    for (let i = steps.length - 1; i >= position; i--) {
      const id = steps[i]?.id;
      if (id !== undefined && this.#security.has(id)) last = await this.#run({ kind: "cancelEncryption" });
      else if (id === undefined || !this.#rewrites.has(id)) last = await this.#run({ kind: "undo" });
      // Undone, so only another step still done may keep the rewrite its op log asked for.
      else if (!rewriteKept) last = await this.#run({ kind: "cancelRewrite" });
    }
    return last;
  }

  /**
   * How many of the steps kept the file on disk holds: those up to the last save.
   * @throws when the file isn't a point the history can go on from.
   */
  #stepsInFile(): number {
    const { position, dropped, saved } = this.#session;
    const inFile = saved === undefined ? -1 : saved - dropped;
    if (inFile < 0) throw new Error("the file holds no point the history can go on from");
    if (position < inFile) throw new Error("edits the file holds were undone");
    return inFile;
  }

  /** Takes the oldest `count` steps, all done, out of the history: the file holds them. */
  #forgetFirst(count: number): void {
    const session = this.#session;
    for (const step of session.steps.splice(0, count)) {
      this.#logs.delete(step.id);
      this.#sources.delete(step.id);
      this.#reorders.delete(step.id);
      this.#rewrites.delete(step.id);
      this.#security.delete(step.id);
    }
    session.dropped += count;
    session.position -= count;
  }

  /** Sends op log `log`. */
  async #applyLog(log: string): Promise<EditOutcome> {
    try {
      return await this.#call({ kind: "apply", log });
    } catch (e) {
      // Only an op's refusal changed nothing. Any other failure came after the change, which the
      // engine took back with an undo: that undo sits on its redo stack, so the steps undone here
      // can't be redone any more. Nothing redoes the undo, and the next edit clears it.
      if (codeOf(e) !== "edit-refused") clearRedo(this.#session);
      throw e;
    }
  }

  /** Keeps step `id`'s op log, and lets go of those of the steps the history no longer has. */
  #keepLog(id: number, log: string): void {
    this.#logs.set(id, log);
    const kept = new Set(this.#session.steps.map((step) => step.id));
    for (const step of this.#logs.keys()) {
      if (kept.has(step)) continue;
      this.#logs.delete(step);
      this.#sources.delete(step);
    }
  }

  /** Undoes (`-1`) or redoes (`+1`) one step, reading where the history stands once the calls before it are done. */
  step(delta: -1 | 1): Promise<EditResult> {
    return this.#serial(() => this.#moveTo(this.#session.position + delta));
  }

  /** Undoes or redoes steps until `position` of them are done. */
  goTo(position: number): Promise<EditResult> {
    return this.#serial(() => this.#moveTo(position));
  }

  async #moveTo(position: number): Promise<EditResult> {
    this.#editable();
    const session = this.#session;
    const kept = snapshot(session);
    const done: RevertedStep[] = [];
    const touched = new Set<string>();
    let last: EditOutcome | undefined;
    const plain = this.#plainStepper((outcome) => {
      for (const id of outcome.touched) touched.add(id);
      last = outcome;
    });
    try {
      await walkTo(
        session,
        position,
        async (way, left) => {
          const step = this.#next(way);
          if (step !== undefined && this.#rewrites.has(step)) {
            await this.#moveRewrite(step, way);
            return "applied";
          }
          if (step !== undefined && this.#security.has(step)) {
            await this.#moveProtection(way);
            return "applied";
          }
          return plain(way, left);
        },
        done,
      );
    } catch (e) {
      await this.#takeBack(kept, done);
      throw e;
    }
    if (last === undefined) return { pages: [], history: this.history() };
    const pages = pagesOf(last);
    const moved = this.#moved(pages);
    const moves = moved && done.every((move) => this.#reorders.get(move.step.id) === true);
    const result = this.#result(pages, moves ? [] : [...touched], moved);
    return { ...result, reverted: done.map((move) => ({ ...move, step: placed(move.step, this.#order) })) };
  }

  /**
   * Takes back the undos and redos in `done`, newest first, and puts the history back as `kept`
   * was, less the steps the engine dropped (a skipped undo or redo leaves it no entry).
   */
  async #takeBack(kept: Session, done: readonly RevertedStep[]): Promise<void> {
    for (const move of [...done].reverse()) {
      if (move.outcome === "skipped") continue;
      try {
        await this.#takeBackOne(move);
      } catch (e) {
        this.#diverged = true;
        throw diverged(e);
      }
    }
    restore(this.#session, kept);
    for (const move of done) {
      if (move.outcome !== "skipped") continue;
      const index = this.#session.steps.findIndex((step) => step.id === move.step.id);
      if (index >= 0) removeStep(this.#session, index, move.way);
    }
  }

  /** Takes back the undo or redo `move`, which the engine applied. */
  async #takeBackOne(move: RevertedStep): Promise<void> {
    const back = move.way === "undo" ? "redo" : "undo";
    if (this.#rewrites.has(move.step.id)) {
      await this.#moveRewrite(move.step.id, back);
      return;
    }
    if (this.#security.has(move.step.id)) {
      await this.#moveProtection(back);
      return;
    }
    const outcome = await this.#run({ kind: back });
    if (outcome.reversal === null || outcome.reversal === "skipped") throw diverged();
  }

  /** Sends `request`; a refusal that says the engine's document diverged marks this one too. */
  async #call(request: EditRequest): Promise<EditOutcome> {
    try {
      return await this.#run(request);
    } catch (e) {
      if (isDiverged(e)) this.#diverged = true;
      throw e;
    }
  }

  /** The result of a call that left `pages`, of which `drawn` (IDs) are to be drawn again. */
  #result(pages: readonly PageInfo[], drawn: readonly string[], moved: boolean): EditResult {
    if (moved) this.#order = orderOf(pages.map((page) => page.id));
    return { pages: listed(pages, drawn), history: this.history(), ...(moved ? { order: pages } : {}) };
  }

  /** Whether `pages` are in another order than the one known. */
  #moved(pages: readonly PageInfo[]): boolean {
    return pages.length !== this.#order.size || pages.some((page, i) => this.#order.get(page.id) !== i);
  }

  #editable(): void {
    if (this.#diverged) throw diverged();
  }

  #serial<T>(call: () => Promise<T>): Promise<T> {
    const run = this.#queue.then(call);
    this.#queue = run.catch(() => undefined);
    return run;
  }
}

/** The engine's pages as the viewer reads them. */
export function pagesOf(outcome: { readonly pages: readonly EditedPage[] }): PageInfo[] {
  return outcome.pages.map((page, index) => ({
    index,
    id: page.id,
    width: page.width,
    height: page.height,
    rotation: page.rotate,
  }));
}

/** The pages of `pages` with these IDs, in page order. */
function listed(pages: readonly PageInfo[], ids: readonly string[]): PageInfo[] {
  const wanted = new Set(ids);
  return pages.filter((page) => wanted.has(page.id));
}

/** Whether `error` is the engine's refusal of a document whose edits went apart from its pages. */
function isDiverged(error: unknown): boolean {
  return codeOf(error) === "edit-diverged";
}

/** The main process's kind of a failed call (`DesktopEngineError.code`), if it has one. */
function codeOf(error: unknown): unknown {
  return typeof error === "object" && error !== null ? (error as { code?: unknown }).code : undefined;
}
