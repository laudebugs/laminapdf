// The reader's Sanitise flow over a stand-in document: a toast's Undo takes back the sanitise that
// made it, never a later one.

import { describe, expect, it, vi } from "vitest";
import { sanitiseFlow } from "./sanitise.tsx";

/** A report of a sanitise that removed one metadata item. */
const REPORT = {
  schema: "laminapdf.sanitise/1",
  categories: ["history", "metadata"],
  kept: [],
  metadata: [{ kind: "info" }],
  annotations: [],
  attachments: [],
  activeContent: [],
  hiddenContent: [],
  hiddenKept: [],
  history: [],
  warnings: [],
};

/** A stand-in viewer whose edit session records each apply as a step, and its engine. */
function document() {
  const steps: { id: number }[] = [];
  const at = { position: 0 };
  const undone: number[] = [];
  const state = () => ({ history: { steps: [...steps], position: at.position } });
  const viewer = {
    edits: {
      getState: state,
      subscribe: () => () => undefined,
      apply: () => {
        steps.length = at.position;
        steps.push({ id: steps.length + 1 });
        at.position = steps.length;
        return Promise.resolve({ ...state(), sanitised: REPORT });
      },
      undo: () => {
        undone.push(steps[at.position - 1]?.id ?? 0);
        at.position -= 1;
        return Promise.resolve();
      },
    },
  };
  const client = { previewSanitise: () => Promise.resolve(REPORT), wouldViolate: () => Promise.resolve([]) };
  return { viewer, engine: { view: () => Promise.resolve({ client }) }, undone };
}

describe("the reader's Sanitise flow", () => {
  it("undoes, from each toast, only the sanitise that made it", async () => {
    const { viewer, engine, undone } = document();
    const undos: (() => void)[] = [];
    const toasts = {
      add: (toast: { action?: { onPress: () => void } }) => {
        if (toast.action !== undefined) undos.push(toast.action.onPress);
        return "toast";
      },
    };
    const flow = sanitiseFlow(engine as never, viewer as never, toasts as never);
    for (let i = 0; i < 2; i++) {
      await flow.open();
      await vi.waitFor(() => expect(flow.getState().chosen).toBeDefined());
      await flow.remove();
    }
    // Toast A's Undo: its step isn't the newest done (B's is), so nothing is undone.
    undos[0]?.();
    const afterA = [...undone];
    undos[1]?.();
    expect([afterA, undone]).toEqual([[], [2]]);
  });
});
