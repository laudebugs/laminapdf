// Edit mode's reads of a page: they wait for the visible tiles unless a person waits on
// them, and repeats of one read between document calls share a key, so the worker runs them once.
import { describe, expect, it } from "vitest";
import { type PageRead, type PageReadMethod, PRIORITY, pageReadKey, pageReadPriority } from "../src/protocol.js";

const METHODS: readonly PageReadMethod[] = ["addedObjects", "contentObjects", "textRuns", "pathDetails"];

function read(method: PageReadMethod, fields: Partial<PageRead> = {}): PageRead {
  return { method, document: 1, page: 2, documentCalls: 0, ...fields };
}

describe("pageReadPriority", () => {
  it("queues a read after the visible tiles and before the ones off screen", () => {
    expect(pageReadPriority({})).toBeLessThan(PRIORITY.visible);
    expect(pageReadPriority({})).toBeGreaterThan(PRIORITY.prefetch);
  });

  it("runs an urgent read before the tiles, with the document calls", () => {
    expect(pageReadPriority({ urgent: true })).toBe(PRIORITY.document);
  });
});

describe("pageReadKey", () => {
  it.each(METHODS)("gives %s of one page a new key after a document call", (method) => {
    expect(pageReadKey(read(method))).toBe(pageReadKey(read(method)));
    expect(pageReadKey(read(method, { documentCalls: 1 }))).not.toBe(pageReadKey(read(method)));
  });

  it("keys each read by its method, document, page and path", () => {
    const object = { ordinal: 3, hash: "00000000000000a7" };
    const keys = [
      read("contentObjects"),
      read("textRuns"),
      read("contentObjects", { page: 3 }),
      read("contentObjects", { document: 2 }),
      read("pathDetails", { object }),
      read("pathDetails", { object: { ...object, ordinal: 4 } }),
    ].map(pageReadKey);
    expect(new Set(keys).size).toBe(keys.length);
  });
});
