// The desktop's edit session over a stand-in engine: a document whose pages each have a rotation,
// with an undo and redo stack as the engine's model keeps them.

import { describe, expect, it } from "vitest";
import listed from "../../../../fixtures/encrypted/passwords.json" with { type: "json" };
import written from "../../../../fixtures/encrypted/written/expected.json" with { type: "json" };
import { DesktopEdits, type EditOutcome, type EditRequest } from "./desktop-edits.ts";
import fixture from "./edit-outcome.fixture.json" with { type: "json" };

/** The fixtures' passwords, read from their sidecars: no password is written in a test. */
const OPEN = written.files["r6-user.pdf"].password;
const OWNER = written.owner_password;
const USER = listed.files["r4-aes-128-user.pdf"].user;

/**
 * Undoes or redoes `steps` entries with `revert` in one call, as the engine's walk does: one that
 * fails takes back those before it, newest first, and the call fails, unless one before it was
 * skipped, when the walk ends there. `report` makes the answer.
 */
function walk(
  revert: (way: "undo" | "redo") => EditOutcome,
  report: (touched: string[], reversal: EditOutcome["reversal"]) => EditOutcome,
  way: "undo" | "redo",
  steps: number,
): EditOutcome {
  const walked: NonNullable<EditOutcome["reversal"]>[] = [];
  const touched = new Set<string>();
  try {
    for (let n = 0; n < steps; n++) {
      const outcome = revert(way);
      if (outcome.reversal === null) throw new Error("history-mismatch");
      walked.push(outcome.reversal);
      for (const id of outcome.touched) touched.add(id);
    }
  } catch (e) {
    // A skipped move left nothing to take back: the walk ends before the failing move instead.
    if (walked.includes("skipped")) return { ...report([...touched], walked.at(-1) ?? null), walked };
    for (const _ of walked) revert(way === "undo" ? "redo" : "undo");
    throw e;
  }
  return { ...report([...touched], walked.at(-1) ?? null), walked };
}

