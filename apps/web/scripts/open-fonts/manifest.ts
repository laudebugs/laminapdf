// The manifest of the open fonts the mirror serves (`apps/web/open-fonts/manifest.json`): each
// family's package version, the integrity hash of its tarball, its licence, and the faces and
// subsets the files hold. It is the one list the bucket is filled from, so a change to what the
// reader can offer is a change to this file, reviewed in a pull request like the lockfile.
import { OPEN_LICENCES, type OpenFamily, type OpenFontIndex } from "@laminapdf/fonts/open";

/** One family of the manifest. */
export interface ManifestFamily {
  /** Fontsource's id: `inter`, `noto-sans`. */
  readonly id: string;
  /** The family's name: `Inter`. */
  readonly family: string;
  /** The `@fontsource/<id>` version the files come from, exactly. */
  readonly version: string;
  /** The tarball's integrity hash, as npm writes it: `sha512-` and base64. */
  readonly integrity: string;
  /** An SPDX id from `OPEN_LICENCES`. */
  readonly licence: string;
  /** The faces the family has, as `400-normal`. */
  readonly faces: readonly string[];
  /** The subsets each face has a file for. */
  readonly subsets: readonly string[];
}

/** The manifest: the families the reader can offer, the most popular first. */
export interface Manifest {
  readonly families: readonly ManifestFamily[];
}

/** The folder a family's files are in, in the bucket and in the index. */
export function folderOf(family: Pick<ManifestFamily, "id" | "version">): string {
  return `open-fonts/${family.id}-${family.version}/`;
}

/** The index the reader fetches, from the manifest. */
export function indexOf(manifest: { readonly families: readonly Omit<ManifestFamily, "integrity">[] }): OpenFontIndex {
  const entry = (f: Omit<ManifestFamily, "integrity">): OpenFamily => ({
    id: f.id,
    family: f.family,
    licence: f.licence,
    folder: folderOf(f),
    faces: f.faces,
    subsets: f.subsets,
  });
  return { families: manifest.families.map(entry) };
}

/** What is wrong with one family `item` of the manifest, one line each. */
function familyProblems(item: unknown, at: number): string[] {
  if (typeof item !== "object" || item === null) return [`family ${at}: it isn't an object`];
  // Every field is checked below, so an object of any shape is read as a family that may lack all of them.
  const f: Partial<ManifestFamily> = item;
  const name = typeof f.id === "string" ? f.id : `family ${at}`;
  const problems: string[] = [];
  const check = (ok: boolean, what: string): void => {
    if (!ok) problems.push(`${name}: ${what}`);
  };
  check(typeof f.id === "string" && /^[a-z0-9][a-z0-9-]*$/.test(f.id), "its id isn't a Fontsource id");
  check(typeof f.family === "string" && f.family !== "", "it has no family name");
  check(typeof f.version === "string" && /^\d+\.\d+\.\d+$/.test(f.version), "its version isn't exact");
  check(
    typeof f.integrity === "string" && /^sha512-[A-Za-z0-9+/]{86}==$/.test(f.integrity),
    "its integrity isn't a sha512 hash",
  );
  check(
    OPEN_LICENCES.some((licence) => licence === f.licence),
    `its licence, ${f.licence}, isn't one the mirror takes`,
  );
  check(Array.isArray(f.faces) && f.faces.length > 0, "it has no faces");
  check(Array.isArray(f.subsets) && f.subsets.length > 0, "it has no subsets");
  return problems;
}

/** What is wrong with `value` as a manifest, one line each; none when it is one. */
export function manifestProblems(value: unknown): string[] {
  const families = (value as { families?: unknown } | null)?.families;
  if (!Array.isArray(families)) return ["the manifest has no `families` list"];
  const ids = families.map((item: { id?: unknown } | null) => item?.id);
  const twice = ids.filter((id, at) => typeof id === "string" && ids.indexOf(id) !== at);
  return [...families.flatMap(familyProblems), ...twice.map((id) => `${id}: it is listed twice`)];
}

/** The manifest in `text`. @throws with every problem when it isn't one. */
export function parseManifest(text: string): Manifest {
  const value: unknown = JSON.parse(text);
  const problems = manifestProblems(value);
  if (problems.length > 0) throw new Error(`the open-fonts manifest is invalid:\n${problems.join("\n")}`);
  return value as Manifest;
}

/** The manifest as the file holds it: two-space JSON and a newline. */
export function writeManifest(manifest: Manifest): string {
  return `${JSON.stringify(manifest, null, 2)}\n`;
}
