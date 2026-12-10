// A file's open-source fonts: reading a family and face from a font's PDF name, matching
// it against the open-fonts mirror's index, unwrapping the mirror's WOFF files, and getting a face
// whole into the registry, where only text set in that font takes it.
import { readFileSync } from "node:fs";
import { deflateSync } from "node:zlib";
import type { OpenFontIndex } from "@laminapdf/fonts/open";
import { fromRoot } from "@laminapdf/test-utils/root";
import { describe, expect, it } from "vitest";
import { fallbackChain } from "../src/fonts/fallback.ts";
import { isSubsetFont, matchOpenFont, OpenFonts, parseFontName } from "../src/fonts/open-fonts.ts";
import { FontRegistry } from "../src/fonts/registry.ts";
import { readFont } from "../src/fonts/sfnt.ts";
import { sfntFromWoff } from "../src/fonts/woff.ts";

const NOTO_SANS = new Uint8Array(readFileSync(fromRoot("fixtures/fonts/NotoSans-Regular.ttf")));

/** `sfnt` wrapped as WOFF 1.0, each table compressed when that makes it smaller, as Fontsource's files are. */
function woffOf(sfnt: Uint8Array): Uint8Array {
  const view = new DataView(sfnt.buffer, sfnt.byteOffset, sfnt.byteLength);
  const count = view.getUint16(4);
  const tables = Array.from({ length: count }, (_, i) => {
    const at = 12 + 16 * i;
    const offset = view.getUint32(at + 8);
    const length = view.getUint32(at + 12);
    const data = sfnt.subarray(offset, offset + length);
    const compressed = deflateSync(data);
    return {
      tag: view.getUint32(at),
      checksum: view.getUint32(at + 4),
      length,
      stored: compressed.length < length ? new Uint8Array(compressed) : data,
    };
  });
  const header = 44 + 20 * count;
  const size = tables.reduce((total, t) => total + ((t.stored.length + 3) & ~3), header);
  const woff = new Uint8Array(size);
  const out = new DataView(woff.buffer);
  out.setUint32(0, 0x774f4646);
  out.setUint32(4, view.getUint32(0));
  out.setUint32(8, size);
  out.setUint16(12, count);
  let offset = header;
  tables.forEach((t, i) => {
    const at = 44 + 20 * i;
    out.setUint32(at, t.tag);
    out.setUint32(at + 4, offset);
    out.setUint32(at + 8, t.stored.length);
    out.setUint32(at + 12, t.length);
    out.setUint32(at + 16, t.checksum);
    woff.set(t.stored, offset);
    offset += (t.stored.length + 3) & ~3;
  });
  return woff;
}

/** A mirror of two families: Noto Sans in two faces and two subsets, Open Sans in one. */
const INDEX: OpenFontIndex = {
  families: [
    {
      id: "noto-sans",
      family: "Noto Sans",
      licence: "OFL-1.1",
      folder: "open-fonts/noto-sans-5.3.0/",
      faces: ["400-normal", "700-italic"],
      subsets: ["latin", "latin-ext"],
    },
    {
      id: "open-sans",
      family: "Open Sans",
      licence: "OFL-1.1",
      folder: "open-fonts/open-sans-5.3.0/",
      faces: ["700-normal"],
      subsets: ["latin"],
    },
  ],
};

