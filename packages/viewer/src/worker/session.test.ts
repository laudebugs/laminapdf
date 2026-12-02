import { describe, expect, it } from "vitest";
import {
  clearRedo,
  historyOf,
  markSaved,
  newSession,
  orderOf,
  RewriteSteps,
  record,
  removeStep,
  stepBack,
  stepForward,
  walkTo,
} from "./session.js";

/** A session with `n` steps done, labelled "1", "2", …. */
function withSteps(n: number, depth?: number) {
  const session = newSession(depth);
  for (let i = 1; i <= n; i++) record(session, String(i), [{ id: `p${i}.0`, index: i - 1 }], i);
  return session;
}

const labels = (session: ReturnType<typeof newSession>) => session.steps.map((s) => s.label);

describe("the edit session's history", () => {
  it("starts with nothing to undo and no unsaved change", () => {
    expect(historyOf(newSession(), false)).toEqual({ steps: [], position: 0, dropped: 0, unsaved: 0, diverged: false });
  });

  it("counts each step as an unsaved change", () => {
    expect(historyOf(withSteps(3), false).unsaved).toBe(3);
  });

  it("is clean again once every step is undone", () => {
    const session = withSteps(2);
    stepBack(session, "applied");
    stepBack(session, "applied");
    expect([session.position, historyOf(session, false).unsaved]).toEqual([0, 0]);
  });

  it("keeps undone steps for redo until a new step clears them", () => {
    const session = withSteps(3);
    stepBack(session, "applied");
    const kept = labels(session);
    record(session, "4", [{ id: "p1.0", index: 0 }], 4);
    expect([kept, labels(session)]).toEqual([
      ["1", "2", "3"],
      ["1", "2", "4"],
    ]);
  });

  it("redoes the oldest undone step", () => {
    const session = withSteps(3);
    stepBack(session, "applied");
    stepBack(session, "applied");
    expect(stepForward(session, "applied").step.label).toBe("2");
  });

  it("drops the oldest step past the depth", () => {
    const session = withSteps(4, 3);
    expect([labels(session), session.dropped]).toEqual([["2", "3", "4"], 1]);
  });

  it("keeps 500 steps by default and drops the 501st oldest", () => {
    const session = withSteps(501);
    expect([session.steps.length, session.steps[0]?.label, session.dropped]).toEqual([500, "2", 1]);
  });

  it("counts every step since the save, even those the depth dropped", () => {
    const session = withSteps(4, 3);
    const all = historyOf(session, false).unsaved;
    for (let i = 0; i < 3; i++) stepBack(session, "applied");
    expect([all, historyOf(session, false).unsaved]).toEqual([4, 1]);
  });

  it("measures the distance from the last save", () => {
    const session = withSteps(2);
    markSaved(session);
    record(session, "3", [{ id: "p1.0", index: 0 }], 3);
    stepBack(session, "applied");
    stepBack(session, "applied");
    expect(historyOf(session, false).unsaved).toBe(1);
  });

  it("loses the saved state when a new step clears the steps that led to it", () => {
    const session = withSteps(2);
    markSaved(session);
    stepBack(session, "applied");
    clearRedo(session);
    expect(session.saved).toBeUndefined();
  });

  it("marks a step partly undone", () => {
    const session = withSteps(1);
    expect(stepBack(session, "partial").step.partial).toBe("undo");
  });

  it("marks a step partly redone", () => {
    const session = withSteps(1);
    stepBack(session, "applied");
    expect(stepForward(session, "partial").step.partial).toBe("redo");
  });

  it("clears the partial mark when a later undo restores everything", () => {
    const session = withSteps(1);
    stepBack(session, "partial");
    stepForward(session, "applied");
    expect(session.steps[0]?.partial).toBeUndefined();
  });

  it("removes a step whose undo restored nothing, and stays dirty", () => {
    const session = withSteps(2);
    stepBack(session, "skipped");
    expect([labels(session), session.position, historyOf(session, false).unsaved]).toEqual([["1"], 1, 1]);
  });

  it("removes a step whose redo restored nothing, staying where it was", () => {
    const session = withSteps(2);
    stepBack(session, "applied");
    stepForward(session, "skipped");
    expect([labels(session), session.position]).toEqual([["1"], 1]);
  });

  it("shifts the saved position past a removed step", () => {
    const session = withSteps(3);
    markSaved(session);
    removeStep(session, 0, "undo");
    expect(session.saved).toBe(2);
  });

  it("walks to a step, undoing then redoing", async () => {
    const session = withSteps(3);
    const ways: string[] = [];
    const step = async (way: string) => {
      ways.push(way);
      return "applied" as const;
    };
    await walkTo(session, 1, step, []);
    await walkTo(session, 3, step, []);
    expect([ways, session.position]).toEqual([["undo", "undo", "redo", "redo"], 3]);
  });

  it("stops at the end after a skipped redo takes its step out", async () => {
    const session = withSteps(3);
    await walkTo(session, 0, async () => "applied", []);
    const outcomes = ["skipped", "applied"] as const;
    const done: Parameters<typeof walkTo>[3] = [];
    let n = 0;
    await walkTo(session, 3, async () => outcomes[n++] ?? "applied", done);
    expect([labels(session), session.position, done.length]).toEqual([["2", "3"], 2, 3]);
  });

  it("refuses to undo with nothing done", () => {
    expect(() => stepBack(newSession(), "applied")).toThrow();
  });

  it("names a step's pages where they are now: moved ones at their new place, deleted ones left out", () => {
    const session = newSession();
    record(
      session,
      "Rotate pages 1 and 3",
      [
        { id: "a", index: 0 },
        { id: "c", index: 2 },
      ],
      1,
    );
    // c moved to the front, a was deleted.
    const history = historyOf(session, false, orderOf(["c", "b"]));
    expect(history.steps[0]?.pages).toEqual([0]);
    expect(history.steps[0]?.pageIds).toEqual(["a", "c"]);
  });
});

