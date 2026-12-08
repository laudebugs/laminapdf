// The edit session as the page sees it (E1 plan §5): a store of the open document's history, which
// the worker holds, and the calls that change it. Calls run one after another in the order they
// were made, so three quick presses of Undo undo three steps; each redraws the pages it touched
// before the next starts. The store's state is what an interface reads: the steps, whether a call
// is running, why editing is blocked, and the last undo or redo that restored only part of a step,
// which stays until the next edit (a toast is never the only place it shows). Saves queue with the
// calls too (E1 plan §7): a save writes a copy, the caller writes it where the file lives, and only
// then does the document take it as saved; edits wait until it is done.

import type { ContentsPlacement, ImportCommentsOptions, Op, PlannedSave, SaveOptions } from "@laminapdf/sdk";
import {
  type EditedCopy,
  type EditHistory,
  type EditResult,
  EMPTY_HISTORY,
  type Forbidden,
  type ImportedComments,
  type OpenedDocument,
  type RevertedStep,
  type SavedCopy,
} from "../protocol.js";
import { needsFor, refusedTool } from "../worker/forbidden.js";
import { withSummary } from "./with-summary.js";

/** Why the document can't be edited now. */
export type EditBlock =
  /** No document is open. */
  | "no-document"
  /** An edit failed and couldn't be undone: it must be opened again. */
  | "diverged";

/** What the edit session's interface reads. */
export interface EditSessionState {
  readonly history: EditHistory;
  /** A call is running, or waiting for the one before it. */
  readonly busy: boolean;
  /** Why editing is blocked; undefined when it isn't. */
  readonly blocked: EditBlock | undefined;
  /**
   * The tools the file's permissions forbid the person who opened it: the interface
   * disables them and says why. Empty when the file forbids nothing, or the owner password opened it.
   */
  readonly forbidden: readonly Forbidden[];
  /** The last undo or redo that left part of a step (or all of it) alone, until the next edit. */
  readonly notice: RevertedStep | undefined;
  /** How long the last call took from the call to its pages redrawn, in ms (E1 plan §6's measure). */
  readonly lastMs: number | undefined;
  /** A save is writing: edits, undo and redo wait for it, and the interface says "Saving…". */
  readonly saving: boolean;
}

/** What the session drives: the viewer's edit calls, which redraw the pages they touch. */
export interface EditSessionHost {
  applyEdit(ops: readonly Op[], options: { readonly label: string }): Promise<EditResult>;
  /** Inserts a contents page of the bookmarks laid out in `font`, as one step. */
  createContentsPage(
    placement: ContentsPlacement,
    font: Uint8Array,
    options: { readonly label: string },
  ): Promise<EditResult>;
  /** Imports the comments file `bytes` as one step. */
  importComments(
    bytes: Uint8Array,
    options: ImportCommentsOptions,
    call: { readonly label: string },
  ): Promise<ImportedComments>;
  undoEdit(): Promise<EditResult>;
  redoEdit(): Promise<EditResult>;
  goToStep(position: number): Promise<EditResult>;
  /** The worker's history now, read after a call failed (a failed edit can clear the steps undone). */
  editHistory(): Promise<EditHistory>;
  /** How a save with `options` would go. */
  planSave(options: SaveOptions): Promise<PlannedSave>;
  /** A copy of the document as a save with `options` writes it; the document stays unsaved. */
  copyEdits(options: SaveOptions): Promise<SavedCopy>;
  /** A copy as a save with `options` writes it with `ops` applied, which the document never takes. */
  copyWithEdit(ops: readonly Op[], options: SaveOptions): Promise<EditedCopy>;
  /** Makes the copy `token` names the saved file, once it is written. */
  adoptEdits(token: number): Promise<EditHistory>;
}

/** Called after an undo or redo, with each step it took back or made again. */
export type RevertListener = (reverted: readonly RevertedStep[]) => void;

/** A call of the session that failed: which, the edit's label for an edit, and why. */
export interface EditFailure {
  readonly call: "apply" | "undo" | "redo" | "goTo";
  readonly label?: string;
  readonly error: unknown;
}

