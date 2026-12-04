import type { CommentThread } from "@laminapdf/sdk";
import { describe, expect, it } from "vitest";
import {
  counts,
  hiddenAmong,
  hiddenAnnotations,
  matches,
  NO_FILTER,
  onScreen,
  pdfTime,
  shownThreads,
  type ThreadView,
  threadViews,
} from "../src/threads.ts";

/** An annotation as `commentThreads` gives it, with only what the panel reads. */
function annotation(id: string, subtype: string, extra: Record<string, unknown> = {}) {
  return { id, subtype, color: [], contents: undefined, author: undefined, modified: undefined, ...extra };
}

/** A thread on `page` of comment `id`. */
function thread(id: string, page: number, subtype: string, extra: Record<string, unknown> = {}, comment = {}) {
  return {
    page,
    comment: annotation(id, subtype, comment),
    replies: [],
    group: [],
    states: [],
    ...extra,
  } as unknown as CommentThread;
}

const THREADS: ThreadView[] = threadViews([
  thread(
    "a1",
    0,
    "Highlight",
    { quoted: "Repairs backlog" },
    { author: "Ada", contents: "Check the total", modified: "D:20261101" },
  ),
  thread(
    "a2",
    2,
    "Square",
    {
      review: "Accepted",
      states: [
        {
          page: 2,
          annotation: annotation("s1", "Text", { author: "Ben", state: { model: "Review", state: "Accepted" } }),
        },
      ],
      replies: [{ page: 2, annotation: annotation("r1", "Text", { author: "Ben", contents: "Moved the west team" }) }],
    },
    { author: "Ben", contents: "", modified: "D:20261103" },
  ),
  thread(
    "a3",
    1,
    "Text",
    { review: "Completed", broken: "missing-parent" },
    {
      author: "Ada",
      contents: "Sign here",
      modified: "D:20261102",
    },
  ),
]);

describe("threadViews", () => {
  it("leaves redaction marks out: the Review tab is where they are, and their text is never listed or searched", () => {
    const views = threadViews([
      thread("m1", 0, "Redact", { quoted: "SECRET-text-1" }, { author: "Ada" }),
      thread("c1", 0, "Text", {}, { contents: "Keep this" }),
    ]);
    expect(views.map((t) => t.id)).toEqual(["c1"]);
    expect(shownThreads(views, NO_FILTER, "SECRET", "page")).toEqual([]);
    expect(JSON.stringify(views)).not.toContain("SECRET-text-1");
  });

  it("reads each thread's status, who set it, its kind and whether it is broken", () => {
    expect(THREADS.map((t) => [t.id, t.status, t.statusBy, t.kind, t.broken])).toEqual([
      ["a1", "open", undefined, "markup", false],
      ["a2", "accepted", "Ben", "drawings", false],
      ["a3", "done", undefined, "notes", true],
    ]);
  });
});

describe("matches", () => {
  it("finds a word in the note, a reply, the quoted text or the author, ignoring case", () => {
    const [first, second] = THREADS as [ThreadView, ThreadView];
    expect([
      matches(first, "TOTAL"),
      matches(first, "backlog"),
      matches(second, "west team"),
      matches(second, "ben"),
      matches(first, "west"),
    ]).toEqual([true, true, true, true, false]);
  });
});

describe("shownThreads", () => {
  it("keeps the statuses, authors and kinds a filter names, with the search", () => {
    const ids = (filter: Partial<typeof NO_FILTER>, query = "") =>
      shownThreads(THREADS, { ...NO_FILTER, ...filter }, query, "page").map((t) => t.id);
    expect([
      ids({ statuses: new Set(["open", "done"]) }),
      ids({ authors: new Set(["Ada"]), kinds: new Set(["notes"]) }),
      ids({}, "sign"),
    ]).toEqual([["a1", "a3"], ["a3"], ["a3"]]);
  });

  it("sorts newest first, or by author, keeping document order for ties", () => {
    const order = (sort: "newest" | "author") => shownThreads(THREADS, NO_FILTER, "", sort).map((t) => t.id);
    expect([order("newest"), order("author")]).toEqual([
      ["a2", "a3", "a1"],
      ["a1", "a3", "a2"],
    ]);
  });
});

describe("counts", () => {
  it("counts the threads of each status, author and kind for the filter menu", () => {
    const c = counts(THREADS);
    expect([c.statuses.get("open"), c.authors.get("Ada"), c.kinds.get("markup")]).toEqual([1, 2, 1]);
  });
});

// The panel's counts leave hidden comments out (https://github.com/laudebugs/laminapdf/issues/975).
describe("hidden comments", () => {
  const [first, second, third] = THREADS as [ThreadView, ThreadView, ThreadView];
  const all = [first, { ...second, hidden: true }, third];

  it("are left out of the filter menu's counts", () => {
    const c = counts(all);
    expect([c.statuses.get("accepted"), c.kinds.get("drawings")]).toEqual([0, 0]);
    expect([c.statuses.get("open"), c.authors.get("Ada"), c.kinds.get("notes")]).toEqual([1, 2, 1]);
  });

  it("keep their authors on offer in the filter menu", () => {
    expect(counts(all).authors.get("Ben")).toBe(0);
  });

  it("are counted apart", () => {
    expect([onScreen(all).map((t) => t.id), hiddenAmong(all)]).toEqual([["a1", "a3"], 1]);
  });

  it("take their replies and states with them out of the toolbar's count", () => {
    const parts = ["r1", "s1"];
    expect([...hiddenAnnotations([first, { ...second, hidden: true, parts }])]).toEqual(["a2", "r1", "s1"]);
  });

  it("stay in the list", () => {
    expect(shownThreads(all, NO_FILTER, "", "page").map((t) => t.id)).toEqual(["a1", "a2", "a3"]);
  });
});

describe("pdfTime", () => {
  it("applies a date's offset from UTC, so dates from two time zones compare", () => {
    const [utc, lagos, newYork] = ["D:20261101120000Z", "D:20261101130000+01'00", "D:20261101070000-05'00"].map(
      pdfTime,
    );
    expect([utc === lagos, lagos === newYork, pdfTime("not a date")]).toEqual([true, true, undefined]);
  });
});
