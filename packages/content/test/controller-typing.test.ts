import { readFileSync } from "node:fs";
import type { AddedObject, Op } from "@laminapdf/sdk";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";

// Typing into an added text box when a font it needs can't be fetched, or the op is refused: the
// text stays (issue #974). `∑` isn't in Helvetica, so saving it fetches a bundled font.

/** Whether the app's font fetches answer. */
let online = true;
/** Fetches held until released, while a test holds them. */
let held: (() => void)[] | undefined;

const BOX: [number, number, number, number] = [72, 72, 300, 90];

/** Just enough of an element for the content layer to build its overlay and its typing box. */
class FakeElement {
  readonly dataset: Record<string, string> = {};
  readonly style: Record<string, unknown> = {
    setProperty(this: Record<string, string>, name: string, value: string) {
      this[name] = value;
    },
  };
  readonly children: FakeElement[] = [];
  readonly listeners = new Map<string, (event: unknown) => void>();
  className = "";
  value = "";
  hidden = false;
  selectionStart = 0;
  selectionEnd = 0;
  scrollHeight = 0;
  clientWidth = 612;
  readonly tag: string;
  constructor(tag: string) {
    this.tag = tag;
  }
  get localName(): string {
    return this.tag;
  }
  setAttribute(): void {}
  append(...nodes: FakeElement[]): void {
    this.children.push(...nodes);
  }
  remove(): void {}
  replaceChildren(): void {}
  /** A line of the page's own text is selected when it opens. */
  select(): void {}

  focus(): void {
    const page = document as unknown as { activeElement: unknown };
    if (page.activeElement === this || this.hidden) return;
    page.activeElement = this;
    this.listeners.get("focus")?.({});
  }
  blur(): void {
    const page = document as unknown as { activeElement: unknown };
    if (page.activeElement !== this) return;
    page.activeElement = null;
    this.listeners.get("blur")?.({ relatedTarget: null });
  }
  getContext(): null {
    return null;
  }
  setSelectionRange(from: number, to: number): void {
    this.selectionStart = from;
    this.selectionEnd = to;
  }
  setRangeText(text: string, from: number, to: number): void {
    this.value = this.value.slice(0, from) + text + this.value.slice(to);
    this.setSelectionRange(from + text.length, from + text.length);
  }
  addEventListener(type: string, listener: (event: unknown) => void): void {
    this.listeners.set(type, listener);
  }
  removeEventListener(): void {}
  dispatchEvent(event: Event): void {
    this.listeners.get(event.type)?.(event);
  }
}

/** An added text box saying `text` in Helvetica, as the engine reads it back. */
function added(text: string): AddedObject {
  return {
    id: "box",
    object: { text: { runs: [{ text }], fonts: ["helvetica"], size: 12, width: 200, height: 16 } },
    matrix: [1, 0, 0, 1, 72, 700],
    opacity: 1,
    layer: "above",
  } as unknown as AddedObject;
}

