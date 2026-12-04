import type { ContentTextRun, Op, ReplacementPlan, TextReplacement } from "@laminapdf/sdk";
import { describe, expect, it, vi } from "vitest";
import { glyphMatches, type ReplaceHost, replaceAll } from "./replace.js";

function run(text: string, ordinal = 0, start = 0): ContentTextRun {
  return {
    run: { object: { ordinal, hash: "00" }, start, end: start + [...text].length },
    text,
    bounds: [0, 0, 1, 1],
    fontName: "Helvetica",
    fontSize: 12,
    line: 0,
  };
}

function host(pages: ContentTextRun[][], refuse: (e: TextReplacement) => string | undefined = () => undefined) {
  const applied: { ops: readonly Op[]; label: string }[] = [];
  const fake: ReplaceHost = {
    pageCount: pages.length,
    textRuns: async (page) => pages[page] ?? [],
    planReplaceText: async (edits): Promise<ReplacementPlan[]> =>
      edits.map((edit, index) => {
        const code = refuse(edit);
        return code === undefined
          ? { index, report: {} as ReplacementPlan["report"] }
          : { index, error: { code, kind: "unsupported", message: code, docsUrl: "" } };
      }),
    pageId: (page) => `p${page}`,
    apply: vi.fn(async (ops, label) => {
      applied.push({ ops, label });
    }),
  };
  return { fake, applied };
}

describe("glyphMatches", () => {
  it("names each match by the glyphs it covers, after the run's own start", () => {
    expect(glyphMatches(run("the cat and the hat"), "the", {})).toEqual([
      [0, 3],
      [12, 15],
    ]);
  });

  it("matches as find does: case and accents ignored unless asked, whole words on request", () => {
    const r = run("Café cafe cafeteria");
    expect(glyphMatches(r, "CAFE", {})).toHaveLength(3);
    expect(glyphMatches(r, "CAFE", { matchCase: true })).toHaveLength(0);
    expect(glyphMatches(r, "cafe", { wholeWords: true })).toEqual([
      [0, 4],
      [5, 9],
    ]);
  });

  it("counts a character outside the basic plane as one glyph", () => {
    expect(glyphMatches(run("a😀b"), "b", {})).toEqual([[2, 3]]);
  });
});

describe("replaceAll", () => {
  it("sends one replaceText op for every match on every page, as one step", async () => {
    const { fake, applied } = host([[run("one two")], [run("two", 3, 4)]]);
    const report = await replaceAll(fake, "two", {}, "2", "Replace two");
    expect(report).toEqual({ replaced: 2, pages: [0, 1], skipped: [] });
    expect(applied).toHaveLength(1);
    expect(applied[0]?.label).toBe("Replace two");
    const op = applied[0]?.ops[0];
    expect(op).toMatchObject({ op: "replaceText" });
    const edits = (op as { args: { edits: { page: string; text: string; run: { start: number; end: number } }[] } })
      .args.edits;
    expect(edits.map((e) => [e.page, e.run.start, e.run.end, e.text])).toEqual([
      ["p0", 4, 7, "2"],
      ["p1", 4, 7, "2"],
    ]);
  });

  it("leaves out the matches that can't be replaced and says why", async () => {
    const { fake, applied } = host([[run("ab"), run("ab", 1)]], (e) =>
      e.run.object.ordinal === 1 ? "missing-glyph" : undefined,
    );
    const report = await replaceAll(fake, "ab", {}, "é", "Replace");
    expect(report).toEqual({ replaced: 1, pages: [0], skipped: [{ page: 0, reason: "missing-glyph" }] });
    expect(applied).toHaveLength(1);
  });

  it("makes no step when nothing matches or nothing can be replaced", async () => {
    const none = host([[run("abc")]]);
    expect(await replaceAll(none.fake, "zzz", {}, "x", "Replace")).toEqual({ replaced: 0, pages: [], skipped: [] });
    const refused = host([[run("abc")]], () => "content-not-editable");
    expect((await replaceAll(refused.fake, "abc", {}, "x", "Replace")).replaced).toBe(0);
    expect(none.applied).toHaveLength(0);
    expect(refused.applied).toHaveLength(0);
  });
});
