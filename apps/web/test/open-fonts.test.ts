// The open-fonts mirror the build writes (todo U9c): every pinned Fontsource package's family in the
// index, each with an open licence, and a file in the package for every face and subset it lists.
import { existsSync, readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { dirname, join } from "node:path";
import type { OpenFontIndex } from "@laminapdf/fonts/open";
import { openFontFile } from "@laminapdf/fonts/open";
import type { Plugin } from "vite";
import { describe, expect, it } from "vitest";
import { openFonts } from "../plugins/open-fonts.ts";

const require = createRequire(import.meta.url);

/** What the plugin's build hook emits: each file's name and where it came from, and the index. */
async function emitted(): Promise<{ files: Map<string, string | Uint8Array>; index: OpenFontIndex }> {
  const files = new Map<string, string | Uint8Array>();
  const plugin = openFonts() as Plugin & { generateBundle: (this: unknown) => Promise<void> };
  await plugin.generateBundle.call({
    emitFile: (file: { fileName: string; source: string | Uint8Array }) => files.set(file.fileName, file.source),
  });
  const index = JSON.parse(String(files.get("open-fonts.json"))) as OpenFontIndex;
  return { files, index };
}

describe("the open-fonts mirror", () => {
  it("lists every pinned family with an open licence, and copies a file for each face and subset", async () => {
    const { files, index } = await emitted();
    expect(index.families.map((f) => f.family)).toContain("Inter");
    for (const family of index.families) {
      expect(["OFL-1.1", "Apache-2.0", "MIT"]).toContain(family.licence);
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
});