async function world(objects: AddedObject[] = [], platform?: unknown) {
  // A fresh module each time: the session's registry keeps every font it has fetched.
  vi.resetModules();
  const { ContentController } = await import("../src/controller.ts");
  const ops: Op[] = [];
  const said: string[] = [];
  const refusal: { error?: Error; after?: Promise<void> } = {};
  const engine = {
    getState: () => ({ pages: [{ id: "p1", width: 612, height: 792 }] }),
    addBlob: async () => "blob-1",
    addedObjects: async () => objects,
    contentObjects: async () => [],
    pathDetails: async () => {
      throw new Error("no path details here");
    },
    textRuns: async () => [
      {
        run: { object: { ordinal: 0, hash: "v0" }, start: 0, end: 4 },
        text: "line",
        bounds: [72, 100, 200, 112],
        fontName: "Helvetica",
        fontSize: 12,
        line: 0,
      },
    ],
    planEditText: async () => {
      throw Object.assign(new Error("the font has no glyph for U+2211"), { code: "missing-glyph" });
    },
    editInTextCopy: async () => undefined,
  };
  const made: FakeElement[] = [];
  vi.stubGlobal("document", {
    addEventListener: () => undefined,
    removeEventListener: () => undefined,
    activeElement: null,
    createElement: (tag: string) => {
      const node = new FakeElement(tag);
      made.push(node);
      return node;
    },
    createElementNS: (_: string, tag: string) => new FakeElement(tag),
  });
  const viewer = {
    element: new FakeElement("div"),
    addLayer: (layer: { onMount: (page: number, element: unknown) => void }) => {
      layer.onMount(0, new FakeElement("div"));
      return () => undefined;
    },
    subscribe: () => () => undefined,
    on: () => () => undefined,
    getState: () => ({ currentPage: 0, rotation: 0, visibleRange: { first: 0, last: 0 } }),
    edits: {
      subscribe: () => () => undefined,
      getState: () => ({ history: { steps: [], position: 0 }, blocked: undefined, forbidden: [] }),
      apply: async (step: Op[]) => {
        await refusal.after;
        if (refusal.error !== undefined) throw refusal.error;
        ops.push(...step);
      },
      undo: async () => undefined,
      redo: async () => undefined,
    },
  };
  let inspector: unknown;
  const layout = {
    openInspector: (what: unknown) => {
      inspector = what;
    },
    closeInspector: () => {
      inspector = undefined;
    },
    getState: () => ({ inspector }),
  };
  const tools = { register: () => () => undefined, use: () => undefined };
  const toasts = {
    add: ({ message }: { message: string }) => {
      said.push(message);
      return { dismiss: () => undefined };
    },
  };
  const controller = new ContentController(
    engine as never,
    viewer as never,
    tools as never,
    layout as never,
    {
      toasts,
      ...(platform === undefined ? {} : { platform }),
    } as never,
  );
  controller.enter();
  /** Types `text` into the open box, as the keyboard does. */
  const type = (text: string) => {
    const box = made.find((node) => node.tag === "textarea") as FakeElement;
    box.value = text;
    box.dispatchEvent(new Event("input"));
  };
  const box = () => made.find((node) => node.tag === "textarea") as FakeElement;
  return { controller, ops, said, refusal, type, box };
}

/** Everything queued has run. */
const settled = () => new Promise((resolve) => setTimeout(resolve, 0));

// The controller's first import transforms hundreds of modules, which took more than a test's five
// seconds on Windows in CI; each test's fresh copy then evaluates them again.
vi.setConfig({ testTimeout: 30_000 });
beforeAll(async () => {
  await import("../src/controller.ts");
}, 60_000);

beforeEach(() => {
  online = true;
  held = undefined;
  // The failures under test are logged.
  vi.spyOn(console, "error").mockImplementation(() => undefined);
  vi.stubGlobal("requestAnimationFrame", (run: () => void) => setTimeout(run, 0));
  vi.stubGlobal("cancelAnimationFrame", (frame: ReturnType<typeof setTimeout>) => clearTimeout(frame));
  vi.stubGlobal("fetch", async () => {
    if (held !== undefined) await new Promise<void>((release) => held?.push(release));
    if (!online) throw new TypeError("Failed to fetch");
    return new Response(new Uint8Array([0, 1, 0, 0]));
  });
});

// The stubbed globals stay: a test's controller can still draw after the test has ended, and each
// test stubs them again. The file's own environment is discarded with them.
afterEach(() => {
  vi.restoreAllMocks();
});