describe("a font's PDF name", () => {
  it("reads as a family and a face, without the subset tag", () => {
    expect(parseFontName("TBIQOH+NotoSans-Regular")).toEqual({
      family: "NotoSans",
      face: { weight: 400, style: "normal" },
    });
    expect(parseFontName("ABCDEF+Inter-SemiBoldItalic")).toEqual({
      family: "Inter",
      face: { weight: 600, style: "italic" },
    });
    expect(parseFontName("Roboto,Bold")?.face).toEqual({ weight: 700, style: "normal" });
    expect(parseFontName("OpenSans-BoldIt")?.face).toEqual({ weight: 700, style: "italic" });
    expect(parseFontName("Montserrat-ExtraLight")?.face).toEqual({ weight: 200, style: "normal" });
    expect(parseFontName("Helvetica-Oblique")?.face).toEqual({ weight: 400, style: "italic" });
    expect(parseFontName("QWERTY+Lato")).toEqual({ family: "Lato", face: { weight: 400, style: "normal" } });
  });

  it("gives nothing for a style it doesn't know, so no wrong face is offered", () => {
    expect(parseFontName("Inter-DisplayBold")).toBeUndefined();
    expect(parseFontName("ABCDEF+Calibri-Bold_SC")).toBeUndefined();
    expect(parseFontName("ABCDEF+")).toBeUndefined();
  });

  it("is a subset's when it has the six-letter tag", () => {
    expect(isSubsetFont("TBIQOH+NotoSans-Regular")).toBe(true);
    expect(isSubsetFont("NotoSans-Regular")).toBe(false);
    expect(isSubsetFont("abcdef+NotoSans")).toBe(false);
  });
});

describe("matching a font against the mirror", () => {
  it("finds the family whatever its spacing, and the face it names", () => {
    const match = matchOpenFont(INDEX, "TBIQOH+NotoSans-BoldItalic");
    expect(match?.family.id).toBe("noto-sans");
    expect(match?.face).toEqual({ weight: 700, style: "italic" });
    expect(matchOpenFont(INDEX, "ABCDEF+OpenSans-Bold")?.family.family).toBe("Open Sans");
  });

  it("finds nothing for a face the mirror lacks, another family, or a closed font", () => {
    expect(matchOpenFont(INDEX, "ABCDEF+OpenSans-Regular")).toBeUndefined();
    expect(matchOpenFont(INDEX, "ABCDEF+NotoSansMath-Regular")).toBeUndefined();
    expect(matchOpenFont(INDEX, "ABCDEF+ArialMT")).toBeUndefined();
    expect(matchOpenFont(INDEX, "ABCDEF+HelveticaNeue-Light")).toBeUndefined();
  });
});

describe("a WOFF file", () => {
  it("unwraps to the font it holds, which the registry reads as the TrueType file", async () => {
    const sfnt = await sfntFromWoff(woffOf(NOTO_SANS));
    const facts = readFont(sfnt);
    expect(facts).toEqual(readFont(NOTO_SANS));
  });

  it("is refused when it isn't WOFF, or a table runs past its end", async () => {
    await expect(sfntFromWoff(NOTO_SANS)).rejects.toThrow("not a WOFF file");
    const cut = woffOf(NOTO_SANS).subarray(0, 400);
    await expect(sfntFromWoff(cut)).rejects.toThrow("past the file's end");
  });
});

/** The mirror over a fake fetch: the index, and Noto Sans' WOFF for every font file. */
function mirror(fail: (url: string) => boolean = () => false) {
  const requests: string[] = [];
  const woff = woffOf(NOTO_SANS);
  const fetchFile = async (url: string, signal?: AbortSignal) => {
    requests.push(url);
    await Promise.resolve();
    if (signal?.aborted) throw new Error("aborted");
    if (fail(url)) throw new Error("offline");
    return url.endsWith(".json") ? new TextEncoder().encode(JSON.stringify(INDEX)) : woff;
  };
  const registry = new FontRegistry({ bundled: [] });
  return { registry, requests, fonts: new OpenFonts(registry, "https://app.example/", fetchFile) };
}

