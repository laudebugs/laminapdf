import type { PlannedSave, SaveOptions } from "@laminapdf/sdk";
import { describe, expect, it } from "vitest";
import {
  type EditedCopy,
  type EditHistory,
  type EditResult,
  EMPTY_HISTORY,
  type OpenedDocument,
  type SavedCopy,
} from "../protocol.js";
import { EditSession, type EditSessionHost } from "./session.js";

/** A worker's session in memory: steps by label, and calls in the order they ran. */
class FakeWorker implements EditSessionHost {
  labels: string[] = [];
  position = 0;
  readonly calls: string[] = [];
  /** The next call's outcome for undo and redo. */
  outcome: "applied" | "partial" | "skipped" = "applied";
  fail = false;
  /** The position the last adopted save wrote. */
  saved = 0;
  copies = 0;
  /** The mode each plan, copy and save asked for, in order. */
  readonly modes: (SaveOptions["mode"] | "none")[] = [];
  /** Hears each edit's history before the call answers, as the viewer's `edit` event does. */
  announce: (history: EditHistory) => void = () => undefined;

  history(): EditHistory {
    const steps = this.labels.map((label, i) => ({ id: i + 1, label, pages: [0], pageIds: ["p1.0"], at: 0 }));
    return { ...EMPTY_HISTORY, steps, position: this.position, unsaved: Math.abs(this.position - this.saved) };
  }

  async planSave(options: SaveOptions = {}): Promise<PlannedSave> {
    this.calls.push("plan");
    this.modes.push(options.mode ?? "none");
    return { constraint: "free" } as PlannedSave;
  }

  async copyEdits(options: SaveOptions = {}): Promise<SavedCopy> {
    this.calls.push("copy");
    this.modes.push(options.mode ?? "none");
    await Promise.resolve();
    this.copies += 1;
    return { token: this.copies, bytes: new Uint8Array([this.position]), report: {} as SavedCopy["report"] };
  }

  async copyWithEdit(_ops: unknown, options: SaveOptions = {}): Promise<EditedCopy> {
    this.calls.push("copyWith");
    this.modes.push(options.mode ?? "none");
    return { bytes: new Uint8Array([this.position]), report: {} as EditedCopy["report"], history: this.history() };
  }

  async adoptEdits(): Promise<EditHistory> {
    this.calls.push("adopt");
    this.saved = this.position;
    return this.history();
  }

  async applyEdit(_ops: unknown, { label }: { label: string }): Promise<EditResult> {
    this.calls.push(`apply ${label}`);
    await Promise.resolve();
    if (this.fail) throw new Error("the edit failed");
    this.labels = [...this.labels.slice(0, this.position), label];
    this.position += 1;
    const history = this.history();
    this.announce(history);
    return { pages: [], history };
  }

  async createContentsPage(_placement: unknown, _font: unknown, options: { label: string }): Promise<EditResult> {
    return this.applyEdit([], options);
  }

  async importComments(_bytes: unknown, _options: unknown, options: { label: string }) {
    const edit = await this.applyEdit([], options);
    return { edit, summary: { added: 2, matched: 0, changed: 0, deleted: 0, pages: [0], warnings: [] } };
  }

  async undoEdit(): Promise<EditResult> {
    return this.goToStep(this.position - 1);
  }

  async redoEdit(): Promise<EditResult> {
    return this.goToStep(this.position + 1);
  }

  async goToStep(position: number): Promise<EditResult> {
    this.calls.push(`go ${position}`);
    await Promise.resolve();
    const way = position < this.position ? "undo" : "redo";
    const step = this.history().steps[way === "undo" ? this.position - 1 : this.position];
    this.position = position;
    const reverted = step === undefined ? [] : [{ step, way, outcome: this.outcome } as const];
    return { pages: [], history: this.history(), reverted };
  }

  async editHistory(): Promise<EditHistory> {
    return this.history();
  }
}

const DOCUMENT = {
  id: 1,
  pageCount: 1,
  pages: [],
  needsPassword: false,
  encrypted: false,
} as unknown as OpenedDocument;

function open(worker = new FakeWorker()): { session: EditSession; worker: FakeWorker } {
  const session = new EditSession(worker, () => 0);
  session.reset(DOCUMENT);
  return { session, worker };
}