describe("added text when a font can't be fetched", () => {
  it("keeps a new box open with its text, says why, and saves it once the font arrives", async () => {
    const { controller, ops, said, type } = await world();
    online = false;
    controller.openText(0, BOX);
    await settled();
    type("sum ∑");
    controller.done();
    await settled();

    expect(controller.getState().typing?.text).toBe("sum ∑");
    expect(said.at(-1)).toContain("Couldn’t load a font");
    expect(ops).toHaveLength(0);

    online = true;
    controller.done();
    await settled();
    expect(controller.getState().typing).toBeUndefined();
    expect(ops.map((op) => op.op)).toEqual(["addText"]);
  });

  it("doesn't let another box take the place of one it can't save", async () => {
    const { controller, type } = await world([added("old")]);
    await settled();
    online = false;
    controller.openText(0, BOX);
    await settled();
    type("∑ kept");
    controller.openText(0, [72, 200, 300, 220]);
    await settled();
    expect(controller.getState().typing?.text).toBe("∑ kept");

    controller.select(0, "box");
    controller.editSelectedText();
    await settled();
    expect(controller.getState().typing?.text).toBe("∑ kept");
  });

  it("opens the next box once a slow download has saved the one before", async () => {
    const { controller, ops, type } = await world();
    held = [];
    controller.openText(0, BOX);
    await settled();
    type("∑ first");
    controller.openText(0, [72, 200, 300, 220]);
    await settled();
    expect(controller.getState().typing?.text).toBe("∑ first");
    for (const release of held) release();
    await settled();
    expect(ops).toHaveLength(1);
    expect(controller.getState().typing?.text).toBe("");
  });

  it("gives the next box its own text when the one before still had the focus", async () => {
    const { controller, ops, type, box } = await world();
    held = [];
    controller.openText(0, BOX);
    await settled();
    type("∑ first");
    controller.openText(0, [72, 200, 300, 220]);
    await settled();
    for (const release of held) release();
    await settled();
    expect(box().value).toBe("");
    controller.done();
    await settled();
    expect(ops).toHaveLength(1);
  });

  it("keeps the box open when the person goes back into it before the font arrives", async () => {
    const { controller, ops, type, box } = await world();
    held = [];
    controller.openText(0, BOX);
    await settled();
    type("∑ again");
    box().blur();
    await settled();
    box().focus();
    for (const release of held) release();
    await settled();
    expect(controller.getState().typing?.text).toBe("∑ again");
    expect(ops).toHaveLength(0);
  });

  it("drops a box asked for during a download once another tool is chosen", async () => {
    const { controller, ops, type } = await world();
    held = [];
    controller.openText(0, BOX);
    await settled();
    type("∑ first");
    controller.openText(0, [72, 200, 300, 220]);
    controller.useTool("shape", "rect");
    await settled();
    for (const release of held) release();
    await settled();
    expect(ops).toHaveLength(1);
    expect(controller.getState().typing).toBeUndefined();
  });

  it("says nothing of a box that has closed when its fetch fails late", async () => {
    const { controller, said, type } = await world();
    held = [];
    controller.openText(0, BOX);
    await settled();
    type("∑");
    controller.done();
    await settled();
    type("plain");
    controller.done();
    await settled();
    controller.openText(0, [72, 200, 300, 220]);
    online = false;
    for (const release of held) release();
    await settled();
    expect(said).toEqual([]);
  });

  it("keeps the box open when its text changes while the font is on its way", async () => {
    const { controller, ops, type } = await world();
    held = [];
    controller.openText(0, BOX);
    await settled();
    type("∑");
    controller.done();
    await settled();
    type("∑ and more");
    for (const release of held) release();
    await settled();
    expect(controller.getState().typing?.text).toBe("∑ and more");
    expect(ops).toHaveLength(0);
  });

  it("keeps the changed text of an existing box", async () => {
    const { controller, ops, said, type } = await world([added("old")]);
    await settled();
    online = false;
    controller.select(0, "box");
    controller.editSelectedText();
    await settled();
    type("old ∑");
    controller.done();
    await settled();
    expect(controller.getState().typing).toMatchObject({ id: "box", text: "old ∑" });
    expect(said.at(-1)).toContain("Couldn’t load a font");
    expect(ops).toHaveLength(0);
  });

  it("puts a symbol into the selected text and keeps both", async () => {
    const { controller, ops } = await world([added("old")]);
    await settled();
    online = false;
    controller.select(0, "box");
    controller.insertSymbol("∑");
    await settled();
    controller.done();
    await settled();
    expect(controller.getState().typing?.text).toBe("old∑");
    expect(ops).toHaveLength(0);
  });

  it("keeps the text when Edit mode is left, and says it isn't saved", async () => {
    const { controller, said, type } = await world();
    online = false;
    controller.openText(0, BOX);
    await settled();
    type("∑ away");
    controller.leave();
    await settled();
    expect(controller.getState().typing?.text).toBe("∑ away");
    expect(said.at(-1)).toContain("“∑ away”");
  });

  it("says why a font change to the selected text was not made", async () => {
    const { controller, ops, said } = await world([added("old")]);
    await settled();
    online = false;
    controller.select(0, "box");
    await controller.changeText({ fontId: "lamina-sans" });
    expect(said.at(-1)).toContain("nothing changed");
    expect(ops).toHaveLength(0);
  });
});