describe("getting a font whole", () => {
  it("fetches the index, then only the face's files, and names nothing but the family and face", async () => {
    const { fonts, requests } = mirror();
    expect(fonts.match("TBIQOH+NotoSans-Regular")).toBeUndefined();
    await fonts.load();
    const match = fonts.match("TBIQOH+NotoSans-Regular");
    expect(match).toBeDefined();
    if (match === undefined) return;
    await fonts.download(match, () => undefined);
    expect(requests).toEqual([
      "https://app.example/open-fonts.json",
      "https://app.example/open-fonts/noto-sans-5.3.0/noto-sans-latin-400-normal.woff",
      "https://app.example/open-fonts/noto-sans-5.3.0/noto-sans-latin-ext-400-normal.woff",
    ]);
    expect(fonts.state(match)).toEqual({ kind: "ready" });
  });

  it("puts the face first in the chain for text set in that font, and in no other", async () => {
    const { fonts, registry } = mirror();
    await fonts.load();
    const match = fonts.match("TBIQOH+NotoSans-Regular");
    if (match === undefined) throw new Error("no match");
    const steps: string[] = [];
    await fonts.download(match, () => steps.push(JSON.stringify(fonts.state(match))));
    expect(steps.at(-1)).toBe(JSON.stringify({ kind: "getting", done: 2, total: 2 }));
    const whole = fonts.idsFor("TBIQOH+NotoSans-Regular");
    expect(whole).toHaveLength(2);
    // Both files here are the same font, so the first draws Ā and the second isn't needed.
    expect(fallbackChain(registry.list(), "helvetica", "Ā", whole).fonts).toEqual(["helvetica", whole[0]]);
    // Z is a letter Helvetica has too, but text in the file's own font takes it from the whole font.
    expect(fallbackChain(registry.list(), "helvetica", "Zürich", whole).fonts).toEqual(["helvetica", whole[0]]);
    // Another run's text, which isn't set in Noto Sans, is never drawn in it.
    expect(fallbackChain(registry.list(), "helvetica", "Ā").missing).toEqual(["Ā"]);
    expect(fonts.idsFor("TBIQOH+NotoSans-BoldItalic")).toEqual([]);
    // No font select lists the face's files: they stand in for the file's own font.
    expect(registry.selectable().some((f) => whole.includes(f.id))).toBe(false);
  });

  it("adds nothing when cancelled, and says a failed fetch failed, so Get can be tried again", async () => {
    const offline = mirror((url) => url.endsWith(".woff"));
    await offline.fonts.load();
    const match = offline.fonts.match("TBIQOH+NotoSans-Regular");
    if (match === undefined) throw new Error("no match");
    await offline.fonts.download(match, () => undefined);
    expect(offline.fonts.state(match)).toEqual({ kind: "failed" });
    expect(offline.registry.list().some((f) => f.source === "open")).toBe(false);

    const { fonts, registry } = mirror();
    await fonts.load();
    const getting = fonts.download(match, () => undefined);
    fonts.cancel(match);
    await getting;
    expect(fonts.state(match)).toBeUndefined();
    expect(registry.list().some((f) => f.source === "open")).toBe(false);
  });

  it("offers nothing when the index can't be fetched, and tries again next time", async () => {
    let up = false;
    const { fonts } = mirror((url) => !up && url.endsWith(".json"));
    expect(await fonts.load()).toBeUndefined();
    expect(fonts.indexed).toBe(false);
    up = true;
    expect(await fonts.load()).toEqual(INDEX);
    expect(fonts.indexed).toBe(true);
  });
  it("tries again after an index that isn't JSON", async () => {
    let calls = 0;
    const registry = new FontRegistry({ bundled: [] });
    const fonts = new OpenFonts(registry, "https://app.example/", async () => {
      calls += 1;
      return new TextEncoder().encode(calls === 1 ? "<html>" : JSON.stringify(INDEX));
    });
    expect(await fonts.load()).toBeUndefined();
    expect(await fonts.load()).toEqual(INDEX);
  });

  it("stops fetching a face's other files once one of them fails", async () => {
    const aborted: string[] = [];
    const registry = new FontRegistry({ bundled: [] });
    const fonts = new OpenFonts(registry, "https://app.example/", async (url, signal) => {
      if (url.endsWith(".json")) return new TextEncoder().encode(JSON.stringify(INDEX));
      if (url.includes("-latin-ext-")) throw new Error("offline");
      await new Promise<void>((resolve) => signal?.addEventListener("abort", () => resolve()));
      aborted.push(url);
      throw new Error("aborted");
    });
    await fonts.load();
    const match = fonts.match("TBIQOH+NotoSans-Regular");
    if (match === undefined) throw new Error("no match");
    await fonts.download(match, () => undefined);
    expect(fonts.state(match)).toEqual({ kind: "failed" });
    expect(aborted).toEqual(["https://app.example/open-fonts/noto-sans-5.3.0/noto-sans-latin-400-normal.woff"]);
  });
});
