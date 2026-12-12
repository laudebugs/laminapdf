// The weekly plan: the most popular open families, at their latest versions, as a new manifest. A
// family keeps its entry while its version is unchanged, so only a changed package is downloaded.
// Popularity is the package's downloads over the last month; the owner chose the cut on 2026-12-12.
import { OPEN_LICENCES } from "@laminapdf/fonts/open";
import type { Manifest, ManifestFamily } from "./manifest.ts";
import { checkIntegrity, readFamily } from "./package.ts";
import { isOpen, mapLimit, type Release, type Sources } from "./registry.ts";
import { readTarball } from "./tarball.ts";

/** The families the mirror holds: the owner's cut. */
const CUT = 250;

/** How many requests to the same host are open at once: npm answers 429 to more. */
const LANES = 4;

/** What the plan made, and what it did about each family it passed over. */
export interface Plan {
  readonly manifest: Manifest;
  /** One line each: a family skipped, a face left out. */
  readonly notes: readonly string[];
}

/** A family the plan took, or why it passed it over. */
type Resolved =
  | { readonly kind: "taken"; readonly entry: ManifestFamily; readonly incomplete: readonly string[] }
  | { readonly kind: "refused"; readonly note: string };

/** A family's entry at `release`, read from its tarball. */
async function entryOf(id: string, release: Release, sources: Sources): Promise<Resolved> {
  const tarball = await sources.tarball(release);
  checkIntegrity(id, tarball, release.integrity);
  const read = readFamily(id, readTarball(tarball));
  return { kind: "taken", entry: { ...read.facts, integrity: release.integrity }, incomplete: read.incomplete };
}

/**
 * The family `id` at its latest release: the manifest's own entry when its version hasn't changed
 * (nothing is downloaded), else read from the release's tarball. A package that fails a check is
 * refused, with the reason.
 */
async function resolve(id: string, held: ManifestFamily | undefined, sources: Sources): Promise<Resolved> {
  try {
    const release = await sources.release(id);
    if (held?.version !== release.version) return await entryOf(id, release, sources);
    if (held.integrity !== release.integrity)
      throw new Error(`${id}: npm's hash for ${release.version} changed from the manifest's`);
    return { kind: "taken", entry: held, incomplete: [] };
  } catch (error) {
    return { kind: "refused", note: error instanceof Error ? error.message : String(error) };
  }
}

/** The open families, the most downloaded first. */
async function rankedByDownloads(sources: Sources): Promise<string[]> {
  const open = (await sources.listing()).filter(isOpen);
  const counts = await mapLimit(open, LANES, async ({ id }) => ({ id, downloads: await sources.downloads(id) }));
  return counts.sort((a, b) => b.downloads - a.downloads || a.id.localeCompare(b.id)).map(({ id }) => id);
}

/** What changed from `before` to `after`, one line per family: added, removed, or moved to a new version. */
export function changesBetween(before: Manifest, after: Manifest): string[] {
  const inBefore = new Map(before.families.map((family) => [family.id, family]));
  const inAfter = new Map(after.families.map((family) => [family.id, family]));
  const added = after.families
    .filter((family) => !inBefore.has(family.id))
    .map((family) => `added ${family.id} ${family.version}`);
  const removed = before.families
    .filter((family) => !inAfter.has(family.id))
    .map((family) => `removed ${family.id} ${family.version}`);
  const moved = after.families.flatMap((family) => {
    const old = inBefore.get(family.id);
    return old !== undefined && old.version !== family.version
      ? [`updated ${family.id} ${old.version} to ${family.version}`]
      : [];
  });
  return [...added, ...removed, ...moved];
}

/**
 * The manifest of the `cut` most downloaded open families. A family whose latest package fails a
 * check (its licence, its hash, no complete face) is left out with a note, and the next in rank
 * takes its place. Notes come in rank order.
 */
export async function plan(previous: Manifest, sources: Sources, cut = CUT): Promise<Plan> {
  const ranked = await rankedByDownloads(sources);
  const held = new Map(previous.families.map((family) => [family.id, family]));
  const families: ManifestFamily[] = [];
  const notes: string[] = [];
  // In slices of what is still missing, so a refusal costs only the next few in rank, not the whole list.
  let from = 0;
  while (families.length < cut && from < ranked.length) {
    const slice = ranked.slice(from, from + (cut - families.length));
    from += slice.length;
    for (const result of await mapLimit(slice, LANES, (id) => resolve(id, held.get(id), sources))) {
      if (result.kind === "refused") {
        notes.push(result.note);
        continue;
      }
      families.push(result.entry);
      if (result.incomplete.length > 0) {
        notes.push(`${result.entry.id}: left out ${result.incomplete.join(", ")}, which lack a file in some subset`);
      }
    }
  }
  if (families.length < cut)
    notes.push(`only ${families.length} of ${cut} families passed (${OPEN_LICENCES.join(" or ")} only)`);
  return { manifest: { families }, notes };
}