/** A stand-in engine: three pages, `rotatePage` ops, and undo/redo stacks of rotations. */
function engine(options: { readonly failRedoAfter?: number; readonly skipRedoOfPage?: number } = {}) {
  const rotations = [0, 0, 0];
  /** The file on disk: the rotations a restarted engine opens. */
  const file = [0, 0, 0];
  const done: { page: number; before: number; after: number }[] = [];
  const undone: typeof done = [];
  const calls: EditRequest["kind"][] = [];
  let redos = 0;
  /** Whether a sanitise of earlier versions alone asked the next save for a rewrite. */
  const state: {
    rewrite: boolean;
    protection: string | undefined;
    logs: string[];
    /** The engine's changes of protection, as it keeps them: done (newest last) and undone. */
    done: string[];
    undone: string[];
  } = { rewrite: false, protection: undefined, logs: [], done: [], undone: [] };
  const report = (touched: string[], reversal: EditOutcome["reversal"], changed = true): EditOutcome => ({
    changed,
    reversal,
    touched,
    pageOrder: null,
    pages: rotations.map((rotate, i) => ({ id: `p${i + 1}.0`, width: 612, height: 792, rotate })),
    createdOutlineItems: [],
    createdAnnotations: [],
    outlineRepaired: false,
  });
  /** Applies the log's one `rotatePage` op. */
  const apply = (log: string): EditOutcome => {
    state.logs.push(log);
    const { ops } = JSON.parse(log) as { ops: { op: string; args: { page: string; rotate: number } }[] };
    state.undone.length = 0;
    if (ops[0]?.op === "setEncryption" || ops[0]?.op === "removeEncryption") {
      // A change of protection: no object changes, and no undo entry; the engine keeps its log.
      state.protection = log;
      state.done.push(log);
      return report([], null, false);
    }
    if (ops[0]?.op === "sanitise") {
      // Nothing to remove but earlier versions: no change, a rewrite asked for, and a report.
      state.rewrite = true;
      return { ...report([], null, false), sanitised: { history: [{ kind: "revision" }] } as never };
    }
    const args = ops[0]?.args;
    if (args === undefined) throw new Error("no op");
    const page = Number(args.page.slice(1, -2)) - 1;
    const before = rotations[page] ?? 0;
    if (before === args.rotate) return report([], null, false);
    rotations[page] = args.rotate;
    done.push({ page, before, after: args.rotate });
    undone.length = 0;
    return report([`p${page + 1}.0`], null);
  };
  /** Undoes or redoes the newest entry of its stack. */
  const revert = (way: "undo" | "redo"): EditOutcome => {
    if (way === "redo" && options.failRedoAfter !== undefined && redos++ >= options.failRedoAfter)
      throw new Error("render-failed");
    const [from, to] = way === "undo" ? [done, undone] : [undone, done];
    const entry = from.pop();
    if (entry === undefined) return report([], null, false);
    // A redo that a later change replaced restores nothing, and its entry goes.
    if (way === "redo" && entry.page === options.skipRedoOfPage) return report([], "skipped", false);
    rotations[entry.page] = way === "undo" ? entry.before : entry.after;
    to.push(entry);
    return report([`p${entry.page + 1}.0`], "applied");
  };
  /** The engine's undo or redo of a change of protection: it keeps their op logs. */
  const moveProtection = (way: "undo" | "redo") => {
    const [from, to] = way === "undo" ? [state.done, state.undone] : [state.undone, state.done];
    const log = from.pop();
    if (log === undefined && way === "redo") throw new Error("nothing-to-redo");
    if (log !== undefined) to.push(log);
    state.protection = state.done.at(-1);
  };
  /** The barriers' calls, which change no object: the outcome, or undefined for any other call. */
  const barrier = (request: EditRequest): EditOutcome | undefined => {
    if (request.kind === "cancelRewrite") state.rewrite = false;
    else if (request.kind === "cancelEncryption") moveProtection("undo");
    else if (request.kind === "redoProtection") moveProtection("redo");
    else return undefined;
    return report([], null, false);
  };
  const run = (request: EditRequest): Promise<EditOutcome> => {
    calls.push(request.kind);
    try {
      if (request.kind === "previewSanitise") throw new Error("this engine doesn't preview");
      if (request.kind === "security" || request.kind === "authenticateOwner") throw new Error("not this engine");
      const done = barrier(request);
      if (done !== undefined) return Promise.resolve(done);
      if (request.kind === "walk") return Promise.resolve(walk(revert, report, request.way, request.steps));
      return Promise.resolve(request.kind === "apply" ? apply(request.log) : revert(request.kind as "undo" | "redo"));
    } catch (e) {
      return Promise.reject(e);
    }
  };
  const pages = rotations.map((rotation, index) => ({
    index,
    id: `p${index + 1}.0`,
    width: 612,
    height: 792,
    rotation,
  }));
  /** A restarted engine: the file as it is on disk, with no history. */
  const restart = () => {
    rotations.splice(0, rotations.length, ...file);
    done.length = 0;
    undone.length = 0;
    state.protection = undefined;
    state.done.length = 0;
    state.undone.length = 0;
  };
  /** A save: the file on disk is the document now, and the engine keeps its history. */
  const save = () => {
    file.splice(0, file.length, ...rotations);
  };
  return { run, pages, rotations, calls, restart, save, state };
}

const turn = (page: number, rotate = 90) => [{ op: "rotatePage", args: { page: `p${page}.0`, rotate } }] as never;

