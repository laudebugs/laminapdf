import type { Viewer } from "@laminapdf/viewer";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { HANDLES, type Matrix } from "../../src/geometry.ts";
import { ContentLayer, type EditorView, type LayerHost, type LayerView } from "../../src/layer.ts";

// Edit mode's overlay in a real browser: what a drag writes to the DOM, a frame at a time, and the
// box being typed into kept across an edit of its page.

const LETTER = { width: 612, height: 792 };
const PAGES = [0, 1, 2];

/** Resolves after the next animation frame has run: after the layer's, which was asked for first. */
const frame = () => new Promise<void>((resolve) => requestAnimationFrame(() => resolve()));

let host: HTMLElement;
let pageElements: HTMLElement[];
let layer: ContentLayer;
/** The view's turn, as the stub viewer gives it. */
let rotation = 0;

/** A layer over three Letter pages at 100 %, as the viewer mounts it. */
beforeEach(() => {
  host = document.createElement("div");
  document.body.append(host);
  pageElements = PAGES.map(() => {
    const page = document.createElement("div");
    page.style.cssText = `position:relative;width:${LETTER.width}px;height:${LETTER.height}px`;
    host.append(page);
    return page;
  });
  const viewer = {
    getState: () => ({ rotation }),
    addLayer: (added: ContentLayer) => {
      for (const page of PAGES) {
        const element = pageElements[page] as HTMLElement;
        added.onMount(page, element);
        added.onZoom(page, element, LETTER);
      }
      return () => undefined;
    },
  };
  const layerHost: LayerHost = {
    pageSize: () => LETTER,
    onHandle: () => undefined,
    onPoint: () => undefined,
    onType: () => undefined,
    onTypeResume: () => undefined,
    onTypeEnd: () => undefined,
    onRunType: () => undefined,
    onRunKey: () => undefined,
    onRunBlur: () => undefined,
  };
  // A stub of the two members the layer reads.
  layer = new ContentLayer(viewer as unknown as Viewer, layerHost);
  layer.attach();
});

afterEach(() => {
  rotation = 0;
  layer.detach();
  host.remove();
});

/** An object's frame 100 points square at (`x`, 100). */
const frameAt = (x: number): Matrix => [100, 0, 0, 100, x, 100];

/** What a drag of the object on page 1 shows at its `step`th move: the frame, a snap guide, and Edit text's outlines. */
function dragView(step: number, outlines: readonly (readonly [number, number, number, number])[]): LayerView {
  return {
    selection: { page: 1, frame: frameAt(100 + step), handles: HANDLES, turn: true, locked: false },
    guides: { page: 1, guides: [{ axis: "x", at: 100 + step, kind: "object" }] },
    text: { outlines: new Map([[1, outlines]]), picked: [] },
  };
}

/** Collects every DOM change under the host from now on, until `stop`. */
function watch(): { readonly records: MutationRecord[]; stop(): void } {
  const records: MutationRecord[] = [];
  const observer = new MutationObserver((delivered) => records.push(...delivered));
  observer.observe(host, { subtree: true, childList: true, attributes: true, characterData: true });
  return {
    records,
    stop: () => {
      records.push(...observer.takeRecords());
      observer.disconnect();
    },
  };
}

const OUTLINES = [[72, 72, 300, 90] as const];

/** Draws the drag's start, then shows its 200 next moves within one frame; the DOM changes after the start, by the frame's end. */
async function dragWithinAFrame(): Promise<MutationRecord[]> {
  layer.show(dragView(0, OUTLINES));
  await frame();
  const changes = watch();
  for (let step = 1; step <= 200; step++) layer.show(dragView(step, OUTLINES));
  await frame();
  changes.stop();
  return changes.records;
}

