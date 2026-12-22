import type { AddedObject, Op, PageObject } from "@laminapdf/sdk";
import type { EditHistory, EditStep } from "@laminapdf/viewer";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import type { ContentRead } from "../src/host.ts";

// What Edit mode reads again after a step: the pages the step touched, once, and of those
// only the ones in view; the rest are marked old, or forgotten when far from view.

const PAGES = 60;

/** Just enough of an element for the content layer to build its overlay. */
class FakeElement {
  readonly dataset: Record<string, string> = {};
  readonly style: Record<string, string> = {};
  className = "";
  hidden = false;
  setAttribute(): void {}
  append(): void {}
  remove(): void {}
  replaceChildren(): void {}
  focus(): void {}
  getContext(): null {
    return null;
  }
  getBoundingClientRect() {
    return { left: 0, top: 0, width: 612, height: 792, right: 612, bottom: 792 };
  }
  addEventListener(): void {}
  removeEventListener(): void {}
}

/** A picture called `id` that covers the whole page, so any press on the page lands on it. */
function picture(id: string): AddedObject {
  return {
    id,
    object: { image: { blob: "blob-1" } },
    matrix: [612, 0, 0, 792, 0, 0],
    opacity: 1,
    layer: "above",
  } as unknown as AddedObject;
}

/** An object the file drew around the middle of the page, where `press` lands. */
const FILE_RECTANGLE = {
  object: { ordinal: 0, hash: "v0" },
  kind: "image",
  bounds: [200, 300, 400, 500],
} as unknown as PageObject;

/** The history as the document opens: no steps. */
const EMPTY: EditHistory = { steps: [], position: 0, dropped: 0, unsaved: 0, diverged: false };

