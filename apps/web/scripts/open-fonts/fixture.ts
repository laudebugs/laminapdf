// A small mirror for the reader's own tests and for working on it by hand: the families of
// `@fontsource/*` packages already installed (the web app's devDependencies), read and put in a
// bucket like the sync would, with an index of just them.
import { readdirSync, readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { dirname, join } from "node:path";
import { OPEN_FONTS_INDEX } from "@laminapdf/fonts/open";
import { indexOf } from "./manifest.ts";
import { type PackageFiles, readFamily } from "./package.ts";
import type { ObjectStore } from "./s3.ts";

const require = createRequire(import.meta.url);

/** The files of the installed package `@fontsource/<id>`, by their path inside it. */
function installedPackage(id: string): PackageFiles {
  const root = dirname(require.resolve(`@fontsource/${id}/package.json`));
  const files = new Map<string, Uint8Array>();
  for (const name of ["package.json", "metadata.json", "LICENSE"]) files.set(name, readFileSync(join(root, name)));
  for (const name of readdirSync(join(root, "files"))) {
    if (name.endsWith(".woff")) files.set(`files/${name}`, readFileSync(join(root, "files", name)));
  }
  return files;
}

/** Puts the installed families `ids` in `store`, and an index of them; returns the paths put. */
export async function seed(store: ObjectStore, ids: readonly string[]): Promise<string[]> {
  const families = ids.map((id) => readFamily(id, installedPackage(id)));
  const put: string[] = [];
  for (const family of families) {
    for (const [key, bytes] of family.files) {
      await store.put(key, bytes, key.endsWith(".woff") ? "font/woff" : "text/plain; charset=utf-8");
      put.push(key);
    }
  }
  const index = `${JSON.stringify(indexOf({ families: families.map((family) => family.facts) }))}\n`;
  await store.put(OPEN_FONTS_INDEX, new TextEncoder().encode(index), "application/json; charset=utf-8");
  return [...put, OPEN_FONTS_INDEX];
}
