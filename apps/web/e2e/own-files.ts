// The files the reader may ask its own origin for (ADR 0011 §3, guarantee 6): those of the build
// (`dist/`, the shell at `/` included) and the open-fonts mirror's, which the Worker serves from its
// bucket: the index, and each file of a folder the index lists. Used to check every request a page
// makes to its origin.
import { readdirSync } from "node:fs";
import { relative } from "node:path";
import { fileURLToPath } from "node:url";
import { getLocal } from "@laminapdf/test-utils/wrangler-dev";

const DIST = fileURLToPath(new URL("../dist/", import.meta.url));

/** Every file under `folder`, as paths from the build's root: `/assets/index-abc.js`. */
function builtFiles(folder: string): string[] {
  return readdirSync(folder, { withFileTypes: true }).flatMap((entry) => {
    const path = `${folder}${entry.name}`;
    return entry.isDirectory() ? builtFiles(`${path}/`) : [`/${relative(DIST, path)}`];
  });
}

/** The mirror's files the index at `origin` lists: each face's file in each subset, and the licence. */
async function mirrorFiles(origin: string, ca: string): Promise<string[]> {
  const response = await getLocal(new URL("/open-fonts.json", origin), ca);
  const index = (await response.json()) as {
    families: { id: string; folder: string; faces: string[]; subsets: string[] }[];
  };
  return [
    "/open-fonts.json",
    ...index.families.flatMap((family) => [
      `/${family.folder}LICENSE.txt`,
      ...family.faces.flatMap((face) =>
        family.subsets.map((subset) => `/${family.folder}${family.id}-${subset}-${face}.woff`),
      ),
    ]),
  ];
}

/** Whether a request's URL, at the reader's origin, is for a file it may ask for: one of the build's or the mirror's, with no query. */
export type OwnFile = (url: URL) => boolean;

/** The reader's files at `origin`, whose server holds the mirror the tests seeded. */
export async function ownFiles(origin: string, ca: string): Promise<OwnFile> {
  const allowed = new Set(["/", ...builtFiles(DIST), ...(await mirrorFiles(origin, ca))]);
  return (url) => url.search === "" && allowed.has(url.pathname);
}
