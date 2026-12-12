// Fills the bucket from the manifest. A family's files go under a folder named for its package's
// version, so they never change, and its licence is the last file put: a folder that has one is
// complete and is not downloaded again. The index goes last of all, so the reader never reads an
// index naming files that are not there yet.
import { OPEN_FONTS_INDEX } from "@laminapdf/fonts/open";
import { folderOf, indexOf, type Manifest, type ManifestFamily } from "./manifest.ts";
import { checkIntegrity, readFamily } from "./package.ts";
import type { ObjectStore } from "./s3.ts";
import { readTarball } from "./tarball.ts";

/** What a run did: the families it uploaded and the ones already in the bucket. */
export interface Uploaded {
  readonly uploaded: readonly string[];
  readonly present: readonly string[];
}

/**
 * The content type a bucket key is stored with. The Worker answers with the same type for the same
 * kind of path (worker/open-fonts.ts has its own copy, since it imports nothing); a test pins them.
 */
export function typeOfKey(key: string): string {
  if (key.endsWith(".woff")) return "font/woff";
  return key.endsWith(".json") ? "application/json; charset=utf-8" : "text/plain; charset=utf-8";
}

/** Whether two lists hold the same strings in the same order. */
function sameList(a: readonly string[], b: readonly string[]): boolean {
  return a.length === b.length && a.every((item, at) => item === b[at]);
}

/** @throws when the package read has another version, or other faces or subsets, than the manifest lists. */
function assertMatchesManifest(family: ManifestFamily, read: Omit<ManifestFamily, "integrity">): void {
  if (
    read.version !== family.version ||
    !sameList(read.faces, family.faces) ||
    !sameList(read.subsets, family.subsets)
  ) {
    throw new Error(`${family.id}: the package's version, faces or subsets differ from the manifest's`);
  }
}

/**
 * Puts every family of `manifest` that `store` lacks, then the index. `tarball` fetches a family's
 * package at the manifest's version. A package that fails its checks, or whose faces and subsets
 * differ from the manifest's, stops the run before it puts anything of that family.
 */
export async function upload(
  manifest: Manifest,
  store: ObjectStore,
  tarball: (family: ManifestFamily) => Promise<Uint8Array>,
  log: (line: string) => void = () => {},
): Promise<Uploaded> {
  const uploaded: string[] = [];
  const present: string[] = [];
  for (const family of manifest.families) {
    const marker = `${folderOf(family)}LICENSE.txt`;
    if (await store.has(marker)) {
      present.push(family.id);
      continue;
    }
    const bytes = await tarball(family);
    checkIntegrity(family.id, bytes, family.integrity);
    const read = readFamily(family.id, readTarball(bytes));
    assertMatchesManifest(family, read.facts);
    for (const [key, file] of read.files) {
      if (key !== marker) await store.put(key, file, typeOfKey(key));
    }
    await store.put(marker, read.files.get(marker) as Uint8Array, typeOfKey(marker));
    uploaded.push(family.id);
    log(`uploaded ${family.id} ${family.version} (${read.files.size} files)`);
  }
  await store.put(
    OPEN_FONTS_INDEX,
    new TextEncoder().encode(`${JSON.stringify(indexOf(manifest))}\n`),
    typeOfKey(OPEN_FONTS_INDEX),
  );
  return { uploaded, present };
}