/** Called when a call failed, so the interface can say so: nothing else reports it. */
export type FailureListener = (failure: EditFailure) => void;

/**
 * The ops that take values out of the file (the Properties dialog's removals and replaced XMP
 * packets). An incremental save leaves the old values readable in the file's earlier revisions, so
 * a save with one of these done rewrites the whole file ([ADR 0007] §1; issue #795).
 *
 * [ADR 0007]: https://github.com/laudebugs/laminapdf/blob/main/docs/decisions/0007-save-planner.md
 */
const REMOVING_OPS: ReadonlySet<string> = new Set(["removeMetadata", "removeXmpProperty", "replaceXmpPacket"]);

/** Whether any of `ops` is one of {@link REMOVING_OPS}. */
function removes(ops: readonly Op[]): boolean {
  return ops.some((op) => REMOVING_OPS.has((op as { readonly op?: string }).op ?? ""));
}

/** No tool forbidden: one array, so a state that changes nothing else keeps its identity. */
const NONE_FORBIDDEN: readonly Forbidden[] = [];

const CLOSED: EditSessionState = {
  history: EMPTY_HISTORY,
  busy: false,
  blocked: "no-document",
  forbidden: NONE_FORBIDDEN,
  notice: undefined,
  lastMs: undefined,
  saving: false,
};

/**
 * A session with no document, which can do nothing: what an interface reads while none is open,
 * in place of a store of its own.
 */
export const CLOSED_SESSION = {
  /** The closed state: no steps, nothing unsaved, edits blocked. */
  getState: (): EditSessionState => CLOSED,
  /** Never calls `listener`: a closed session doesn't change. */
  subscribe:
    (_listener: () => void): (() => void) =>
    () =>
      undefined,
  /** Does nothing. */
  undo: (): Promise<undefined> => Promise.resolve(undefined),
  /** Does nothing. */
  redo: (): Promise<undefined> => Promise.resolve(undefined),
  /** Does nothing. */
  goTo: (_position: number): Promise<undefined> => Promise.resolve(undefined),
} as const;

/** The open document's edit session (`viewer.edits`). */
export class EditSession {
  readonly #host: EditSessionHost;
  readonly #listeners = new Set<() => void>();
  readonly #reverted = new Set<RevertListener>();
  readonly #failed = new Set<FailureListener>();
  #state: EditSessionState = CLOSED;
  /** The calls waiting, the newest last: each starts when the one before it settles. */
  #queue: Promise<unknown> = Promise.resolve();
  #waiting = 0;
  /**
   * A call of `#run` is waiting for its host. The viewer's `edit` event hands the session the
   * call's history (`follow`) just before the call answers with the same: the listeners hear of
   * both with the answer, in one notification.
   */
  #answering = false;
  /** The state changed and the listeners haven't heard yet. */
  #untold = false;
  /** Counts documents, so an answer for one since replaced changes nothing. */
  #turn = 0;
  /** The ids of the steps that removed values from the file and are not saved yet. */
  readonly #removals = new Set<number>();
  /** A removal whose step the history no longer lists: assumed done until a rewrite saves it. */
  #lostRemoval = false;
  readonly #now: () => number;

  constructor(host: EditSessionHost, now: () => number = () => performance.now()) {
    this.#host = host;
    this.#now = now;
  }

  /** The session now: its history, whether a call is running, and why edits are blocked, if they are. */
  getState = (): EditSessionState => this.#state;

  /** Calls `listener` whenever the state changes; returns the function that stops it. */
  subscribe = (listener: () => void): (() => void) => {
    this.#listeners.add(listener);
    return () => this.#listeners.delete(listener);
  };

  /** Calls `listener` after each undo or redo, with what it did; returns the function that stops it. */
  onReverted(listener: RevertListener): () => void {
    this.#reverted.add(listener);
    return () => this.#reverted.delete(listener);
  }