async function world() {
  vi.resetModules();
  const { ContentController } = await import("../src/controller.ts");
  /** What each page holds now: picture `a<page>` until a test says otherwise. */
  const objects = new Map<number, AddedObject[]>();
  const objectsOn = (page: number) => objects.get(page) ?? [picture(`a${page}`)];
  /** The pages each engine read was for, in order, and those a person waited on (`urgent`). */
  const reads = { added: [] as number[], drawn: [] as number[], urgent: [] as string[] };
  /** What the file drew on each page: nothing until a test says otherwise. */
  const drawn = new Map<number, PageObject[]>();
  /** A read of what the file drew answers only once this does. */
  const gate: { drawn?: Promise<void> } = {};
  /** The lines of each page's own text: none until a test says otherwise. */
  const lines = new Map<number, unknown[]>();
  const engine = {
    getState: () => ({
      pages: Array.from({ length: PAGES }, (_, page) => ({ id: `p${page}`, width: 612, height: 792 })),
      fileName: "test.pdf",
    }),
    addBlob: async () => "blob-1",
    addedObjects: async (page: number, options?: ContentRead) => {
      reads.added.push(page);
      if (options?.urgent === true) reads.urgent.push(`added ${page}`);
      return objectsOn(page);
    },
    contentObjects: async (page: number, options?: ContentRead) => {
      reads.drawn.push(page);
      if (options?.urgent === true) reads.urgent.push(`drawn ${page}`);
      await gate.drawn;
      return drawn.get(page) ?? [];
    },
    textRuns: async (page: number) => lines.get(page) ?? [],
    editInTextCopy: async () => undefined,
  };
  vi.stubGlobal("document", {
    addEventListener: () => undefined,
    removeEventListener: () => undefined,
    activeElement: null,
    createElement: () => new FakeElement(),
    createElementNS: () => new FakeElement(),
  });

  /** The page under the pointer. */
  let pressed = 0;
  let view = { currentPage: 0, rotation: 0, visibleRange: { first: 0, last: 1 } };
  const viewListeners = new Set<() => void>();
  const reorderListeners = new Set<() => void>();
  let history = EMPTY;
  const editListeners = new Set<() => void>();
  /** The session takes a new history and tells its listeners, before the call that made it resolves. */
  const follow = (next: EditHistory) => {
    history = next;
    for (const listener of [...editListeners]) listener();
  };
  let nextId = 1;
  /** A new step on `pages`, as an edit by any mode makes it: the steps undone go. */
  const step = (pages: readonly number[]) => {
    const made: EditStep = { id: nextId, label: "step", pages, pageIds: pages.map((p) => `p${p}`), at: 0 };
    nextId += 1;
    follow({ ...history, steps: [...history.steps.slice(0, history.position), made], position: history.position + 1 });
  };
  const goTo = async (position: number) => follow({ ...history, position });
  const viewer = {
    element: new FakeElement(),
    addLayer: () => () => undefined,
    subscribe: (listener: () => void) => {
      viewListeners.add(listener);
      return () => viewListeners.delete(listener);
    },
    on: (event: string, listener: () => void) => {
      if (event === "reorder") reorderListeners.add(listener);
      return () => reorderListeners.delete(listener);
    },
    getState: () => view,
    pointAt: (x: number, y: number) => ({ page: pressed, x: x / 612, y: y / 792 }),
    edits: {
      subscribe: (listener: () => void) => {
        editListeners.add(listener);
        return () => editListeners.delete(listener);
      },
      getState: () => ({ history, blocked: undefined, forbidden: [] }),
      apply: async (ops: readonly Op[]) => {
        await Promise.resolve();
        const pages = ops.map((op) => Number((op as unknown as { args: { page: string } }).args.page.slice(1)));
        step(pages);
      },
      undo: async () => goTo(history.position - 1),
      redo: async () => goTo(history.position + 1),
      goTo,
    },
  };
  const tools: { pointerDown?: (event: unknown) => boolean }[] = [];
  const layout = { openInspector: () => undefined, closeInspector: () => undefined, getState: () => ({}) };
  const toasts = { add: () => ({ dismiss: () => undefined }) };
  const registry = {
    register: (tool: (typeof tools)[number]) => {
      tools.push(tool);
      return () => undefined;
    },
    use: () => undefined,
  };
  const controller = new ContentController(
    engine as never,
    viewer as never,
    registry as never,
    layout as never,
    { toasts } as never,
  );
  controller.enter();
  await settled();

  /** Scrolls so `page` is the current page, with the one after it also in view. */
  const scrollTo = async (page: number) => {
    view = { ...view, currentPage: page, visibleRange: { first: page, last: page + 1 } };
    for (const listener of [...viewListeners]) listener();
    await settled();
  };
  /** Presses the middle of `page` with Select. */
  const press = (page: number) => {
    pressed = page;
    return tools[0]?.pointerDown?.({
      button: 0,
      pointerType: "mouse",
      target: null,
      clientX: 306,
      clientY: 396,
      altKey: false,
      shiftKey: false,
    });
  };
  /** Shows `first` to `last` with `current` the current page, as a zoomed-out view does. */
  const show = async ({ current, first, last }: { current: number; first: number; last: number }) => {
    view = { ...view, currentPage: current, visibleRange: { first, last } };
    for (const listener of [...viewListeners]) listener();
    await settled();
  };
  /** The history empties, as when the worker restarts and loses the edits. */
  const empty = () => follow(EMPTY);
  return {
    controller,
    viewer,
    reads,
    objects,
    drawn,
    gate,
    lines,
    step,
    scrollTo,
    show,
    press,
    empty,
    reorderListeners,
  };
}

/** Everything queued has run. */
const settled = () => new Promise((resolve) => setTimeout(resolve, 0));

/** The edit asked for has been made, and the read that follows it is done: two turns of the queue. */
async function editedAndRead() {
  await settled();
  await settled();
}

/** The edits have been quiet long enough for what the file drew to be read again (`READ_AFTER_MS`). */
const afterQuiet = () => new Promise((resolve) => setTimeout(resolve, 900));

vi.setConfig({ testTimeout: 30_000 });
beforeAll(async () => {
  await import("../src/controller.ts");
}, 60_000);

beforeEach(() => {
  vi.stubGlobal("requestAnimationFrame", (run: () => void) => setTimeout(run, 0));
  vi.stubGlobal("cancelAnimationFrame", (frame: ReturnType<typeof setTimeout>) => clearTimeout(frame));
});

