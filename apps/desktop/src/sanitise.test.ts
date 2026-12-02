// The desktop's Sanitise flow over a stand-in engine: each call acts on the document that shows,
// so a flow refuses while another tab shows, and a toast's Undo takes back its own step only.

import { describe, expect, it, vi } from "vitest";
import { flowFor, type SanitiseEngine } from "./sanitise.tsx";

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

/** A stand-in engine showing document `shown.doc`, whose edit session records each apply as a step. */
function engine() {
  const shown = { doc: 1 };
  const steps: { id: number }[] = [];
  const history = { position: 0 };
  const calls: string[] = [];
  /** Lets a test hold an apply until it says. */
  let hold: Promise<void> = Promise.resolve();
  const fake = {
    client: {
      get current() {
        return { doc: shown.doc } as never;
      },
      previewSanitise: () => {
        calls.push(`preview ${shown.doc}`);
        return Promise.resolve(REPORT as never);
      },
      wouldViolate: () => {
        calls.push(`signatures ${shown.doc}`);
        return Promise.resolve([]);
      },
    },
    viewer: {
      edits: {
        getState: () => ({ history: { steps: [...steps], position: history.position } }) as never,
        apply: async () => {
          calls.push(`apply ${shown.doc}`);
          await hold;
          steps.length = history.position;
          steps.push({ id: steps.length + 1 });
          history.position = steps.length;
          return { history: { steps: [...steps], position: history.position }, sanitised: REPORT } as never;
        },
        undo: () => {
          calls.push(`undo ${steps[history.position - 1]?.id}`);
          history.position -= 1;
          return Promise.resolve() as never;
        },
      },
    },
  } satisfies SanitiseEngine;
  return {
    fake,
    shown,
    calls,
    holdApplies: () => {
      let release: () => void = () => undefined;
      hold = new Promise<void>((resolve) => {
        release = resolve;
      });
      return () => release();
    },
  };
}

/** A toast queue that keeps each toast's Undo. */
function toastQueue() {
  const undos: (() => void)[] = [];
  return {
    undos,
    add: (toast: { action?: { onPress: () => void } }) => {
      if (toast.action !== undefined) undos.push(toast.action.onPress);
      return "toast";
    },
  };
}

/** Opens the dialog, waits for the ticks' preview, and removes what is ticked. */
async function sanitise(flow: ReturnType<typeof flowFor>["flow"]): Promise<void> {
  await flow.open();
  await vi.waitFor(() => expect(flow.getState().chosen).toBeDefined());
  await flow.remove();
}

describe("the desktop's Sanitise flow", () => {
  it("undoes, from each toast, only the sanitise that made it", async () => {
    const { fake, calls } = engine();
    const toasts = toastQueue();
    const { flow } = flowFor(fake, 1, toasts as never);
    await sanitise(flow);
    await sanitise(flow);
    calls.length = 0;
    // Toast A's Undo: step 1 isn't the newest done (B's step 2 is), so nothing is undone.
    toasts.undos[0]?.();
    const afterA = [...calls];
    // Toast B's Undo takes back step 2.
    toasts.undos[1]?.();
    expect([afterA, calls]).toEqual([[], ["undo 2"]]);
  });

  it("refuses to look through or remove while another document shows, in words", async () => {
    const { fake, shown, calls } = engine();
    const { flow } = flowFor(fake, 1, toastQueue() as never);
    shown.doc = 2;
    await flow.open();
    const { dialog } = flow.getState();
    expect([dialog.phase === "failed" && dialog.reason, calls]).toEqual([
      "another file is showing; show this one and try again.",
      [],
    ]);
  });

  it("removes nothing when another tab shows by the time Remove is pressed", async () => {
    const { fake, shown, calls } = engine();
    const { flow } = flowFor(fake, 1, toastQueue() as never);
    await flow.open();
    await vi.waitFor(() => expect(flow.getState().chosen).toBeDefined());
    shown.doc = 2;
    await flow.remove();
    expect([flow.getState().error, calls.filter((c) => c.startsWith("apply"))]).toEqual([
      "another file is showing; show this one and try again.",
      [],
    ]);
  });

  it("doesn't scan another document after a removal its tab left during", async () => {
    const { fake, shown, calls, holdApplies } = engine();
    const { flow } = flowFor(fake, 1, toastQueue() as never);
    await flow.open();
    await vi.waitFor(() => expect(flow.getState().chosen).toBeDefined());
    const release = holdApplies();
    const removing = flow.remove();
    shown.doc = 2;
    release();
    await removing;
    // The removal went to document 1, which showed when it was asked; the scan after is refused.
    expect([calls.filter((c) => !c.startsWith("preview 1")), flow.getState().report?.left]).toEqual([
      ["signatures 1", "apply 1"],
      undefined,
    ]);
  });
});