describe("the edit session store", () => {
  it("is blocked with no document open", () => {
    expect(new EditSession(new FakeWorker()).getState().blocked).toBe("no-document");
  });

  it("takes edits to an encrypted document, which the worker draws with its passwords", async () => {
    const session = new EditSession(new FakeWorker());
    session.reset({ ...DOCUMENT, encrypted: true });
    expect(session.getState().blocked).toBeUndefined();
    await session.apply([], "Rotate page 1");
    expect(session.getState().history.steps.map((s) => s.label)).toEqual(["Rotate page 1"]);
  });

  it("keeps what the file's permissions forbid until the permissions password lifts it", () => {
    const session = new EditSession(new FakeWorker());
    session.reset({ ...DOCUMENT, encrypted: true, forbidden: ["comment", "edit", "organise", "fill"] });
    expect(session.getState().forbidden).toEqual(["comment", "edit", "organise", "fill"]);
    session.permit([]);
    expect(session.getState().forbidden).toEqual([]);
  });

  it("says which tool the file's limits forbid that ops need, by the worker's table", () => {
    const session = new EditSession(new FakeWorker());
    session.reset({ ...DOCUMENT, encrypted: true, forbidden: ["organise"] });
    const page = { op: "rotatePage", args: {} };
    const outline = { op: "moveOutlineItem", args: {} };
    const boxes = { op: "setPageBoxes", args: {} };
    expect([session.forbids([page]), session.forbids([outline]), session.forbids([boxes])]).toEqual([
      "organise",
      "organise",
      undefined,
    ]);
  });

  it("refuses an edit while blocked", async () => {
    const session = new EditSession(new FakeWorker());
    await expect(session.apply([], "Rotate page 1")).rejects.toThrow(/no-document/);
  });

  it("takes the history an edit answers", async () => {
    const { session } = open();
    await session.apply([], "Rotate page 1");
    expect(session.getState().history.steps.map((s) => s.label)).toEqual(["Rotate page 1"]);
  });

  it("takes an import as one step and answers its summary", async () => {
    const { session } = open();
    const { summary } = await session.importComments(new Uint8Array(), {}, "Import comments");
    expect(summary.added).toBe(2);
    expect(session.getState().history.steps.map((s) => s.label)).toEqual(["Import comments"]);
  });

  it("runs calls one after another in the order they were made", async () => {
    const { session, worker } = open();
    await Promise.all([session.apply([], "a"), session.apply([], "b"), session.undo(), session.undo()]);
    expect(worker.calls).toEqual(["apply a", "apply b", "go 1", "go 0"]);
  });

  it("is busy while a call runs and idle after", async () => {
    const { session } = open();
    const running = session.apply([], "a");
    const busy = session.getState().busy;
    await running;
    expect([busy, session.getState().busy]).toEqual([true, false]);
  });

  it("tells its listeners twice an edit: busy, then the answer with busy over", async () => {
    const { session, worker } = open();
    worker.announce = (history) => session.follow(history);
    const heard: { busy: boolean; steps: number; lastMs: number | undefined }[] = [];
    session.subscribe(() => {
      const { busy, history, lastMs } = session.getState();
      heard.push({ busy, steps: history.steps.length, lastMs });
    });
    await session.apply([], "a");
    expect(heard).toEqual([
      { busy: true, steps: 0, lastMs: undefined },
      { busy: false, steps: 1, lastMs: 0 },
    ]);
  });

  it("stays busy, without telling its listeners again, while calls follow one another", async () => {
    const { session } = open();
    const busy: boolean[] = [];
    session.subscribe(() => busy.push(session.getState().busy));
    await Promise.all([session.apply([], "a"), session.apply([], "b")]);
    expect(busy).toEqual([true, true, false]);
  });

  it("redoes a step an undo just queued, however quickly the keys come", async () => {
    const { session, worker } = open();
    await session.apply([], "a");
    await Promise.all([session.undo(), session.redo()]);
    expect([worker.calls, session.getState().history.position]).toEqual([["apply a", "go 0", "go 1"], 1]);
  });

  it("does nothing on undo with nothing done", async () => {
    const { session, worker } = open();
    await session.undo();
    expect(worker.calls).toEqual([]);
  });

  it("does nothing on redo with nothing undone", async () => {
    const { session, worker } = open();
    await session.apply([], "a");
    await session.redo();
    expect(worker.calls).toEqual(["apply a"]);
  });

  it("keeps a partial undo's notice until the next edit", async () => {
    const { session, worker } = open();
    await session.apply([], "a");
    worker.outcome = "partial";
    await session.undo();
    const notice = session.getState().notice?.outcome;
    await session.apply([], "b");
    expect([notice, session.getState().notice]).toEqual(["partial", undefined]);
  });

  it("tells its listeners what an undo did", async () => {
    const { session } = open();
    const heard: string[] = [];
    session.onReverted((steps) => heard.push(...steps.map((s) => `${s.way} ${s.step.label}`)));
    await session.apply([], "a");
    await session.undo();
    expect(heard).toEqual(["undo a"]);
  });

  it("reads the worker's history again after a failed edit", async () => {
    const { session, worker } = open();
    await session.apply([], "a");
    await session.undo();
    worker.labels = [];
    worker.fail = true;
    await expect(session.apply([], "b")).rejects.toThrow();
    expect(session.getState().history.steps).toEqual([]);
  });

  it("tells its listeners which call failed, with an edit's label", async () => {
    const { session, worker } = open();
    const heard: string[] = [];
    session.onFailed(({ call, label }) => heard.push(`${call} ${label ?? ""}`.trim()));
    worker.fail = true;
    await expect(session.apply([], "Rotate page 1")).rejects.toThrow();
    expect(heard).toEqual(["apply Rotate page 1"]);
  });

  it("blocks editing once the worker says the document diverged", () => {
    const { session } = open();
    session.follow({ ...EMPTY_HISTORY, diverged: true });
    expect(session.getState().blocked).toBe("diverged");
  });

  it("drops an answer for a document since replaced", async () => {
    const { session } = open();
    const running = session.apply([], "a");
    session.reset(DOCUMENT);
    await expect(running).rejects.toThrow(/closed/);
  });

  it("goes to a step in one call", async () => {
    const { session, worker } = open();
    await session.apply([], "a");
    await session.apply([], "b");
    await session.goTo(0);
    expect([worker.calls.at(-1), session.getState().history.position]).toEqual(["go 0", 0]);
  });

  describe("saving", () => {
    it("writes the copy, then marks the document saved", async () => {
      const { session, worker } = open();
      await session.apply([], "Rotate page 1");
      const written: number[] = [];
      await session.save({}, async (copy) => {
        written.push(copy.token);
        worker.calls.push("write");
      });
      expect([worker.calls.slice(-3), written, session.getState().history.unsaved]).toEqual([
        ["copy", "write", "adopt"],
        [1],
        0,
      ]);
    });

    it("leaves the document unsaved when the write fails", async () => {
      const { session, worker } = open();
      await session.apply([], "Rotate page 1");
      const failed = session.save({}, () => Promise.reject(new Error("the disk is full")));
      await expect(failed).rejects.toThrow(/disk is full/);
      expect([worker.calls.includes("adopt"), session.getState().history.unsaved, session.getState().saving]).toEqual([
        false,
        1,
        false,
      ]);
    });

    it("reads saving while it writes, and edits wait for it", async () => {
      const { session, worker } = open();
      let finish = () => {};
      const writing = new Promise<void>((resolve) => {
        finish = resolve;
      });
      const saved = session.save({}, () => writing);
      const edit = session.apply([], "Rotate page 1");
      await Promise.resolve();
      await Promise.resolve();
      const during = session.getState().saving;
      finish();
      await saved;
      await edit;
      expect([during, worker.calls]).toEqual([true, ["copy", "adopt", "apply Rotate page 1"]]);
    });

    it("copies without saving for Save a copy", async () => {
      const { session, worker } = open();
      await session.apply([], "Rotate page 1");
      await session.copy({});
      expect([worker.calls.at(-1), session.getState().history.unsaved]).toEqual(["copy", 1]);
    });
    describe("a removal of values from the file", () => {
      const REMOVE = [{ op: "removeMetadata", args: { keys: ["authors"] } }] as never;
      const SET = [{ op: "setMetadata", args: { patch: { title: "T" } } }] as never;

      it("rewrites the whole file, so no earlier revision keeps the values (#795)", async () => {
        const { session, worker } = open();
        await session.apply(SET, "Set title");
        await session.plan({});
        await session.apply(REMOVE, "Remove author");
        await session.plan({});
        await session.plan({ mode: "auto" });
        await session.save({}, async () => undefined);
        await session.plan({});
        expect(worker.modes).toEqual(["none", "fullRewrite", "fullRewrite", "fullRewrite", "none"]);
      });

      it("keeps an explicit mode", async () => {
        const { session, worker } = open();
        await session.apply(REMOVE, "Remove author");
        await session.plan({ mode: "incremental" });
        await session.plan({ mode: "fullRewrite" });
        expect(worker.modes).toEqual(["incremental", "fullRewrite"]);
      });

      it("stops once it is undone, and starts again when it is redone", async () => {
        const { session, worker } = open();
        await session.apply(SET, "Set title");
        await session.apply(REMOVE, "Remove author");
        await session.undo();
        await session.plan({});
        await session.redo();
        await session.plan({});
        expect(worker.modes).toEqual(["none", "fullRewrite"]);
      });

      it("counts for Save a copy and the copy of a change a signature refused", async () => {
        const { session, worker } = open();
        await session.apply(REMOVE, "Remove author");
        await session.copy({});
        const other = open();
        await other.session.copyWith(REMOVE, {});
        await other.session.copyWith(SET, {});
        expect([worker.modes, other.worker.modes]).toEqual([["fullRewrite"], ["fullRewrite", "none"]]);
      });

      it("is done with once a rewrite saved it, even when it was undone and is redone", async () => {
        const { session, worker } = open();
        await session.apply(REMOVE, "Remove author");
        await session.undo();
        await session.save({}, async () => undefined);
        await session.redo();
        await session.plan({});
        expect(worker.modes).toEqual(["none", "fullRewrite"]);
      });

      it("starts over for another document", async () => {
        const { session, worker } = open();
        await session.apply(REMOVE, "Remove author");
        session.reset(DOCUMENT);
        await session.plan({});
        expect(worker.modes).toEqual(["none"]);
      });
    });
  });
});
