// The weekly plan: the most popular open families, at their latest versions, as a new manifest. A
// family keeps its entry while its version is unchanged, so only a changed package is downloaded.
// Popularity is the package's downloads over the last month; the owner chose the cut on 2026-12-12.
import { OPEN_LICENCES } from "@laminapdf/fonts/open";
import type { Manifest, ManifestFamily } from "./manifest.ts";
import { checkIntegrity, readFamily } from "./package.ts";
import { isOpen, mapLimit, type Sources } from "./registry.ts";
import { readTarball } from "./tarball.ts";

/** The families the mirror holds: the owner's cut. */
export const CUT = 250;

/** How many requests to the same host are open at once: npm answers 429 to more. */
const LANES = 4;

/** What the plan made, and what it did about each family it passed over. */
export interface Plan {
  readonly manifest: Manifest;
  /** One line each: a family skipped, a face left out. */
  readonly notes: readonly string[];
}

/** A family's entry at `release`, read from its tarball. */
async function entryOf(id: string, release: Awaited<ReturnType<Sources["release"]>>, sources: Sources) {
  const tarball = await sources.tarball(release);
  checkIntegrity(id, tarball, release.integrity);
  const read = readFamily(id, readTarball(tarball));
  const entry: ManifestFamily = { ...read.facts, integrity: release.integrity };
  return { entry, incomplete: read.incomplete };
}

/** What changed from `before` to `after`, one line per family: added, removed, or moved to a new version. */
export function changesBetween(before: Manifest, after: Manifest): string[] {
  const was = new Map(before.families.map((family) => [family.id, family]));
  const is = new Map(after.families.map((family) => [family.id, family]));
  const added = after.families
    .filter((family) => !was.has(family.id))
    .map((family) => `added ${family.id} ${family.version}`);
  const removed = before.families
    .filter((family) => !is.has(family.id))
    .map((family) => `removed ${family.id} ${family.version}`);
  const moved = after.families.flatMap((family) => {
    const old = was.get(family.id);
    return old !== undefined && old.version !== family.version
      ? [`updated ${family.id} ${old.version} to ${family.version}`]
      : [];
  });
  return [...added, ...removed, ...moved];
}

/**
 * The manifest of the `cut` most downloaded open families. A family whose latest package fails a
 * check (its licence, its hash, no complete face) is left out with a note, and the next in rank
 * takes its place.
 */
export async function plan(previous: Manifest, sources: Sources, cut = CUT): Promise<Plan> {
  const open = (await sources.listing()).filter(isOpen);
  const counts = await mapLimit(open, LANES, async (listing) => ({
    listing,
    downloads: await sources.downloads(listing.id),
  }));
  const ranked = counts.sort((a, b) => b.downloads - a.downloads || a.listing.id.localeCompare(b.listing.id));
  const before = new Map(previous.families.map((family) => [family.id, family]));
  const families: ManifestFamily[] = [];
  const notes: string[] = [];
  // In slices of what is still missing, so a refusal costs only the next few in rank, not the whole list.
  let from = 0;
  while (families.length < cut && from < ranked.length) {
    const slice = ranked.slice(from, from + (cut - families.length));
    from += slice.length;
    const done = await mapLimit(slice, LANES, async ({ listing }) => {
      try {
        const release = await sources.release(listing.id);
        const held = before.get(listing.id);
        if (held?.version === release.version) {
          if (held.integrity !== release.integrity) {
            throw new Error(`${listing.id}: npm's hash for ${release.version} changed from the manifest's`);
          }
          return { entry: held, incomplete: [] as string[] };
        }
        return await entryOf(listing.id, release, sources);
      } catch (error) {
        notes.push(error instanceof Error ? error.message : String(error));
        return undefined;
      }
    });
    for (const result of done) {
      if (result === undefined) continue;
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
