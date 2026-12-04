import type { CommentThread, PageAnnotation } from "@laminapdf/sdk";
import { describe, expect, it } from "vitest";
import { commentCount, pageCommentCount } from "../src/count.ts";

function record(id: string, subtype: string, inReplyTo?: string): PageAnnotation {
  return { id, subtype, ...(inReplyTo === undefined ? {} : { inReplyTo }) } as PageAnnotation;
}

describe("commentCount", () => {
  it("counts a highlight, not a redaction mark or the states accepting it", () => {
    const records = [
      record("a1.0", "Highlight"),
      record("a2.0", "Redact"),
      record("a3.0", "Text", "a2.0"),
      record("a4.0", "Text", "a1.0"),
      record("a5.0", "Popup"),
    ];
    // The highlight and its reply count; the mark and its state don't.
    expect(commentCount(records)).toBe(2);
  });
});

// The toolbar's count leaves hidden comments out (https://github.com/laudebugs/laminapdf/issues/983).
describe("commentCount with hidden comments", () => {
  it("leaves out the annotations it is given as hidden", () => {
    const records = [record("a1.0", "Square"), record("a2.0", "Square"), record("a3.0", "Text", "a2.0")];
    expect(commentCount(records, new Set(["a2.0", "a3.0"]))).toBe(1);
  });
});

/** A thread of `commentThreads` with only what the count reads. */
function thread(id: string, hidden: boolean, ...replies: string[]): CommentThread {
  return {
    comment: { id, subtype: "Square", color: [] },
    page: 0,
    hidden,
    replies: replies.map((reply) => ({ annotation: { id: reply } })),
    states: [],
    group: [],
  } as unknown as CommentThread;
}

/** A client over one page's `records` and the document's `threads`, which notes the pages each read asks for. */
function client(records: PageAnnotation[], threads: () => CommentThread[]) {
  const asked: (readonly number[] | undefined)[] = [];
  return {
    asked,
    pageAnnotations: async () => records,
    commentThreads: async (options: { pages?: readonly number[] } = {}) => {
      asked.push(options.pages);
      return threads();
    },
  };
}

// The toolbar's count of a page (https://github.com/laudebugs/laminapdf/issues/983).
describe("pageCommentCount", () => {
  const { signal } = new AbortController();

  it("reads only the page's threads to leave its hidden comments out", async () => {
    const c = client([record("a1.0", "Square"), record("a2.0", "Square")], () => [
      thread("a1.0", false),
      thread("a2.0", true),
    ]);
    expect([await pageCommentCount(c, 0, signal), c.asked]).toEqual([1, [[0]]]);
  });

  it("reads no threads for a page without comments", async () => {
    const c = client([record("a1.0", "Link")], () => []);
    expect([await pageCommentCount(c, 0, signal), c.asked]).toEqual([0, []]);
  });

  it("leaves out a reply to a hidden comment on another page", async () => {
    const c = client([record("a3.0", "Text", "a2.0")], () => [thread("a2.0", true, "a3.0")]);
    expect([await pageCommentCount(c, 1, signal), c.asked]).toEqual([0, [undefined]]);
  });

  it("counts the page's records when its threads don't read", async () => {
    const c = client([record("a1.0", "Square")], () => {
      throw new Error("unreadable");
    });
    expect(await pageCommentCount(c, 0, signal)).toBe(1);
  });
});
