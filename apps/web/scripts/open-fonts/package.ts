// A Fontsource package, checked and read: the family it holds, and the files to serve. A package
// whose licence isn't one the mirror takes, or whose files don't match what its metadata lists, is
// refused with the package named.
import { createHash } from "node:crypto";
import { faceKey, OPEN_LICENCES, type OpenFace, openFontFile } from "@laminapdf/fonts/open";
import type { ManifestFamily } from "./manifest.ts";
import { folderOf } from "./manifest.ts";

/** A package's files by their path inside it. */
export type PackageFiles = ReadonlyMap<string, Uint8Array>;

/** What a Fontsource package's metadata.json says of its family. */
interface FontsourceMetadata {
  readonly id: string;
  readonly family: string;
  readonly subsets: readonly string[];
  readonly weights: readonly number[];
  readonly styles: readonly ("normal" | "italic")[];
  readonly license: { readonly type: string };
}

/** A family read from its package: its manifest entry's facts, and the files to put in the bucket. */
export interface ReadFamily {
  readonly facts: Omit<ManifestFamily, "integrity">;
  /** Each file's key in the bucket, with its bytes; the licence is last. */
  readonly files: ReadonlyMap<string, Uint8Array>;
  /** Faces the metadata lists but the package lacks a file of, for each subset. */
  readonly incomplete: readonly string[];
}

/** The tarball's integrity hash in npm's form. */
export function integrityOf(tarball: Uint8Array): string {
  return `sha512-${createHash("sha512").update(tarball).digest("base64")}`;
}

/** @throws when `tarball`'s hash isn't `expected`, naming `id`. */
export function checkIntegrity(id: string, tarball: Uint8Array, expected: string): void {
  const actual = integrityOf(tarball);
  if (actual !== expected)
    throw new Error(`${id}: the tarball's hash is ${actual}, not the ${expected} the manifest records`);
}

/** The JSON file `path` of `files`, or a refusal naming `id`. */
function jsonOf<T>(id: string, files: PackageFiles, path: string): T {
  const bytes = files.get(path);
  if (bytes === undefined) throw new Error(`${id}: the package has no ${path}`);
  return JSON.parse(new TextDecoder().decode(bytes)) as T;
}

/** The files of one face, as [name, bytes] for each subset, or `undefined` when the package lacks one. */
function filesOfFace(id: string, metadata: FontsourceMetadata, face: OpenFace, files: PackageFiles) {
  const found: [string, Uint8Array][] = [];
  for (const subset of metadata.subsets) {
    const name = openFontFile(id, subset, face);
    const bytes = files.get(`files/${name}`);
    if (bytes === undefined) return undefined;
    found.push([name, bytes]);
  }
  return found;
}

/** The faces of `metadata` that have a file in every subset, those files by key, and the faces that lack one. */
function completeFaces(id: string, metadata: FontsourceMetadata, files: PackageFiles, folder: string) {
  const out = new Map<string, Uint8Array>();
  const faces: OpenFace[] = [];
  const incomplete: string[] = [];
  for (const weight of metadata.weights) {
    for (const style of metadata.styles) {
      const face = { weight, style };
      const found = filesOfFace(id, metadata, face, files);
      if (found === undefined) {
        incomplete.push(faceKey(face));
        continue;
      }
      faces.push(face);
      for (const [name, bytes] of found) out.set(`${folder}${name}`, bytes);
    }
  }
  return { faces, incomplete, out };
}

/**
 * Reads the family package `@fontsource/<id>` holds. Its faces are the weights and styles its
 * metadata lists that have a file in every subset; a face missing one is left out and named in
 * `incomplete`, so the reader never asks for a file the bucket lacks.
 *
 * @throws when the package isn't `id`'s, its licence isn't one of `OPEN_LICENCES`, or it has no licence file or no complete face.
 */
export function readFamily(id: string, files: PackageFiles): ReadFamily {
  const manifest = jsonOf<{ name: string; version: string }>(id, files, "package.json");
  if (manifest.name !== `@fontsource/${id}`) throw new Error(`${id}: the package is ${manifest.name}`);
  const metadata = jsonOf<FontsourceMetadata>(id, files, "metadata.json");
  if (metadata.id !== id) throw new Error(`${id}: its metadata is for ${metadata.id}`);
  const licence = metadata.license.type;
  if (!OPEN_LICENCES.some((open) => open === licence)) {
    throw new Error(`${id}: its licence, ${licence}, isn't one the mirror takes`);
  }
  const licenceText = files.get("LICENSE");
  if (licenceText === undefined) throw new Error(`${id}: the package has no LICENSE`);
  const folder = folderOf({ id, version: manifest.version });
  const { faces, incomplete, out } = completeFaces(id, metadata, files, folder);
  if (faces.length === 0) throw new Error(`${id}: no face has a file in every subset`);
  out.set(`${folder}LICENSE.txt`, licenceText);
  return {
    facts: {
      id,
      family: metadata.family,
      version: manifest.version,
      licence,
      faces: faces.map(faceKey),
      subsets: metadata.subsets,
    },
    files: out,
    incomplete,
  };
}