describe("the rewrite-only steps", () => {
  /** Records a rewrite-only step in `session`, kept by `rewrites`. */
  function rewrite(session: ReturnType<typeof newSession>, rewrites: RewriteSteps<string>, label: string) {
    const step = record(session, label, [], 0, rewrites.dropped);
    rewrites.add(step.id, label);
    return step.id;
  }

  /** Records an ordinary step in `session`. */
  function edit(session: ReturnType<typeof newSession>, rewrites: RewriteSteps<string>, label: string) {
    return record(session, label, [{ id: "p1.0", index: 0 }], 0, rewrites.dropped).id;
  }

  it("drops the rewrite when the only step asking for it is undone", () => {
    const session = newSession();
    const rewrites = new RewriteSteps<string>();
    const r1 = rewrite(session, rewrites, "R1");
    expect([rewrites.has(r1), rewrites.made(r1), rewrites.cancels(session, r1)]).toEqual([true, "R1", true]);
  });

  it("keeps the rewrite while an earlier rewrite-only step is still done", () => {
    const session = newSession();
    const rewrites = new RewriteSteps<string>();
    const r1 = rewrite(session, rewrites, "R1");
    const r2 = rewrite(session, rewrites, "R2");
    const kept = rewrites.cancels(session, r2);
    stepBack(session, "applied");
    expect([kept, rewrites.cancels(session, r1)]).toEqual([false, true]);
  });

  it("drops the rewrite when an ordinary step lies between it and the start", () => {
    const session = newSession();
    const rewrites = new RewriteSteps<string>();
    edit(session, rewrites, "E1");
    const r2 = rewrite(session, rewrites, "R2");
    edit(session, rewrites, "E3");
    stepBack(session, "applied");
    expect(rewrites.cancels(session, r2)).toBe(true);
  });

  it("keeps the rewrite for good once the depth limit dropped a rewrite-only step", () => {
    const session = newSession(2);
    const rewrites = new RewriteSteps<string>();
    const r1 = rewrite(session, rewrites, "R1");
    edit(session, rewrites, "E2");
    const r3 = rewrite(session, rewrites, "R3");
    // R1 fell off the bottom: it can't be undone, so its rewrite stands whatever R3 does.
    expect([labels(session), rewrites.has(r1), rewrites.cancels(session, r3), rewrites.asked(session, 0)]).toEqual([
      ["E2", "R3"],
      false,
      false,
      true,
    ]);
  });

  it("forgets the dropped steps once the history empties", () => {
    const session = newSession(1);
    const rewrites = new RewriteSteps<string>();
    rewrite(session, rewrites, "R1");
    edit(session, rewrites, "E2");
    rewrites.clear();
    const r3 = rewrite(session, rewrites, "R3");
    expect(rewrites.cancels(session, r3)).toBe(true);
  });

  it("doesn't count a rewrite-only step a new edit cleared from the redo end as dropped", () => {
    const session = newSession(3);
    const rewrites = new RewriteSteps<string>();
    edit(session, rewrites, "E1");
    rewrite(session, rewrites, "R2");
    stepBack(session, "applied");
    // R2 is undone, then cleared by E3; E4 and E5 then push E1 off the bottom.
    edit(session, rewrites, "E3");
    edit(session, rewrites, "E4");
    edit(session, rewrites, "E5");
    const r6 = rewrite(session, rewrites, "R6");
    expect([labels(session), rewrites.cancels(session, r6)]).toEqual([["E4", "E5", "R6"], true]);
  });
});

describe("the steps a depth limit dropped for good", () => {
  it("keeps what made the newest dropped step as the floor, until the history empties", () => {
    const steps = new RewriteSteps<string>();
    const session = newSession(2);
    for (const made of ["P1", "E", "E"]) {
      const step = record(session, made, [], 0, steps.dropped);
      if (made === "P1") steps.add(step.id, made);
    }
    const floor = steps.floor();
    steps.clear();
    expect([floor, steps.floor()]).toEqual(["P1", undefined]);
  });
});