afterEach(() => {
  vi.restoreAllMocks();
});

describe("an edit made in Edit mode", () => {
  it("reads its page's added objects once, whatever the pages read before it", async () => {
    const { controller, reads, scrollTo } = await world();
    for (let page = 0; page <= 50; page += 1) await scrollTo(page);
    await scrollTo(0);
    // The delayed read the scroll asked for is done before the edit.
    await afterQuiet();
    controller.select(0, "a0");
    reads.added.length = 0;
    reads.drawn.length = 0;

    controller.deleteSelection();
    await editedAndRead();

    expect(reads.added).toEqual([0]);
    // What the file drew is read again once the edits stop, on the touched page only.
    await afterQuiet();
    expect(reads.drawn).toEqual([0]);
  });
});

describe("a step Edit mode didn't make", () => {
  it("reads only the pages of every step an undo, a redo or a move crosses", async () => {
    const { controller, viewer, reads, objects, step, scrollTo } = await world();
    await scrollTo(0);
    step([0]);
    step([1]);
    await settled();
    reads.added.length = 0;

    objects.set(0, [picture("undone0")]);
    objects.set(1, [picture("undone1")]);
    await viewer.edits.goTo(0);
    await settled();
    expect(reads.added.sort()).toEqual([0, 1]);
    expect(controller.itemsOn(0).map((item) => item.id)).toEqual(["undone0"]);
    expect(controller.itemsOn(1).map((item) => item.id)).toEqual(["undone1"]);

    reads.added.length = 0;
    objects.set(0, [picture("redone0")]);
    await viewer.edits.redo();
    await settled();
    expect(reads.added).toEqual([0]);
    expect(controller.itemsOn(0).map((item) => item.id)).toEqual(["redone0"]);
    expect(controller.itemsOn(1).map((item) => item.id)).toEqual(["undone1"]);
  });

  it("keeps the selection on a page it didn't touch", async () => {
    const { controller, reads, step, scrollTo } = await world();
    await scrollTo(0);
    controller.select(1, "a1");
    reads.added.length = 0;

    step([0]);
    await settled();

    expect(reads.added).toEqual([0]);
    expect(controller.getState().selected?.id).toBe("a1");
  });

  it("reads every page read before when it moved pages", async () => {
    const { reads, step, scrollTo, reorderListeners } = await world();
    await scrollTo(0);
    reads.added.length = 0;

    for (const listener of reorderListeners) listener();
    step([0]);
    await settled();

    // Pages 0 and 1 were read as the pages around the current one.
    expect(reads.added.sort()).toEqual([0, 1]);
  });

  it("reads every page read before when it was made while Edit mode was off", async () => {
    const { controller, reads, objects, step, scrollTo } = await world();
    await scrollTo(0);
    controller.leave();
    reads.added.length = 0;

    // Another mode moved pages: Edit mode heard no reorder, and the step names page 3 only.
    objects.set(1, [picture("moved1")]);
    step([3]);
    controller.enter();
    await settled();

    expect(reads.added.sort()).toEqual([0, 1]);
    expect(controller.itemsOn(1).map((item) => item.id)).toEqual(["moved1"]);
  });

  it("reads every page read before when the history empties", async () => {
    const { controller, reads, objects, step, scrollTo, empty } = await world();
    await scrollTo(0);
    step([0]);
    await settled();
    reads.added.length = 0;

    objects.set(1, [picture("lost1")]);
    empty();
    await settled();

    expect(reads.added.sort()).toEqual([0, 1]);
    expect(controller.itemsOn(1).map((item) => item.id)).toEqual(["lost1"]);
  });
});