  /**
   * Calls `listener` when a call fails (the edit, undo, redo or move changed nothing); returns the
   * function that stops it. The call's promise rejects too.
   */
  onFailed(listener: FailureListener): () => void {
    this.#failed.add(listener);
    return () => this.#failed.delete(listener);
  }

  /** Starts over for `document` (undefined: none is open). */
  reset(document: OpenedDocument | undefined): void {
    this.#turn += 1;
    this.#removals.clear();
    this.#lostRemoval = false;
    this.#set({
      history: EMPTY_HISTORY,
      blocked: document === undefined ? "no-document" : undefined,
      forbidden: document?.forbidden ?? NONE_FORBIDDEN,
      notice: undefined,
      lastMs: undefined,
      saving: false,
    });
  }

  /**
   * Takes what the file's permissions forbid now: less once the permissions password was given,
   * or a save wrote other limits.
   *
   * @since 0.9.0
   */
  permit(forbidden: readonly Forbidden[]): void {
    this.#permit(forbidden);
  }

  /**
   * The first tool the file's limits forbid that `ops` need (`comment`, `edit`, `organise`,
   * `fill`), else undefined: what the worker would refuse with `edit-forbidden`, by the same table.
   *
   * @since 0.9.0
   */
  forbids(ops: readonly { readonly op: string; readonly args?: unknown }[]): Forbidden | undefined {
    return refusedTool(
      ops.flatMap((op) => needsFor(op)),
      this.#state.forbidden,
    );
  }

  #permit(forbidden: readonly Forbidden[]): void {
    const same =
      forbidden.length === this.#state.forbidden.length && forbidden.every((f) => this.#state.forbidden.includes(f));
    if (!same) this.#set({ forbidden: forbidden.length === 0 ? NONE_FORBIDDEN : forbidden });
  }

  /**
   * Takes a history the worker gave outside a call of this session: a restarted worker's replay,
   * or an empty one when the edits were lost.
   */
  follow(history: EditHistory): void {
    // A replay may number its steps afresh: a removal it no longer names is assumed still done.
    const listed = new Set(history.steps.map((step) => step.id));
    if ([...this.#removals].some((id) => !listed.has(id))) this.#lostRemoval = true;
    const next = { history, ...(history.diverged ? { blocked: "diverged" as const } : {}) };
    if (this.#answering) this.#setQuietly(next);
    else this.#set(next);
  }

  /**
   * How a save with `options` would go: its constraint, the signatures it would break, its mode
   * and the conformance warnings. Read after the calls before it.
   */
  plan(options: SaveOptions): Promise<PlannedSave> {
    return this.#queued(() => this.#host.planSave(this.#rewriting(options)));
  }

  /**
   * Saves: a copy with `options`, which `write` puts where the file lives; once that worked, the
   * document takes the copy as its saved file and the history marks the point saved. A failed
   * plan, copy or write rejects, and the document stays unsaved. `saving` is set meanwhile, and
   * edits wait.
   */
  save(options: SaveOptions, write: (copy: SavedCopy) => Promise<void>): Promise<SavedCopy> {
    const turn = this.#turn;
    return this.#queued(async () => {
      this.#set({ saving: true });
      try {
        const rewrites = this.#rewriting(options);
        const copy = await this.#host.copyEdits(rewrites);
        await write(copy);
        const history = await this.#host.adoptEdits(copy.token);
        if (turn === this.#turn) {
          if (rewrites.mode === "fullRewrite") this.#saved(history);
          this.#set({ history });
        }
        return copy;
      } finally {
        if (turn === this.#turn) this.#set({ saving: false });
      }
    });
  }

  /** A copy of the document as a save with `options` writes it, which leaves it unsaved (Save a copy). */
  copy(options: SaveOptions): Promise<SavedCopy> {
    return this.#queued(() => this.#host.copyEdits(this.#rewriting(options)));
  }

  /**
   * A copy of the document as a save with `options` writes it with `ops` applied, which leaves the
   * document as it was (Save a copy of a change a signature refused). Its undone steps go: the
   * history follows through the viewer's `edit` event.
   */
  copyWith(ops: readonly Op[], options: SaveOptions): Promise<EditedCopy> {
    return this.#queued(() => this.#host.copyWithEdit(ops, this.#rewriting(options, removes(ops))));
  }

  /** Runs `call` after the calls before it, for this document only, unless editing is blocked by then. */
  #queued<R>(call: () => Promise<R>): Promise<R> {
    const turn = this.#turn;
    const run = this.#queue.then(() => {
      if (turn !== this.#turn) throw new Error("the document was closed");
      const { blocked } = this.#state;
      if (blocked !== undefined) throw new Error(`the document can't be saved: ${blocked}`);
      return call();
    });
    this.#queue = run.catch(() => undefined);
    return run;
  }

  /** Applies `ops` as one step named `label` ("Rotate page 5"). Rejects as the edit failed. */
  apply(ops: readonly Op[], label: string): Promise<EditResult> {
    return this.#run(
      async () => {
        const result = await this.#host.applyEdit(ops, { label });
        if (removes(ops)) this.#noteRemoval(result.history);
        return result;
      },
      true,
      { call: "apply", label },
    );
  }

  /**
   * `options`, with the mode a full rewrite when a removal is done and not saved yet and the caller
   * left the mode to the planner: the old values then leave the file, not only its newest revision.
   * An explicit mode is the caller's; `force` rewrites whatever `ops` the call applies.
   */
  #rewriting(options: SaveOptions, force = false): SaveOptions {
    const open = options.mode === undefined || options.mode === "auto";
    return open && (force || this.#rewrites()) ? { ...options, mode: "fullRewrite" } : options;
  }

  /** Whether a removal that no save has rewritten is done: its step is before the history's position. */
  #rewrites(): boolean {
    if (this.#lostRemoval) return true;
    const { steps, position } = this.#state.history;
    const oldest = steps[0]?.id;
    return (
      steps.slice(0, position).some((step) => this.#removals.has(step.id)) ||
      (oldest !== undefined && [...this.#removals].some((id) => id < oldest))
    );
  }

  /** Remembers the step an edit that removed values just made (the newest one done). */
  #noteRemoval(history: EditHistory): void {
    const step = history.steps[history.position - 1];
    if (step !== undefined) this.#removals.add(step.id);
  }

  /**
   * After a full rewrite saved: the removals done are rewritten; one undone and waiting to be
   * redone still counts.
   */
  #saved(history: EditHistory): void {
    this.#lostRemoval = false;
    for (const step of history.steps.slice(0, history.position)) this.#removals.delete(step.id);
    const oldest = history.steps[0]?.id;
    for (const id of [...this.#removals]) if (oldest === undefined || id < oldest) this.#removals.delete(id);
  }

  /**
   * Inserts a contents page made from the bookmarks, laid out in `font`, as one step named `label`.
   * Rejects as the edit failed.
   */
  createContentsPage(placement: ContentsPlacement, font: Uint8Array, label: string): Promise<EditResult> {
    return this.#run(() => this.#host.createContentsPage(placement, font, { label }), true, { call: "apply", label });
  }

  /**
   * Imports the XFDF or FDF file `bytes` as one step named `label`, as `options` say. Rejects as
   * the edit failed (`interchange-malformed` and the like change nothing).
   */
  async importComments(bytes: Uint8Array, options: ImportCommentsOptions, label: string): Promise<ImportedComments> {
    return withSummary((pass) =>
      this.#run(async () => pass(await this.#host.importComments(bytes, options, { label })), true, {
        call: "apply",
        label,
      }),
    );
  }

  /** Undoes the newest done step; resolves undefined when there was none. */
  undo(): Promise<EditResult | undefined> {
    return this.#run(() => (this.#state.history.position > 0 ? this.#host.undoEdit() : undefined), false, {
      call: "undo",
    });
  }

  /** Redoes the oldest undone step; resolves undefined when there was none. */
  redo(): Promise<EditResult | undefined> {
    // Read once the calls before it are done: an undo queued just before makes a step to redo.
    return this.#run(
      () => {
        const { history } = this.#state;
        return history.position < history.steps.length ? this.#host.redoEdit() : undefined;
      },
      false,
      { call: "redo" },
    );
  }

  /** Undoes or redoes steps until `position` of them are done, in one call. */
  goTo(position: number): Promise<EditResult | undefined> {
    return this.#run(
      () => (position === this.#state.history.position ? undefined : this.#host.goToStep(position)),
      false,
      { call: "goTo" },
    );
  }

  /**
   * Runs `call` after the calls before it, unless editing is blocked by then; takes its history.
   * An edit (`clears`) drops the last partial undo's notice.
   */
  #run<R extends EditResult | undefined>(
    call: () => Promise<R> | R,
    clears: boolean,
    what: Omit<EditFailure, "error">,
  ): Promise<R> {
    const turn = this.#turn;
    this.#waiting += 1;
    this.#set({ busy: true });
    const run = this.#queue.then(async () => {
      const { blocked } = this.#state;
      if (turn !== this.#turn) throw new Error("the document was closed");
      if (blocked !== undefined) throw new Error(`the document can't be edited: ${blocked}`);
      const started = this.#now();
      try {
        const result = await this.#whileAnswering(call);
        if (result !== undefined && turn === this.#turn) this.#took(result, clears, this.#now() - started);
        // What `follow` held back while the call ran, when `#took` didn't tell it.
        else this.#tell();
        return result;
      } catch (error) {
        this.#tell();
        await this.#failedCall(turn, { ...what, error });
        throw error;
      }
    });
    const settled = run.finally(() => {
      this.#waiting -= 1;
      if (this.#waiting === 0) this.#set({ busy: false });
    });
    this.#queue = settled.catch(() => undefined);
    return run;
  }

  /** Runs `call`, `#answering` until it settles. */
  async #whileAnswering<R>(call: () => Promise<R> | R): Promise<R> {
    this.#answering = true;
    try {
      return await call();
    } finally {
      this.#answering = false;
    }
  }

  /** After a failed call: the worker's history read again, and the failure told to the listeners. */
  async #failedCall(turn: number, failure: EditFailure): Promise<void> {
    await this.#reread(turn);
    if (turn !== this.#turn) return;
    for (const listener of [...this.#failed]) listener(failure);
  }

  /** Reads the worker's history after a failed call; a document that diverged blocks editing. */
  async #reread(turn: number): Promise<void> {
    try {
      const history = await this.#host.editHistory();
      if (turn === this.#turn) this.follow(history);
    } catch {
      // The document went (closed, or the worker restarted): its own reset or replay follows.
    }
  }

  #took(result: EditResult, clears: boolean, ms: number): void {
    const reverted = result.reverted ?? [];
    const notice = [...reverted].reverse().find((step) => step.outcome !== "applied");
    this.#set({
      history: result.history,
      lastMs: ms,
      // `#waiting` still counts this call (`#run`'s finally takes it off): the last call waiting
      // goes idle with its answer, in the same notification.
      busy: this.#waiting > 1,
      ...(clears ? { notice: undefined } : notice === undefined ? {} : { notice }),
      ...(result.history.diverged ? { blocked: "diverged" as const } : {}),
    });
    if (reverted.length > 0) for (const listener of [...this.#reverted]) listener(reverted);
  }

  /** Takes the fields of `next` that differ, and tells the listeners unless nothing did. */
  #set(next: Partial<EditSessionState>): void {
    this.#setQuietly(next);
    this.#tell();
  }

  /** Takes the fields of `next` that differ, and leaves telling the listeners to `#tell`. */
  #setQuietly(next: Partial<EditSessionState>): void {
    const changed = (Object.keys(next) as (keyof EditSessionState)[]).some((key) => next[key] !== this.#state[key]);
    if (!changed) return;
    this.#state = { ...this.#state, ...next };
    this.#untold = true;
  }

  /** Tells the listeners of the changes they haven't heard of, if there are any. */
  #tell(): void {
    if (!this.#untold) return;
    this.#untold = false;
    for (const listener of [...this.#listeners]) listener();
  }
}
