// The open-fonts mirror the build writes: every pinned Fontsource package's family in the
// index, each with an open licence, and a file in the package for every face and subset it lists.
import { existsSync, readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { dirname, join } from "node:path";
import { OPEN_LICENCES, type OpenFontIndex, openFontFile } from "@laminapdf/fonts/open";
import type { Plugin } from "vite";
import { describe, expect, it } from "vitest";
import { openFonts, reservesAName } from "../plugins/open-fonts.ts";

const require = createRequire(import.meta.url);

/** What the plugin's build hook emits: each file's name and where it came from, and the index. */
/** What the plugin emits: read once, since copying the mirror reads about 20 MB from disk. */
let emitting: Promise<{ files: Map<string, string | Uint8Array>; index: OpenFontIndex }> | undefined;

function emitted(): Promise<{ files: Map<string, string | Uint8Array>; index: OpenFontIndex }> {
  emitting ??= emit();
  return emitting;
}

async function emit(): Promise<{ files: Map<string, string | Uint8Array>; index: OpenFontIndex }> {
  const files = new Map<string, string | Uint8Array>();
  const plugin = openFonts() as Plugin & { generateBundle: (this: unknown) => Promise<void> };
  await plugin.generateBundle.call({
    emitFile: (file: { fileName: string; source: string | Uint8Array }) => files.set(file.fileName, file.source),
  });
  const index = JSON.parse(String(files.get("open-fonts.json"))) as OpenFontIndex;
  return { files, index };
}

// Reading the mirror's 940 files took over Vitest's 5 s default on CI's Windows runner.
describe("the open-fonts mirror", { timeout: 60_000 }, () => {
  it("lists every pinned family with an open licence, and copies a file for each face and subset", async () => {
    const { files, index } = await emitted();
    expect(index.families.map((f) => f.family)).toContain("Inter");
    for (const family of index.families) {
      expect(OPEN_LICENCES).toContain(family.licence);
      expect(family.folder).toMatch(new RegExp(`^open-fonts/${family.id}-\\d+\\.\\d+\\.\\d+/$`));
      expect(files.has(`${family.folder}LICENSE.txt`), family.id).toBe(true);
      for (const face of family.faces) {
        const [weight, style] = face.split("-");
        for (const subset of family.subsets) {
          const file = openFontFile(family.id, subset, { weight: Number(weight), style: style as "normal" | "italic" });
          expect(files.has(`${family.folder}${file}`), file).toBe(true);
        }
      }
    }
  });

  it("copies Fontsource's files unchanged, so their bytes are the ones the lockfile's hash checked", async () => {
    const { files, index } = await emitted();
    const inter = index.families.find((f) => f.id === "inter");
    if (inter === undefined) throw new Error("Inter isn't in the mirror");
    const name = openFontFile("inter", "latin", { weight: 400, style: "normal" });
    const source = join(dirname(require.resolve("@fontsource/inter/package.json")), "files", name);
    expect(existsSync(source)).toBe(true);
    expect(files.get(`${inter.folder}${name}`)).toEqual(readFileSync(source));
  });

  it("refuses a licence that reserves a font name, however it is written, and passes the OFL's own text", () => {
    const body =
      'This Font Software is licensed under the SIL Open Font License, Version 1.1.\n"Reserved Font Name" refers to any names specified as such.';
    expect(reservesAName(`Copyright 2010 Someone, with Reserved Font Name "Lato".\n\n${body}`)).toBe(true);
    expect(reservesAName(`Copyright 2010 Someone, with Reserved Font Names\n“Lora” and “Lora Sans”.\n\n${body}`)).toBe(
      true,
    );
    expect(reservesAName(`Copyright 2016 The Inter Project Authors\n\n${body}`)).toBe(false);
  });
});