describe("ContentLayer during a drag", () => {
  it("writes nothing until the frame", async () => {
    layer.show(dragView(0, OUTLINES));
    await frame();
    const changes = watch();

    for (let step = 1; step <= 200; step++) layer.show(dragView(step, OUTLINES));
    await Promise.resolve();
    changes.stop();
    expect(changes.records).toEqual([]);
  });

  it("writes each attribute of each node once a frame, however many moves the frame brings", async () => {
    const records = await dragWithinAFrame();

    expect(records.length).toBeGreaterThan(0);
    // Each attribute of each node written at most once: the frame drew only the last move.
    const written = new Map<Node, string[]>();
    for (const record of records) {
      written.set(record.target, [...(written.get(record.target) ?? []), `${record.type} ${record.attributeName}`]);
    }
    const twice = [...written.values()].filter((writes) => new Set(writes).size !== writes.length);
    expect(twice).toEqual([]);
  });

  it("leaves alone a part whose view is the same: Edit text's outlines", async () => {
    const records = await dragWithinAFrame();

    const outlinePath = pageElements[1]?.querySelector(".lamina-content-run-outline");
    expect(outlinePath).not.toBeNull();
    expect(records.filter((r) => r.target === outlinePath)).toEqual([]);
  });

  it("touches no node of a page it isn't on", async () => {
    const records = await dragWithinAFrame();
    expect(records.length).toBeGreaterThan(0);

    const onPage1 = (node: Node) => pageElements[1]?.contains(node) === true;
    expect(records.filter((r) => !onPage1(r.target))).toEqual([]);
  });

  it("keeps its nodes from move to move", async () => {
    layer.show(dragView(0, []));
    await frame();
    const shown = pageElements[1]?.querySelector(".lamina-content-frame");
    layer.show(dragView(5, []));
    await frame();
    expect(pageElements[1]?.querySelector(".lamina-content-frame")).toBe(shown);
  });

  it("takes off the marks once the view no longer shows them", async () => {
    layer.show(dragView(0, []));
    await frame();

    layer.show({});
    await frame();
    expect(host.querySelectorAll(".lamina-content-frame, .lamina-content-guide")).toHaveLength(0);
    expect(host.querySelectorAll(".lamina-content-guide-label")).toHaveLength(0);
    expect([...host.querySelectorAll<HTMLElement>(".lamina-content-handle")].every((h) => h.hidden)).toBe(true);
  });
});

describe("ContentLayer when the view turns", () => {
  it("draws again what the same view shows, though no page changed size", async () => {
    const view = dragView(0, OUTLINES);
    layer.show(view);
    await frame();
    const path = pageElements[1]?.querySelector(".lamina-content-run-outline");
    const before = path?.getAttribute("d");

    rotation = 180;
    layer.show(view);
    await frame();
    expect(path?.getAttribute("d")).not.toBe(before);
  });
});

/** The box text is typed into on page 0, in Helvetica at `size` points. */
function typingView(rect: EditorView["rect"], size: number): LayerView {
  return {
    editor: {
      page: 0,
      rect,
      text: "",
      label: "Text box",
      style: { family: "Helvetica", size, color: "#000", bold: false, italic: false, align: "left" },
    },
  };
}

describe("ContentLayer's box being typed into", () => {
  it("is measured as the view stands, not as the last frame drew it", async () => {
    const rect = [72, 72, 300, 90] as const;
    layer.show(typingView(rect, 12));
    const box = pageElements[0]?.querySelector("textarea") as HTMLTextAreaElement;
    box.value = "Several words, enough of them to wrap onto more than one line of the box";
    box.dispatchEvent(new Event("input"));
    const small = layer.typedHeight(0);

    // The same box, its text four times the size: drawn in the next frame, unless measuring draws it.
    layer.show(typingView(rect, 48));
    expect(layer.typedHeight(0)).toBeGreaterThan(small * 2);
  });

  it("shows the next line's text at once when typing moves to another line of the page", () => {
    const line = (box: readonly [number, number, number, number], text: string, version: number): LayerView => ({
      text: {
        outlines: new Map(),
        picked: [],
        editor: {
          page: 0,
          box,
          text,
          version,
          label: "Line",
          family: "Helvetica",
          size: 12,
          bold: false,
          italic: false,
        },
      },
    });
    layer.show(line([72, 72, 300, 86], "First line", 1));
    const input = pageElements[0]?.querySelector<HTMLInputElement>(".lamina-content-run-editor");
    expect(input?.value).toBe("First line");

    layer.show(line([72, 90, 300, 104], "Second line", 2));
    expect(input?.value).toBe("Second line");
  });

  it("keeps its focus, caret and text across an edit of its page", async () => {
    layer.show(typingView([72, 72, 300, 90], 12));
    layer.focusEditor();
    const box = pageElements[0]?.querySelector("textarea") as HTMLTextAreaElement;
    box.value = "Typed so far";
    box.setSelectionRange(5, 5);

    layer.onInvalidate(0, pageElements[0] as HTMLElement, { width: LETTER.width, height: LETTER.height });
    await frame();

    expect(pageElements[0]?.querySelector("textarea")).toBe(box);
    expect(document.activeElement).toBe(box);
    expect(box.value).toBe("Typed so far");
    expect(box.selectionStart).toBe(5);
  });
});
