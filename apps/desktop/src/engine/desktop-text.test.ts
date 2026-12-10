import type { TextRunData } from "@laminapdf/viewer";
import { describe, expect, it, vi } from "vitest";
import { DesktopText, glyphsOf, KEPT_PAGES, type PageGlyphsJson } from "./desktop-text.ts";

/** The engine's JSON for a page of `runs`, one glyph per character, 10 wide, as [text, x, y]. */
function page(runs: readonly (readonly [string, number, number])[]): PageGlyphsJson {
  const quads: number[] = [];
  const texts: string[] = [];
  const data: TextRunData[] = [];
  for (const [text, x0, y] of runs) {
    const start = texts.length;
    [...text].forEach((g, i) => {
      const x = x0 + i * 10;
      quads.push(x, y, x + 10, y, x + 10, y - 10, x, y - 10);
      texts.push(g);
    });
    data.push({
      text,
      size: 10,
      vertical: false,
      actualText: false,
      invisible: false,
      glyphRange: [start, texts.length],
    });
  }
  const offsets = [0];
  for (const t of texts) offsets.push((offsets.at(-1) ?? 0) + t.length);
  return { runs: data, quads, glyphText: texts.join(""), glyphOffsets: offsets };
}

const EMPTY: PageGlyphsJson = { runs: [], quads: [], glyphText: "", glyphOffsets: [0] };
const OPTIONS = {};

/** Pages 0 and 1 hold text; the rest none. */
function reader() {
  const pages = [page([["Hello world", 0, 20]]), page([["the world again", 0, 20]])];
  return vi.fn((index: number) => Promise.resolve(pages[index] ?? EMPTY));
}

describe("the desktop's page text", () => {
  it("turns the engine's JSON into the typed arrays the text layer and find read", () => {
    const glyphs = glyphsOf(page([["Hi", 0, 20]]));
    expect([glyphs.quads.length, glyphs.quads instanceof Float32Array, [...glyphs.glyphOffsets]]).toEqual([
      16,
      true,
      [0, 1, 2],
    ]);
  });

  it("keeps the pages it read last, so a page scrolled back into view isn't read again", async () => {
    const read = reader();
    const text = new DesktopText(read);
    await text.glyphs(0, undefined);
    await text.glyphs(0, undefined);
    expect(read).toHaveBeenCalledTimes(1);
  });

  it("forgets the oldest pages past the number it keeps", async () => {
    const read = reader();
    const text = new DesktopText(read);
    for (let i = 0; i <= KEPT_PAGES; i += 1) await text.glyphs(i, undefined);
    await text.glyphs(0, undefined);
    expect(read).toHaveBeenCalledTimes(KEPT_PAGES + 2);
  });

  it("finds a word with its quad and a snippet, page by page", async () => {
    const text = new DesktopText(reader());
    const found = await text.find("world", OPTIONS, [0, 1], undefined);
    expect(found.map((p) => [p.page, p.matches.length, p.matches[0]?.slice(0, 2), p.snippets[0], p.noText])).toEqual([
      [0, 1, [60, 20], { before: "Hello ", match: "world", after: "" }, undefined],
      [1, 1, [40, 20], { before: "the ", match: "world", after: " again" }, undefined],
    ]);
  });

  it("honours case and whole words", async () => {
    const text = new DesktopText(reader());
    const [sensitive] = await text.find("WORLD", { matchCase: true }, [0], undefined);
    const [partial] = await text.find("wor", { wholeWords: true }, [0], undefined);
    const [any] = await text.find("wor", OPTIONS, [0], undefined);
    expect([sensitive?.matches.length, partial?.matches.length, any?.matches.length]).toEqual([0, 0, 1]);
  });

  it("says a page with no text has none, rather than no match", async () => {
    const text = new DesktopText(reader());
    const [blank] = await text.find("world", OPTIONS, [5], undefined);
    expect([blank?.matches, blank?.noText]).toEqual([[], true]);
  });

  it("searches a page's text once for a longer query typed next", async () => {
    const read = reader();
    const text = new DesktopText(read);
    await text.find("wor", OPTIONS, [0, 1], undefined);
    await text.find("world", OPTIONS, [0, 1], undefined);
    // Searching "wor" read each page once, a match's quads reusing that read; "world" searched the
    // text kept, and read only the pages with a match again.
    expect(read.mock.calls.map(([i]) => i)).toEqual([0, 1, 0, 1]);
  });

  it("reads again after an edit forgets the pages", async () => {
    const read = reader();
    const text = new DesktopText(read);
    await text.find("world", OPTIONS, [0], undefined);
    const before = read.mock.calls.length;
    text.forget();
    await text.find("world", OPTIONS, [0], undefined);
    expect(read.mock.calls.length - before).toBe(1);
  });

  it("keeps the text of the pages an edit didn't touch", async () => {
    const read = reader();
    const text = new DesktopText(read);
    await text.glyphs(0, undefined);
    await text.glyphs(1, undefined);
    const before = read.mock.calls.length;
    text.forget([1]);
    await text.glyphs(0, undefined);
    await text.glyphs(1, undefined);
    expect(read.mock.calls.slice(before).map(([i]) => i)).toEqual([1]);
  });

  it("stops a search whose signal is aborted", async () => {
    const text = new DesktopText(reader());
    const controller = new AbortController();
    controller.abort();
    await expect(text.find("world", OPTIONS, [0], controller.signal)).rejects.toThrow();
  });
});
