// Rewrite-only steps in the document worker, in Chromium, Firefox and WebKit: a sanitise that
// finds nothing to remove but earlier versions changes no object, only asks the next save to
// rewrite the file. The worker records it as a step of its own, whose undo drops the request
// unless another step still asks for it, and whose redo asks again; through jumps, a move taken
// back, the depth limit, a save, a restarted worker and the copy that lays out text.

import { Builder, Document, init, type Op } from "@laminapdf/sdk";
import type { ViewerClient } from "@laminapdf/viewer";
import { afterEach, beforeAll, describe, expect, it } from "vitest";
import { hook, next, rejection, testViewer } from "./helpers.js";

/** A one-page file with an earlier version: a title added in a revision appended to it. */
let bytes: Uint8Array;
let rpc: ViewerClient | undefined;

beforeAll(async () => {
  await init();
  const b = new Builder({ id: new TextEncoder().encode("lamina-e11g-rwrt"), producer: "lamina tests" });
  b.page([612, 792]).finish();
  const built = b.finish();
  const first = built.save();
  built.free();
  const doc = Document.open(first);
  doc.apply([title("First")]);
  bytes = doc.save({ mode: "incremental" });
  doc.free();
});

afterEach(() => {
  rpc?.terminate();
  rpc = undefined;
});

/** The op that sets the title to `text`: it changes no page. */
function title(text: string): Op {
  return { op: "setInfo", args: { patch: { title: text } } } as Op;
}

/** A sanitise of earlier versions alone: in this file, a rewrite-only step. */
const SANITISE = [{ op: "sanitise", args: { categories: ["history"] } }] as Op[];

async function opened(): Promise<ViewerClient> {
  rpc = await testViewer("pdfium");
  await rpc.open(bytes);
  return rpc;
}

/** Whether the next save would rewrite the file because an op asked for it. */
async function rewriting(client: ViewerClient): Promise<boolean> {
  return (await client.planSave({})).rewriteReasons.includes("opRequiresRewrite");
}

describe("rewrite-only steps", () => {
  it("records a sanitise of earlier versions alone as a step, which undo and redo take back and make again", async () => {
    const client = await opened();
    const applied = await client.applyEdit(SANITISE, { label: "R1" });
    const seen = [await rewriting(client)];
    for (const move of ["undo", "redo", "undo"] as const) {
      await (move === "undo" ? client.undoEdit() : client.redoEdit());
      seen.push(await rewriting(client));
    }
    expect([applied.sanitised?.history.length, applied.history.steps.map((s) => s.label), seen]).toEqual([
      1,
      ["R1"],
      [true, false, true, false],
    ]);
  });

  it("keeps the rewrite while an earlier rewrite-only step is done, and drops it with the last", async () => {
    const client = await opened();
    await client.applyEdit(SANITISE, { label: "R1" });
    await client.applyEdit(SANITISE, { label: "R2" });
    await client.undoEdit();
    const afterR2 = await rewriting(client);
    await client.undoEdit();
    expect([afterR2, await rewriting(client)]).toEqual([true, false]);
  });

  it("keeps the rewrite when an ordinary edit after it is undone", async () => {
    const client = await opened();
    await client.applyEdit(SANITISE, { label: "R1" });
    await client.applyEdit([title("Second")], { label: "E2" });
    await client.undoEdit();
    expect([await rewriting(client), (await client.editHistory()).position]).toEqual([true, 1]);
  });

  it("jumps over [R1, E2, R3] in one call each way, the rewrite following", async () => {
    const client = await opened();
    await client.applyEdit(SANITISE, { label: "R1" });
    await client.applyEdit([title("Second")], { label: "E2" });
    await client.applyEdit(SANITISE, { label: "R3" });
    const back = await client.goToStep(0);
    const atStart = await rewriting(client);
    await client.goToStep(1);
    const atR1 = await rewriting(client);
    await client.goToStep(3);
    expect([back.reverted?.map((m) => m.step.label), atStart, atR1, await rewriting(client)]).toEqual([
      ["R3", "E2", "R1"],
      false,
      true,
      true,
    ]);
  });

  it("takes a rewrite-only step's redo back when the jump fails after it", async () => {
    const client = await opened();
    // A page edit, so the jump redraws and its reopen can fail.
    const page = client.document?.pages[0]?.id as string;
    await client.applyEdit(SANITISE, { label: "R1" });
    await client.applyEdit([{ op: "rotatePage", args: { page, rotate: 90 } } as Op], { label: "E2" });
    await client.goToStep(0);
    await hook(client, "__failNextReopen");
    await rejection(client.goToStep(2));
    expect([(await client.editHistory()).position, await rewriting(client)]).toEqual([0, false]);
  });

  it("keeps the rewrite of a step the depth limit dropped when a later rewrite-only step is undone", async () => {
    const client = await opened();
    await client.applyEdit(SANITISE, { label: "R1" });
    // 500 more steps push R1 off the bottom of the history: it can't be undone any more.
    for (let i = 0; i < 500; i++) await client.applyEdit([title(`T${i}`)], { label: `E${i}` });
    await client.applyEdit(SANITISE, { label: "R2" });
    await client.undoEdit();
    const history = await client.editHistory();
    expect([history.steps.some((s) => s.label === "R1"), history.dropped, await rewriting(client)]).toEqual([
      false,
      2,
      true,
    ]);
  }, 120_000);

  it("leaves nothing unsaved after a save, which rewrites the file and empties the history", async () => {
    const client = await opened();
    await client.applyEdit(SANITISE, { label: "R1" });
    const copy = await client.copyEdits({});
    const saved = await client.adoptEdits(copy.token);
    // A new rewrite-only step after it is the only one asking: its undo drops the rewrite.
    await client.applyEdit(SANITISE, { label: "R2" });
    await client.undoEdit();
    expect([copy.report.historyCleared, saved.steps.length, saved.unsaved, await rewriting(client)]).toEqual([
      true,
      0,
      0,
      false,
    ]);
  });

  it("makes the steps again in a restarted worker, the rewrite dropped for those undone", async () => {
    const client = await opened();
    await client.applyEdit(SANITISE, { label: "R1" });
    await client.applyEdit([title("Second")], { label: "E2" });
    await client.applyEdit(SANITISE, { label: "R3" });
    await client.goToStep(1);
    const restarted = next(client, "restarted");
    void hook(client, "__crash").catch(() => undefined);
    expect(await restarted).toMatchObject({ reopened: true, edits: "restored" });
    const history = await client.editHistory();
    const atR1 = await rewriting(client);
    await client.undoEdit();
    expect([history.steps.map((s) => s.label), history.position, atR1, await rewriting(client)]).toEqual([
      ["R1", "E2", "R3"],
      1,
      true,
      false,
    ]);
  });

  it("follows the rewrite into the copy that lays out text, undone and done", async () => {
    const client = await opened();
    await client.applyEdit(SANITISE, { label: "R1" });
    await client.undoEdit();
    // The copy makes the log again: the sanitise, then the dropped rewrite.
    await client.editInTextCopy();
    const inCopy = await rewriting(client);
    await client.redoEdit();
    expect([inCopy, await rewriting(client)]).toEqual([false, true]);
  });
});
