// Edit mode's reads of a page: they wait for the visible tiles unless a person waits on
// them, and repeats of one read between document calls share a key, so the worker runs them once.
import { describe, expect, it } from "vitest";
import { type PageRead, type PageReadMethod, PRIORITY, pageReadQueueing } from "../src/protocol.js";

const METHODS: readonly PageReadMethod[] = ["addedObjects", "contentObjects", "textRuns", "pathDetails"];

function read(method: PageReadMethod, fields: Partial<PageRead> = {}): PageRead {
  return { method, document: 1, page: 2, changes: 0, ...fields };
}

describe("pageReadQueueing", () => {
  it.each(METHODS)("queues %s after the visible tiles and before the ones off screen", (method) => {
    const { priority } = pageReadQueueing(read(method), false);
    expect(priority).toBeLessThan(PRIORITY.visible);
    expect(priority).toBeGreaterThan(PRIORITY.prefetch);
  });

  it.each(METHODS)("runs an urgent %s before the tiles, with the document calls", (method) => {
    expect(pageReadQueueing(read(method), true).priority).toBe(PRIORITY.document);
  });

  it.each(METHODS)("gives %s of one page the same key until a document call", (method) => {
    const first = pageReadQueueing(read(method), false).key;
    expect(pageReadQueueing(read(method), true).key).toBe(first);
    expect(pageReadQueueing(read(method, { changes: 1 }), false).key).not.toBe(first);
  });

  it("keys each read by its method, document, page and path", () => {
    const object = { ordinal: 3, hash: 7 };
    const keys = [
      read("contentObjects"),
      read("textRuns"),
      read("contentObjects", { page: 3 }),
      read("contentObjects", { document: 2 }),
      read("pathDetails", { object }),
      read("pathDetails", { object: { ...object, ordinal: 4 } }),
    ].map((r) => pageReadQueueing(r, false).key);
    expect(new Set(keys).size).toBe(keys.length);
  });
});