describe("a page a step changed out of view", () => {
  it("is marked old, not read, and a press on it reads it before it picks", async () => {
    const { controller, reads, objects, step, scrollTo, press } = await world();
    await scrollTo(5);
    await scrollTo(0);
    reads.added.length = 0;

    objects.set(5, [picture("new5")]);
    step([5]);
    await settled();
    expect(reads.added).toEqual([]);
    expect(controller.itemsOn(5).map((item) => item.id)).toEqual(["a5"]);

    press(5);
    await editedAndRead();
    expect(reads.added).toEqual([5]);
    expect(controller.getState().selected?.id).toBe("new5");
  });

  it("is forgotten when far from view, and read again when it comes into view", async () => {
    const { controller, reads, step, scrollTo } = await world();
    await scrollTo(30);
    await scrollTo(0);
    reads.added.length = 0;

    step([30]);
    await settled();
    expect(reads.added).toEqual([]);
    expect(controller.itemsOn(30)).toEqual([]);

    await scrollTo(30);
    expect(reads.added).toContain(30);
    expect(controller.itemsOn(30).map((item) => item.id)).toEqual(["a30"]);
  });

  it("is read when a zoomed-out view shows it, away from the current page", async () => {
    const { controller, reads, objects, step, scrollTo, show } = await world();
    await scrollTo(5);
    await scrollTo(0);
    objects.set(5, [picture("new5")]);
    step([5]);
    await settled();
    reads.added.length = 0;

    await show({ current: 0, first: 0, last: 6 });

    expect(reads.added).toContain(5);
    expect(controller.itemsOn(5).map((item) => item.id)).toEqual(["new5"]);
  });
});

describe("a press with Select on a page not read yet", () => {
  it("reads the page once, urgently, and selects the object added under the press", async () => {
    const { controller, reads, scrollTo, press } = await world();
    await scrollTo(0);
    reads.added.length = 0;
    reads.urgent.length = 0;

    press(20);
    await settled();

    expect(reads.added).toEqual([20]);
    expect(reads.urgent).toEqual(["added 20"]);
    expect(controller.getState().selected?.id).toBe("a20");
  });

  it("reads what the file drew there urgently too, when no added object is under the press", async () => {
    const { controller, reads, objects, drawn, scrollTo, press } = await world();
    await scrollTo(0);
    objects.set(20, []);
    drawn.set(20, [FILE_RECTANGLE]);
    reads.urgent.length = 0;

    press(20);
    await settled();
    await settled();

    expect(reads.urgent).toEqual(["added 20", "drawn 20"]);
    expect(reads.drawn.filter((page) => page === 20)).toEqual([20]);
    expect(controller.getState().selected).toBeUndefined();
  });
});

describe("a page scrolled far away", () => {
  it("is forgotten though no step touched it", async () => {
    const { controller, scrollTo } = await world();
    await scrollTo(20);
    expect(controller.itemsOn(20).map((item) => item.id)).toEqual(["a20"]);

    await scrollTo(0);

    expect(controller.itemsOn(20)).toEqual([]);
  });
});

describe("a press on a page still being read", () => {
  it("doesn't take the line a double-click picked there once the read answers", async () => {
    const { controller, objects, drawn, gate, lines, press } = await world();
    objects.set(5, []);
    drawn.set(5, [FILE_RECTANGLE]);
    lines.set(5, [
      {
        run: { object: { ordinal: 0, hash: "v0" }, start: 0, end: 4 },
        text: "line",
        bounds: [200, 300, 400, 500],
        fontName: "Helvetica",
        fontSize: 12,
        line: 0,
      },
    ]);
    let answer = () => {};
    gate.drawn = new Promise<void>((resolve) => {
      answer = resolve;
    });

    press(5);
    expect(await controller.text.doubleClick(5, { x: 306, y: 396 })).toBe(true);
    answer();
    await settled();

    expect(controller.getState()).toMatchObject({ textTyping: { text: "line" }, picked: undefined });
  });

  it("selects nothing once the person has chosen a tool since", async () => {
    const { controller, objects, drawn, gate, press } = await world();
    objects.set(5, []);
    drawn.set(5, [FILE_RECTANGLE]);
    let answer = () => {};
    gate.drawn = new Promise<void>((resolve) => {
      answer = resolve;
    });

    press(5);
    controller.useTool("edit-text");
    answer();
    await settled();

    expect(controller.getState()).toMatchObject({ tool: "edit-text", picked: undefined });
  });
});