describe("a line of the page's own text when a font can't be fetched", () => {
  it("is still being typed into after Edit mode is left and entered again", async () => {
    const { controller, said } = await world();
    online = false;
    controller.useTool("edit-text");
    await controller.text.doubleClick(0, { x: 100, y: 106 });
    controller.text.editor.typed("line ∑");
    controller.leave();
    await settled();
    expect(said.at(-1)).toContain("“line ∑”");

    controller.enter();
    expect(controller.getState()).toMatchObject({ tool: "edit-text", textTyping: { text: "line ∑" } });
  });
});

describe("added text the document refuses", () => {
  it("takes the place of an empty box opened while it was being saved, with its text in view", async () => {
    const { controller, refusal, type, box } = await world();
    let refuse: () => void = () => undefined;
    refusal.after = new Promise((resolve) => {
      refuse = resolve;
    });
    refusal.error = Object.assign(new Error("no"), { code: "content-glyph-missing" });
    controller.openText(0, BOX);
    await settled();
    type("refused first");
    controller.openText(0, [72, 200, 300, 220]);
    await settled();
    await settled();
    // The empty box has the focus when the refusal arrives.
    expect((document as unknown as { activeElement: unknown }).activeElement).toBe(box());
    expect(controller.getState().typing?.text).toBe("");
    refuse();
    await settled();
    expect(controller.getState().typing?.text).toBe("refused first");
    expect(box().value).toBe("refused first");
  });

  it("comes back to its box", async () => {
    const { controller, refusal, type } = await world();
    refusal.error = Object.assign(new Error("no"), { code: "content-glyph-missing" });
    controller.openText(0, BOX);
    await settled();
    type("refused");
    controller.done();
    await settled();
    expect(controller.getState().typing?.text).toBe("refused");
  });
});

describe("added text typed into again", () => {
  it("changes an existing box's font when only the font was changed while typing", async () => {
    const { controller, ops } = await world([added("old")]);
    await settled();
    controller.select(0, "box");
    controller.editSelectedText();
    await settled();
    controller.setLook({ fontId: "times" });
    controller.done();
    await settled();
    expect(ops.map((op) => op.op)).toEqual(["updateContentObject"]);
  });
});

describe("text typed into a box that then loses the focus", () => {
  it("keeps what the box holds when the focus moves to the symbol picker, and inserts the symbol after it", async () => {
    const { controller, box } = await world();
    controller.openText(0, BOX);
    await settled();
    box().focus();
    // Keys that reached the box without an input event, as a WebDriver's do on WebKitGTK and WebView2.
    box().value = "Reviewed ";
    box().setSelectionRange(9, 9);
    const inspector = { closest: () => ({}) };
    (document as unknown as { activeElement: unknown }).activeElement = inspector;
    box().listeners.get("blur")?.({ relatedTarget: inspector });
    controller.pickSymbol(true);
    // Anything that draws the layer again meanwhile: here a change of size.
    controller.setLook({ size: 14 });
    controller.insertSymbol("→");
    expect(box().value).toBe("Reviewed →");
  });
});

describe("a font chosen from the computer", () => {
  it("applies only the latest choice when an earlier font's bytes come after it", async () => {
    const noto = new Uint8Array(readFileSync(new URL("../../../fixtures/fonts/NotoSans-Regular.ttf", import.meta.url)));
    let releaseSlow: (() => void) | undefined;
    const faces = [
      { id: 1, family: "Slow Sans", style: "Regular", weight: 400, italic: false, embeddable: true, size: 1 },
      { id: 2, family: "Quick Sans", style: "Regular", weight: 400, italic: false, embeddable: true, size: 1 },
    ];
    const platform = {
      capabilities: { systemFonts: true },
      fonts: {
        computer: "mac",
        list: async () => faces,
        read: (id: number) =>
          id === 1 ? new Promise<Uint8Array>((resolve) => (releaseSlow = () => resolve(noto))) : Promise.resolve(noto),
      },
    };
    const { controller } = await world([], platform);
    controller.computerFonts();
    await settled();
    const applied: string[] = [];
    const slow = controller.chooseFont("computer:1", (id) => applied.push(id));
    await controller.chooseFont("computer:2", (id) => applied.push(id));
    releaseSlow?.();
    await slow;
    expect(applied).toHaveLength(1);
  });
});