describe("the desktop edit session", () => {
  it("records an edit as a step with its pages, and undo and redo move through it", async () => {
    const fake = engine();
    const edits = new DesktopEdits(fake.run, fake.pages);
    const applied = await edits.apply(turn(2), "Rotate page 2");
    const undone = await edits.step(-1);
    const redone = await edits.step(1);
    expect({
      pages: applied.pages.map((page) => [page.index, page.rotation]),
      steps: redone.history.steps.map((step) => [step.label, step.pages]),
      undone: [undone.history.position, undone.history.unsaved, undone.pages[0]?.rotation],
      redone: [redone.history.position, redone.history.unsaved, redone.reverted?.[0]?.way],
    }).toEqual({
      pages: [[1, 90]],
      steps: [["Rotate page 2", [1]]],
      undone: [0, 0, 0],
      redone: [1, 1, "redo"],
    });
  });

  it("records a sanitise of earlier versions alone as a step whose undo drops the rewrite, not another edit", async () => {
    const fake = engine();
    const edits = new DesktopEdits(fake.run, fake.pages);
    await edits.apply(turn(2), "Rotate page 2");
    const sanitised = await edits.apply([{ op: "sanitise", args: { categories: ["history"] } }] as never, "Sanitise");
    const asked = [
      fake.state.rewrite,
      sanitised.history.position,
      sanitised.history.unsaved,
      sanitised.sanitised !== undefined,
    ];
    const undone = await edits.step(-1);
    const afterUndo = [fake.state.rewrite, fake.rotations[1], undone.history.position, fake.calls.at(-1)];
    await edits.step(1);
    expect({ asked, afterUndo, redone: fake.state.rewrite }).toEqual({
      asked: [true, 2, 2, true],
      afterUndo: [false, 90, 1, "cancelRewrite"],
      redone: true,
    });
  });

  describe("protection steps (a protect, a removal of protection)", () => {
    const protect = [{ op: "setEncryption", args: { user: USER, owner: OWNER } }] as never;
    const removal = [{ op: "removeEncryption", args: {} }] as never;

    it("records a protect as a step whose undo drops it and whose redo makes it again", async () => {
      const fake = engine();
      const edits = new DesktopEdits(fake.run, fake.pages);
      const applied = await edits.apply(protect, "Protect document");
      const undone = await edits.step(-1);
      const afterUndo = [undone.history.position, fake.state.protection, fake.calls.at(-1)];
      const redone = await edits.step(1);
      expect([applied.history.position, afterUndo, redone.history.position, fake.calls.at(-1)]).toEqual([
        1,
        [0, undefined, "cancelEncryption"],
        1,
        "redoProtection",
      ]);
      expect(fake.state.protection).toContain("setEncryption");
    });

    it("keeps an earlier protect when a later one is undone, and redoes the later one", async () => {
      const fake = engine();
      const edits = new DesktopEdits(fake.run, fake.pages);
      const first = [{ op: "setEncryption", args: { user: USER } }] as never;
      const second = [{ op: "setEncryption", args: { user: OPEN, owner: OWNER } }] as never;
      await edits.apply(first, "Protect document");
      await edits.apply(second, "Protect document");
      await edits.step(-1);
      const afterUndo = fake.state.protection;
      await edits.step(1);
      expect([afterUndo, fake.state.protection]).toEqual([
        JSON.stringify({ v: 1, ops: first }),
        JSON.stringify({ v: 1, ops: second }),
      ]);
    });

    it("redoes a removal of protection, and makes an earlier one again when a later protect is undone", async () => {
      const fake = engine();
      const edits = new DesktopEdits(fake.run, fake.pages);
      await edits.apply(removal, "Remove protection");
      await edits.step(-1);
      const undone = fake.state.protection;
      await edits.step(1);
      const redone = fake.state.protection;
      await edits.apply(protect, "Protect document");
      await edits.step(-1);
      expect([undone, redone, fake.state.protection]).toEqual([
        undefined,
        JSON.stringify({ v: 1, ops: removal }),
        JSON.stringify({ v: 1, ops: removal }),
      ]);
    });

    it("can't make a protect again in a restarted engine: the document is marked diverged", async () => {
      const fake = engine();
      const edits = new DesktopEdits(fake.run, fake.pages);
      await edits.apply(protect, "Protect document");
      fake.restart();
      await expect(edits.replay()).rejects.toThrow();
      expect(edits.history().diverged).toBe(true);
    });
  });

  describe("rewrite-only steps (a sanitise of earlier versions alone)", () => {
    const sanitise = [{ op: "sanitise", args: { categories: ["history"] } }] as never;

    it("asks for the rewrite again on each redo and drops it on each undo", async () => {
      const fake = engine();
      const edits = new DesktopEdits(fake.run, fake.pages);
      await edits.apply(sanitise, "R1");
      const seen: boolean[] = [fake.state.rewrite];
      for (const delta of [-1, 1, -1] as const) {
        await edits.step(delta);
        seen.push(fake.state.rewrite);
      }
      expect([seen, edits.history().position]).toEqual([[true, false, true, false], 0]);
    });

    it("keeps the rewrite while an earlier rewrite-only step is done, and drops it with the last", async () => {
      const fake = engine();
      const edits = new DesktopEdits(fake.run, fake.pages);
      await edits.apply(sanitise, "R1");
      await edits.apply(sanitise, "R2");
      await edits.step(-1);
      const afterR2 = fake.state.rewrite;
      await edits.step(-1);
      expect([afterR2, fake.state.rewrite, fake.calls.filter((c) => c === "cancelRewrite").length]).toEqual([
        true,
        false,
        1,
      ]);
    });

    it("keeps the rewrite when an edit after it is undone, which the engine undoes itself", async () => {
      const fake = engine();
      const edits = new DesktopEdits(fake.run, fake.pages);
      await edits.apply(sanitise, "R1");
      await edits.apply(turn(1), "E2");
      await edits.step(-1);
      expect([fake.state.rewrite, fake.rotations[0], fake.calls.at(-1)]).toEqual([true, 0, "undo"]);
    });

    it("moves over plain steps in one engine call each way, as single undos and redos would", async () => {
      const fake = engine();
      const edits = new DesktopEdits(fake.run, fake.pages);
      for (const page of [1, 2, 3]) await edits.apply(turn(page), `Rotate page ${page}`);
      fake.calls.length = 0;
      const back = await edits.goTo(0);
      const atStart = { calls: [...fake.calls], rotations: [...fake.rotations], position: edits.history().position };
      fake.calls.length = 0;
      await edits.goTo(3);
      expect({
        atStart,
        reverted: back.reverted?.map((m) => m.step.label),
        touched: back.pages.map((page) => page.id).sort(),
        atEnd: { calls: [...fake.calls], rotations: [...fake.rotations], position: edits.history().position },
      }).toEqual({
        atStart: { calls: ["walk"], rotations: [0, 0, 0], position: 0 },
        reverted: ["Rotate page 3", "Rotate page 2", "Rotate page 1"],
        touched: ["p1.0", "p2.0", "p3.0"],
        atEnd: { calls: ["walk"], rotations: [90, 90, 90], position: 3 },
      });
    });

    it("walks only as far as the goal a skipped redo lowered, before a rewrite step and plain steps", async () => {
      const fake = engine({ skipRedoOfPage: 0 });
      const edits = new DesktopEdits(fake.run, fake.pages);
      await edits.apply(turn(1), "A");
      await edits.apply(sanitise, "R");
      await edits.apply(turn(2), "C");
      await edits.apply(turn(3), "D");
      await edits.apply(turn(2, 180), "E");
      await edits.goTo(0);
      // A's redo is skipped and A goes: four steps done becomes R, C and D, with E still undone.
      await edits.goTo(4);
      const { steps, position } = edits.history();
      expect([steps.map((s) => s.label), position, [...fake.rotations]]).toEqual([
        ["R", "C", "D", "E"],
        3,
        [0, 90, 90],
      ]);
    });

    it("takes back a move whose walk ended early at a failure after a skipped redo, without diverging", async () => {
      const fake = engine({ skipRedoOfPage: 0, failRedoAfter: 2 });
      const edits = new DesktopEdits(fake.run, fake.pages);
      for (const page of [1, 2, 3]) await edits.apply(turn(page), `Rotate page ${page}`);
      await edits.goTo(0);
      // Page 1's redo is skipped, page 2's goes, page 3's fails: the walk answers two, then page 3's redo alone fails.
      await expect(edits.goTo(3)).rejects.toThrow("render-failed");
      const { steps, position, diverged } = edits.history();
      expect([steps.map((s) => s.label), position, diverged, [...fake.rotations]]).toEqual([
        ["Rotate page 2", "Rotate page 3"],
        0,
        false,
        [0, 0, 0],
      ]);
    });

    it("leaves the document and the history as they were when a move over plain steps fails half way", async () => {
      const fake = engine({ failRedoAfter: 1 });
      const edits = new DesktopEdits(fake.run, fake.pages);
      for (const page of [1, 2, 3]) await edits.apply(turn(page), `Rotate page ${page}`);
      await edits.goTo(0);
      await expect(edits.goTo(3)).rejects.toThrow("render-failed");
      expect([edits.history().position, [...fake.rotations]]).toEqual([0, [0, 0, 0]]);
    });

    it("jumps over [R1, E2, R3] in one call each way, the rewrite following", async () => {
      const fake = engine();
      const edits = new DesktopEdits(fake.run, fake.pages);
      await edits.apply(sanitise, "R1");
      await edits.apply(turn(1), "E2");
      await edits.apply(sanitise, "R3");
      fake.calls.length = 0;
      const back = await edits.goTo(0);
      const atStart = [fake.state.rewrite, fake.rotations[0], [...fake.calls]];
      fake.calls.length = 0;
      await edits.goTo(1);
      const atR1 = [fake.state.rewrite, fake.rotations[0]];
      await edits.goTo(3);
      expect({
        atStart,
        reverted: back.reverted?.map((m) => m.step.label),
        atR1,
        atEnd: [fake.state.rewrite, fake.rotations[0]],
      }).toEqual({
        // R3's undo keeps the rewrite (R1 still asks for it); R1's drops it.
        atStart: [false, 0, ["undo", "cancelRewrite"]],
        reverted: ["R3", "E2", "R1"],
        atR1: [true, 0],
        atEnd: [true, 90],
      });
    });

    it("takes back a rewrite-only step's undo when the jump fails after it", async () => {
      const fake = engine({ failRedoAfter: 0 });
      const edits = new DesktopEdits(fake.run, fake.pages);
      await edits.apply(turn(1), "E1");
      await edits.apply(sanitise, "R2");
      await edits.goTo(0);
      // Redoing E1 fails: nothing moved, so R2 stays undone and the rewrite stays dropped.
      await expect(edits.goTo(2)).rejects.toThrow("render-failed");
      expect([edits.history().position, fake.state.rewrite]).toEqual([0, false]);
    });

    it("asks for the rewrite again when the jump that redid it fails later, and takes it back", async () => {
      const fake = engine({ failRedoAfter: 0 });
      const edits = new DesktopEdits(fake.run, fake.pages);
      await edits.apply(sanitise, "R1");
      await edits.apply(turn(1), "E2");
      await edits.goTo(0);
      const dropped = fake.state.rewrite;
      // R1's redo asks for the rewrite again; E2's redo fails, so R1's redo is taken back.
      await expect(edits.goTo(2)).rejects.toThrow("render-failed");
      expect([dropped, edits.history().position, fake.state.rewrite]).toEqual([false, 0, false]);
    });

    it("makes the rewrite-only steps again in a restarted engine, dropping the rewrite for those undone", async () => {
      const fake = engine();
      const edits = new DesktopEdits(fake.run, fake.pages);
      await edits.apply(turn(1), "E1");
      await edits.apply(sanitise, "R2");
      await edits.step(-1);
      fake.restart();
      fake.state.rewrite = false;
      fake.calls.length = 0;
      await edits.replay();
      expect([fake.calls, fake.state.rewrite, fake.rotations[0], edits.history().position]).toEqual([
        ["apply", "apply", "cancelRewrite"],
        false,
        90,
        1,
      ]);
    });

    it("keeps the rewrite of a step the depth limit dropped when a later rewrite-only step is undone", async () => {
      const fake = engine();
      const edits = new DesktopEdits(fake.run, fake.pages);
      await edits.apply(sanitise, "R1");
      // 500 more steps push R1 off the bottom of the history: it can't be undone any more.
      for (let i = 0; i < 500; i++) await edits.apply(turn(1, i % 2 === 0 ? 90 : 0), `E${i}`);
      await edits.apply(sanitise, "R2");
      await edits.step(-1);
      expect([edits.history().steps.some((s) => s.label === "R1"), fake.state.rewrite]).toEqual([false, true]);
    });

    it("starts again after a save that rewrote the file: the next rewrite-only step's undo drops its rewrite", async () => {
      const fake = engine();
      const edits = new DesktopEdits(fake.run, fake.pages);
      await edits.apply(sanitise, "R1");
      // A save with a rewrite asked for rewrites the file, which empties the history.
      fake.state.rewrite = false;
      const saved = await edits.saved(true);
      await edits.apply(sanitise, "R2");
      await edits.step(-1);
      expect([saved.steps.length, saved.unsaved, fake.state.rewrite]).toEqual([0, 0, false]);
    });
  });

  it("records no step for an edit that changed nothing", async () => {
    const fake = engine();
    const edits = new DesktopEdits(fake.run, fake.pages);
    const result = await edits.apply(turn(1, 0), "Rotate page 1");
    expect([result.pages, result.history.steps]).toEqual([[], []]);
  });

  it("goes to a step with one call per step, and drops the steps undone on a new edit", async () => {
    const fake = engine();
    const edits = new DesktopEdits(fake.run, fake.pages);
    await edits.apply(turn(1), "one");
    await edits.apply(turn(2), "two");
    await edits.apply(turn(3), "three");
    const back = await edits.goTo(1);
    const next = await edits.apply(turn(1, 180), "four");
    expect({
      back: [back.history.position, back.pages.map((page) => page.id)],
      rotations: fake.rotations,
      steps: next.history.steps.map((step) => step.label),
    }).toEqual({ back: [1, ["p2.0", "p3.0"]], rotations: [180, 0, 0], steps: ["one", "four"] });
  });

  it("takes back the moves already made when one fails half way, and keeps the history as it was", async () => {
    const fake = engine({ failRedoAfter: 1 });
    const edits = new DesktopEdits(fake.run, fake.pages);
    await edits.apply(turn(1), "one");
    await edits.apply(turn(2), "two");
    await edits.goTo(0);
    await expect(edits.goTo(2)).rejects.toThrow("render-failed");
    // Both moves go as one walk each; the engine takes back the redo that went before the failure.
    expect([edits.history().position, fake.rotations, fake.calls.slice(-2)]).toEqual([0, [0, 0, 0], ["walk", "walk"]]);
  });

  it("runs calls in order: an undo sent with an edit waits for it", async () => {
    const fake = engine();
    const edits = new DesktopEdits(fake.run, fake.pages);
    const both = Promise.all([edits.apply(turn(1), "one"), edits.step(-1)]);
    const [, undone] = await both;
    expect([undone.history.position, fake.rotations[0]]).toEqual([0, 0]);
  });

  it("gives a restarted engine the sources a step took pages from before it makes the step again", async () => {
    const fake = engine();
    const given: (readonly number[])[] = [];
    const edits = new DesktopEdits(fake.run, fake.pages, (sources) => {
      given.push(sources);
      return Promise.resolve();
    });
    await edits.apply(turn(1), "from a file", [7]);
    await edits.apply(turn(2), "plain");
    fake.restart();
    await edits.replay();
    expect(given).toEqual([[7], []]);
  });

  it("marks the document diverged when a source can't be given again", async () => {
    const fake = engine();
    const edits = new DesktopEdits(fake.run, fake.pages, () => Promise.reject(new Error("gone")));
    await edits.apply(turn(1), "from a file", [7]);
    fake.restart();
    await expect(edits.replay()).rejects.toThrow("couldn't be undone");
    expect(edits.history().diverged).toBe(true);
  });

  it("refuses a diverged document's calls with the engine's code, edit-diverged", async () => {
    const fake = engine();
    const edits = new DesktopEdits(fake.run, fake.pages, () => Promise.reject(new Error("gone")));
    await edits.apply(turn(1), "from a file", [7]);
    fake.restart();
    const failed = await edits.replay().catch((e: unknown) => e);
    const refused = await edits.apply(turn(2), "Rotate page 2").catch((e: unknown) => e);
    expect([(failed as { code?: unknown }).code, (refused as { code?: unknown }).code]).toEqual([
      "edit-diverged",
      "edit-diverged",
    ]);
  });

  it("drops the undone steps when a copy with a change cleared them in the engine", async () => {
    const fake = engine();
    const edits = new DesktopEdits(fake.run, fake.pages);
    await edits.apply(turn(1), "one");
    await edits.apply(turn(2), "two");
    await edits.step(-1);
    const cleared = await edits.undoneCleared();
    expect([cleared.steps.length, cleared.position]).toEqual([1, 1]);
  });

  it("makes the edits again in a restarted engine, then undoes the ones that were undone", async () => {
    const fake = engine();
    const edits = new DesktopEdits(fake.run, fake.pages);
    await edits.apply(turn(1), "one");
    await edits.apply(turn(2), "two");
    await edits.step(-1);
    fake.restart();
    const replayed = await edits.replay();
    const redone = await edits.step(1);
    expect([replayed?.history.position, replayed?.pages.length, redone.history.position, fake.rotations]).toEqual([
      1,
      3,
      2,
      [90, 90, 0],
    ]);
  });

  it("counts no edit unsaved once saved, and the next edit as the one unsaved", async () => {
    const fake = engine();
    const edits = new DesktopEdits(fake.run, fake.pages);
    await edits.apply(turn(1), "one");
    await edits.apply(turn(2), "two");
    fake.save();
    const saved = await edits.saved(false);
    await edits.apply(turn(3), "three");
    expect([saved.unsaved, saved.steps.length, edits.history().unsaved]).toEqual([0, 2, 1]);
  });

  it("starts the history again after a save that couldn't keep it", async () => {
    const fake = engine();
    const edits = new DesktopEdits(fake.run, fake.pages);
    await edits.apply(turn(1), "one");
    fake.save();
    const saved = await edits.saved(true);
    expect([saved.unsaved, saved.steps.length, saved.position]).toEqual([0, 0, 0]);
  });

  it("after a save, makes only the later edits again in a restarted engine, and the saved ones leave the history", async () => {
    const fake = engine();
    const edits = new DesktopEdits(fake.run, fake.pages);
    await edits.apply(turn(1), "one");
    fake.save();
    await edits.saved(false);
    await edits.apply(turn(2), "two");
    fake.restart();
    const replayed = await edits.replay();
    const history = edits.history();
    expect([fake.rotations, history.steps.map((step) => step.label), history.unsaved, replayed?.pages.length]).toEqual([
      [90, 90, 0],
      ["two"],
      1,
      3,
    ]);
  });

  it("after a save with nothing since, makes nothing again in a restarted engine and keeps no saved step", async () => {
    const fake = engine();
    const edits = new DesktopEdits(fake.run, fake.pages);
    await edits.apply(turn(1), "one");
    fake.save();
    await edits.saved(false);
    fake.restart();
    const replayed = await edits.replay();
    expect([replayed, edits.history().steps.length, edits.history().unsaved, fake.calls.at(-1)]).toEqual([
      undefined,
      0,
      0,
      "apply",
    ]);
  });

  it("marks the document diverged when a saved edit was undone before the engine restarted", async () => {
    const fake = engine();
    const edits = new DesktopEdits(fake.run, fake.pages);
    await edits.apply(turn(1), "one");
    fake.save();
    await edits.saved(false);
    await edits.step(-1);
    fake.restart();
    await expect(edits.replay()).rejects.toThrow("couldn't be undone");
    expect(edits.history().diverged).toBe(true);
  });

  it("drops the steps undone when an edit fails after changing the document, as the engine's redo stack does", async () => {
    const fake = engine();
    let failWith: string | undefined;
    const run = (request: EditRequest) =>
      failWith !== undefined && request.kind === "apply"
        ? Promise.reject(Object.assign(new Error(failWith), { code: failWith }))
        : fake.run(request);
    const edits = new DesktopEdits(run, fake.pages);
    await edits.apply(turn(1), "one");
    await edits.step(-1);
    failWith = "edit-refused";
    await expect(edits.apply(turn(2), "two")).rejects.toThrow();
    const afterRefusal = edits.history().steps.length;
    failWith = "render-failed";
    await expect(edits.apply(turn(2), "two")).rejects.toThrow();
    expect([afterRefusal, edits.history().steps.length]).toEqual([1, 0]);
  });

  it("reads the outcome the main process sends (src-tauri's test sends the same file)", () => {
    const sample = {
      changed: true,
      reversal: "partial",
      touched: [],
      pageOrder: null,
      pages: [],
      createdOutlineItems: [],
      createdAnnotations: [],
      outlineRepaired: false,
      // `sanitised` is left out when no sanitise ran, and `walked` for a call that isn't a walk, as in the fixture.
    } satisfies Record<Exclude<keyof EditOutcome, "sanitised" | "security" | "walked">, unknown>;
    expect([Object.keys(fixture).sort(), ["applied", "partial", "skipped"].includes(fixture.reversal)]).toEqual([
      Object.keys(sample).sort(),
      true,
    ]);
  });
});
