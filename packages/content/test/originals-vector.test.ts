import type { ObjectRef, Op, PageObject, PathDetails } from "@laminapdf/sdk";
import { describe, expect, it } from "vitest";
import { Originals } from "../src/originals.ts";

/** A page with a bar (a shape of four corners), an image the file clips and an image it masks. */
function world() {
  const bar = {
    path: {
      steps: [{ move: [10, 10] }, { line: [50, 10] }, { line: [50, 30] }, { line: [10, 30] }, "close"],
    },
    fill: { colour: [1, 0, 0] },
    lineWidth: 1,
    dash: [],
  } as unknown as PathDetails;
  const objects = (): PageObject[] =>
    [
      { kind: "path", bounds: [10, 10, 50, 30], clipped: false, masked: false },
      { kind: "image", bounds: [100, 100, 200, 200], clipped: true, masked: false },
      { kind: "image", bounds: [300, 100, 400, 200], clipped: false, masked: true },
    ].map((o, ordinal) => ({
      ...o,
      object: { ordinal, hash: "h" } as unknown as ObjectRef,
    })) as unknown as PageObject[];
  const edits: Record<string, unknown>[] = [];
  let position = 0;
  let chain: Promise<unknown> = Promise.resolve();
  let originals: Originals;
  const apply = async (list: readonly Op[], _label: string, pages: readonly number[]) => {
    const args = (list[0] as unknown as { args: { edits: Record<string, unknown>[] } }).args;
    edits.push(...args.edits);
    // The page now draws the outline the last editPath gave.
    for (const edit of args.edits) {
      if (edit.editPath !== undefined) bar.path = (edit.editPath as { path: PathDetails["path"] }).path;
    }
    position++;
    await originals.read(pages);
    return true;
  };
  originals = new Originals({
    contentObjects: async () => objects(),
    pathDetails: async () => structuredClone(bar),
    itemsOn: () => [],
    pageId: (page) => `p${page}`,
    pageSize: () => ({ width: 612, height: 792 }),
    apply,
    applyNow: apply,
    enqueue: <T>(work: () => Promise<T>) => {
      const run = chain.then(work);
      chain = run.catch(() => undefined);
      return run;
    },
    position: () => position,
    changed: () => undefined,
    clearAdded: () => undefined,
  });
  return { originals, edits, bar };
}

/** Reads the page and picks object `ordinal`. */
async function pick(w: ReturnType<typeof world>, ordinal: number) {
  await w.originals.read([0]);
  w.originals.choose(0, [w.originals.on(0)[ordinal] as never]);
  // The paint of a picked shape is read in the background.
  await new Promise((resolve) => setTimeout(resolve, 0));
}

