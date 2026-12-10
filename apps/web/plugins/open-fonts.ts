// The open-fonts mirror (issue #1081): the WOFF files of the pinned Fontsource packages
// in package.json's devDependencies, copied onto the reader's own origin, and an index of their
// families. The edit-text inspector offers a file's open-source font whole from here, so the reader
// never calls Fontsource or a CDN: only the font's name and style, in the files' paths, reach our
// server.
//
// pnpm checks each package's tarball against the lockfile's integrity hash when it installs it;
// this copies the files unchanged, so the served bytes are Fontsource's. A package whose licence
// isn't open (OFL-1.1 or Apache-2.0) or that reserves a font name fails the build: the reader
// embeds a subset of the font in the files people save, and a reserved name would forbid that.

import { readFile } from "node:fs/promises";
import { createRequire } from "node:module";
import { dirname, join } from "node:path";
import {
  faceKey,
  OPEN_FONTS_INDEX,
  OPEN_LICENCES,
  type OpenFace,
  type OpenFamily,
  type OpenFontIndex,
  openFontFile,
} from "@laminapdf/fonts/open";
import type { Plugin } from "vite";

/** What a Fontsource package's metadata.json says of its family. */
interface FontsourceMetadata {
  readonly id: string;
  readonly family: string;
  readonly subsets: readonly string[];
  readonly weights: readonly number[];
  readonly styles: readonly ("normal" | "italic")[];
  readonly license: { readonly type: string };
}

/** One family's files, read from its package. */
interface MirroredFamily {
  readonly entry: OpenFamily;
  /** Each file's path in the build, by its path in the package. */
  readonly files: ReadonlyMap<string, string>;
}

const require = createRequire(import.meta.url);

/** The Fontsource packages package.json lists. */
async function fontsourcePackages(): Promise<string[]> {
  const manifest = JSON.parse(await readFile(new URL("../package.json", import.meta.url), "utf8")) as {
    devDependencies: Record<string, string>;
  };
  return Object.keys(manifest.devDependencies).filter((name) => name.startsWith("@fontsource/"));
}

/**
 * Whether an OFL licence reserves a font name. The names follow the copyright lines, before the
 * licence's own text, which defines the term and so names it too: any mention there counts,
 * however it is spelled or broken across lines.
 */
export function reservesAName(licence: string): boolean {
  const header = licence.split("This Font Software is licensed under")[0] ?? licence;
  return /reserved\s+font\s+names?/i.test(header);
}

/**
 * Reads the family that package `name` holds, and checks it has an open licence with no reserved
 * font name. Its metadata lists the faces and subsets; a file it lists that the package lacks
 * fails the copy.
 *
 * @throws when the package fails a check, naming it.
 */
async function readFamily(name: string): Promise<MirroredFamily> {
  const root = dirname(require.resolve(`${name}/package.json`));
  const { version } = JSON.parse(await readFile(join(root, "package.json"), "utf8")) as { version: string };
  const metadata = JSON.parse(await readFile(join(root, "metadata.json"), "utf8")) as FontsourceMetadata;
  const licence = metadata.license.type;
  if (!OPEN_LICENCES.some((open) => open === licence))
    throw new Error(`${name}: its licence, ${licence}, isn't one the mirror takes`);
  if (reservesAName(await readFile(join(root, "LICENSE"), "utf8"))) {
    throw new Error(`${name}: its licence reserves a font name, so a subset of it can't keep its name`);
  }
  const folder = `open-fonts/${metadata.id}-${version}/`;
  const faces: OpenFace[] = metadata.weights.flatMap((weight) => metadata.styles.map((style) => ({ weight, style })));
  const files = new Map<string, string>([[join(root, "LICENSE"), `${folder}LICENSE.txt`]]);
  for (const subset of metadata.subsets) {
    for (const face of faces) {
      const file = openFontFile(metadata.id, subset, face);
      files.set(join(root, "files", file), `${folder}${file}`);
    }
  }
  return {
    entry: {
      id: metadata.id,
      family: metadata.family,
      licence,
      folder,
      faces: faces.map(faceKey),
      subsets: metadata.subsets,
    },
    files,
  };
}

/** Every family, in the order package.json lists them. */
async function readFamilies(): Promise<MirroredFamily[]> {
  return Promise.all((await fontsourcePackages()).map(readFamily));
}

/** The index the reader fetches. */
function indexOf(families: readonly MirroredFamily[]): OpenFontIndex {
  return { families: families.map((family) => family.entry) };
}

/** Writes the mirror into the build, and serves it while developing. */
export function openFonts(): Plugin {
  return {
    name: "lamina-open-fonts",
    configureServer(server) {
      const ready = readFamilies().then((families) => {
        const byPath = new Map(families.flatMap((family) => [...family.files].map(([from, to]) => [`/${to}`, from])));
        return { index: JSON.stringify(indexOf(families)), byPath };
      });
      server.middlewares.use((req, res, next) => {
        const path = req.url?.split("?")[0] ?? "";
        if (path !== `/${OPEN_FONTS_INDEX}` && !path.startsWith("/open-fonts/")) return next();
        ready
          .then(async ({ index, byPath }) => {
            if (path === `/${OPEN_FONTS_INDEX}`) {
              res.setHeader("Content-Type", "application/json");
              res.end(index);
              return;
            }
            const from = byPath.get(path);
            if (from === undefined) return next();
            res.setHeader("Content-Type", path.endsWith(".woff") ? "font/woff" : "text/plain");
            res.end(await readFile(from));
          })
          .catch(next);
      });
    },
    async generateBundle() {
      const families = await readFamilies();
      for (const family of families) {
        for (const [from, to] of family.files) {
          this.emitFile({ type: "asset", fileName: to, source: await readFile(from) });
        }
      }
      this.emitFile({ type: "asset", fileName: OPEN_FONTS_INDEX, source: `${JSON.stringify(indexOf(families))}\n` });
    },
  };
}