describe("the points of a shape", () => {
  it("opens on the first point, one of four", async () => {
    const w = world();
    await pick(w, 0);
    expect(await w.originals.editPoints()).toBe(true);
    const info = w.originals.pointInfo();
    expect([info?.position, info?.total, info?.anchor.at]).toEqual([1, 4, { x: 10, y: 10 }]);
  });

  it("does not open for an image", async () => {
    const w = world();
    await pick(w, 1);
    expect(await w.originals.editPoints()).toBe(false);
    expect(w.originals.editingPoints).toBe(false);
  });

  it("moves a point from the inspector as one editPath of the whole outline", async () => {
    const w = world();
    await pick(w, 0);
    await w.originals.editPoints();
    w.originals.stepPoint("next");
    await w.originals.setPointTo({ x: 60 });
    expect(w.edits).toHaveLength(1);
    expect(w.edits[0]?.editPath).toMatchObject({
      path: { steps: [{ move: [10, 10] }, { line: [60, 10] }, { line: [50, 30] }, { line: [10, 30] }, "close"] },
    });
    // The points follow the page the edit left, and the selection stays on the point.
    expect(w.originals.pointInfo()?.anchor.at).toEqual({ x: 60, y: 10 });
  });

  it("moves a point by a drag as one step, showing it meanwhile", async () => {
    const w = world();
    await pick(w, 0);
    await w.originals.editPoints();
    w.originals.startPoint("anchor", 2);
    expect(w.originals.dragging).toBe(true);
    w.originals.move({ x: 55, y: 40 }, false, false);
    expect(w.originals.pointsView()?.anchors.find((a) => a.step === 2)?.at).toEqual({ x: 55, y: 40 });
    expect(w.edits).toHaveLength(0);
    w.originals.up({ x: 55, y: 40 }, false);
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(w.edits).toHaveLength(1);
    expect(w.originals.pointInfo()?.anchor.at).toEqual({ x: 55, y: 40 });
  });

  it("makes no step for a press that never moved, or one that was cancelled", async () => {
    const w = world();
    await pick(w, 0);
    await w.originals.editPoints();
    w.originals.startPoint("anchor", 1);
    w.originals.up({ x: 50, y: 10 }, false);
    w.originals.startPoint("anchor", 1);
    w.originals.move({ x: 70, y: 10 }, false, false);
    w.originals.up({ x: 70, y: 10 }, true);
    expect(w.edits).toHaveLength(0);
    expect(w.originals.pointInfo()?.anchor.at).toEqual({ x: 50, y: 10 });
  });

  it("adds a point after the selected one and selects it, and deletes it again", async () => {
    const w = world();
    await pick(w, 0);
    await w.originals.editPoints();
    await w.originals.addPointAfter();
    expect(w.originals.pointInfo()).toMatchObject({ position: 2, total: 5, anchor: { at: { x: 30, y: 10 } } });
    await w.originals.deletePoint();
    expect(w.originals.pointInfo()?.total).toBe(4);
  });

  it("keeps two points", async () => {
    const w = world();
    w.bar.path = { steps: [{ move: [0, 0] }, { line: [10, 0] }] } as never;
    await pick(w, 0);
    await w.originals.editPoints();
    expect(w.originals.canDeletePoint).toBe(false);
    expect(await w.originals.deletePoint()).toBe(false);
    expect(w.edits).toHaveLength(0);
  });

  it("ends when another object is picked", async () => {
    const w = world();
    await pick(w, 0);
    await w.originals.editPoints();
    w.originals.choose(0, [w.originals.on(0)[1] as never]);
    expect(w.originals.editingPoints).toBe(false);
  });
});

describe("paint, clipping and masks", () => {
  it("reads the paint of the picked shape", async () => {
    const w = world();
    await pick(w, 0);
    expect(w.originals.paintOf()?.fill).toEqual({ colour: [1, 0, 0] });
  });

  it("sets the paint of the picked shape as one setPaint", async () => {
    const w = world();
    await pick(w, 0);
    await w.originals.setPaint({ fill: "none", line: { width: 3 } });
    expect(w.edits).toEqual([{ setPaint: { object: { ordinal: 0, hash: "h" }, fill: "none", line: { width: 3 } } }]);
  });

  it("says what covers the picked objects", async () => {
    const w = world();
    await pick(w, 1);
    expect(w.originals.coverOf(w.originals.pick as never)).toEqual({ clipped: true, masked: false });
    await pick(w, 2);
    expect(w.originals.coverOf(w.originals.pick as never)).toEqual({ clipped: false, masked: true });
  });

  it("releases the clipping with setClip and no clip, and ends the pick the ordinals moved under", async () => {
    const w = world();
    await pick(w, 1);
    expect(await w.originals.releaseClip()).toBe(true);
    expect(w.edits).toEqual([{ setClip: { object: { ordinal: 1, hash: "h" } } }]);
    expect(w.originals.pick).toBeUndefined();
  });

  it("releases a mask with removeMask, and does nothing for an object without one", async () => {
    const w = world();
    await pick(w, 2);
    expect(await w.originals.releaseMask()).toBe(true);
    expect(w.edits).toEqual([{ removeMask: { object: { ordinal: 2, hash: "h" } } }]);
    await pick(w, 1);
    expect(await w.originals.releaseMask()).toBe(false);
  });
});
