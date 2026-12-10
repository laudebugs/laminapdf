// A file's open-source fonts (issue #1081). Most PDFs hold their fonts as subsets, only the
// letters their pages show, so a new letter typed into such text has no glyph. When the font is
// open source, the reader can get it whole from the open-fonts mirror on its own origin
// (`@laminapdf/fonts/open`): this reads a family and face from a font's PDF name, matches it
// against the mirror's index, and fetches the face's files when the person asks. The fetched files
// join the registry, and the fallback chain puts them first for text set in that font: the core
// sees a font of the same PostScript name and adds a new subset of it to the file.

import {
  faceKey,
  OPEN_FONTS_INDEX,
  type OpenFace,
  type OpenFamily,
  type OpenFontIndex,
  openFontFile,
} from "@laminapdf/fonts/open";
import type { FontRegistry } from "./registry.ts";
import { readFont } from "./sfnt.ts";
import { sfntFromWoff } from "./woff.ts";

/** A font's PDF name read as a family and a face. */
export interface FontNameParts {
  /** The family as the name spells it, without the subset tag or the style: `NotoSans`. */
  readonly family: string;
  readonly face: OpenFace;
}

/** A font of the file that the mirror has. */
export interface OpenMatch {
  readonly family: OpenFamily;
  readonly face: OpenFace;
}

/** Where getting a face stands. */
export type OpenFontState =
  | { readonly kind: "getting"; readonly done: number; readonly total: number }
  | { readonly kind: "ready" }
  | { readonly kind: "failed" };

/** A subset font's tag: six capital letters and a plus, before its name (ISO 32000-2 §9.9.2). */
const SUBSET_TAG = /^[A-Z]{6}\+/;

/** The weights a style suffix names, by the suffix in lower case without punctuation. */
const WEIGHTS: Readonly<Record<string, number>> = {
  "": 400,
  regular: 400,
  normal: 400,
  book: 400,
  roman: 400,
  thin: 100,
  hairline: 100,
  extralight: 200,
  ultralight: 200,
  light: 300,
  medium: 500,
  semibold: 600,
  demibold: 600,
  bold: 700,
  extrabold: 800,
  ultrabold: 800,
  black: 900,
  heavy: 900,
};

/** The endings that make a face italic: `BoldItalic`, `LightOblique`, and `It` as in `BoldIt`. */
const ITALIC_ENDINGS = ["italic", "oblique", "it"] as const;

/** `text` in lower case with only its letters and digits: what font names are compared by. */
function comparable(text: string): string {
  return text.toLowerCase().replace(/[^a-z0-9]/g, "");
}

/** Whether `name` is a subset's: whether the file holds only the letters its pages show. */
export function isSubsetFont(name: string): boolean {
  return SUBSET_TAG.test(name);
}

/** The face a style suffix names (`SemiBoldItalic`, `Bold`, `It`, the empty string), or undefined for one it doesn't know. */
function faceOf(style: string): OpenFace | undefined {
  let rest = comparable(style);
  let italic = false;
  for (const ending of ITALIC_ENDINGS) {
    if (rest.endsWith(ending)) {
      rest = rest.slice(0, -ending.length);
      italic = true;
      break;
    }
  }
  const weight = WEIGHTS[rest];
  return weight === undefined ? undefined : { weight, style: italic ? "italic" : "normal" };
}

/**
 * A font's PDF name read as a family and a face: `ABCDEF+Inter-SemiBoldItalic` is Inter at 600,
 * italic; `Roboto,Bold` is Roboto at 700; `Lato` is Lato at 400. A style it doesn't know
 * (`Inter-DisplayBold`) gives undefined: the match is conservative, so it never offers the wrong face.
 */
export function parseFontName(name: string): FontNameParts | undefined {
  const plain = name.replace(SUBSET_TAG, "");
  const split = /[-,]/.exec(plain);
  const family = split === null ? plain : plain.slice(0, split.index);
  const face = faceOf(split === null ? "" : plain.slice(split.index + 1));
  if (family === "" || face === undefined) return undefined;
  return { family, face };
}

/** The family and face of the mirror that the font called `name` is, if it has one. */
export function matchOpenFont(index: OpenFontIndex, name: string): OpenMatch | undefined {
  const parts = parseFontName(name);
  if (parts === undefined) return undefined;
  const wanted = comparable(parts.family);
  const family = index.families.find((f) => comparable(f.family) === wanted);
  if (family === undefined || !family.faces.includes(faceKey(parts.face))) return undefined;
  return { family, face: parts.face };
}

/** The key a face's state and its registry ids are kept under. */
export function openFontKey(match: OpenMatch): string {
  return `${match.family.id}:${faceKey(match.face)}`;
}

/** Reads a URL's bytes, until `signal` aborts, if one is given: `fetch` unless a test says otherwise. */
export type OpenFontFetch = (url: string, signal?: AbortSignal) => Promise<Uint8Array>;

async function fetchBytes(url: string, signal?: AbortSignal): Promise<Uint8Array> {
  const answer = await fetch(url, { signal: signal ?? null });
  if (!answer.ok) throw new Error(`${url} answered ${answer.status}`);
  return new Uint8Array(await answer.arrayBuffer());
}

/** The open fonts of a session: the mirror's index, and each face asked for, fetched once. */
export class OpenFonts {
  readonly #registry: FontRegistry;
  readonly #base: string;
  readonly #fetch: OpenFontFetch;
  #index: OpenFontIndex | undefined;
  #loading: Promise<OpenFontIndex | undefined> | undefined;
  readonly #states = new Map<string, OpenFontState>();
  readonly #ids = new Map<string, readonly string[]>();
  readonly #aborts = new Map<string, AbortController>();

  /** @param base the app's address, which the mirror's index and files are relative to. */
  constructor(registry: FontRegistry, base: string, fetchFile: OpenFontFetch = fetchBytes) {
    this.#registry = registry;
    this.#base = base;
    this.#fetch = fetchFile;
  }

  /**
   * Fetches the mirror's index, once: it lists family names only, so it says nothing of the file.
   * A failed fetch is tried again next time; until then no font is offered.
   */
  load(): Promise<OpenFontIndex | undefined> {
    this.#loading ??= this.#readIndex();
    return this.#loading;
  }

  async #readIndex(): Promise<OpenFontIndex | undefined> {
    try {
      const bytes = await this.#fetch(new URL(OPEN_FONTS_INDEX, this.#base).href);
      this.#index = JSON.parse(new TextDecoder().decode(bytes)) as OpenFontIndex;
      return this.#index;
    } catch (error) {
      // A fetch that failed, or an index that isn't JSON: the next load tries again.
      console.warn("The open fonts' index didn't load", error);
      this.#loading = undefined;
      return undefined;
    }
  }

  /** Whether the index has loaded. */
  get indexed(): boolean {
    return this.#index !== undefined;
  }

  /** The mirror's font the font called `name` is, once the index has loaded. */
  match(name: string): OpenMatch | undefined {
    return this.#index === undefined ? undefined : matchOpenFont(this.#index, name);
  }

  /** Where getting `match` stands, or undefined before it was asked for. */
  state(match: OpenMatch): OpenFontState | undefined {
    return this.#states.get(openFontKey(match));
  }

  /** The registry ids of the face the font called `name` is, once fetched: the fallback chain puts them first. */
  idsFor(name: string): readonly string[] {
    const match = this.match(name);
    return match === undefined ? [] : (this.#ids.get(openFontKey(match)) ?? []);
  }

  /**
   * Fetches every file of `match`'s face, one per subset, and adds them to the registry. Only the
   * family's name and the face, in the files' paths, are sent. `progress` hears each file arrive.
   * Cancelling, or a failed fetch, leaves nothing added.
   */
  async download(match: OpenMatch, progress: () => void): Promise<void> {
    const key = openFontKey(match);
    if (this.#states.get(key)?.kind === "ready" || this.#aborts.has(key)) return;
    const abort = new AbortController();
    this.#aborts.set(key, abort);
    const subsets = match.family.subsets;
    let done = 0;
    this.#states.set(key, { kind: "getting", done, total: subsets.length });
    progress();
    try {
      const files = await Promise.all(
        subsets.map(async (subset) => {
          const file = openFontFile(match.family.id, subset, match.face);
          const woff = await this.#fetch(new URL(`${match.family.folder}${file}`, this.#base).href, abort.signal);
          const bytes = await sfntFromWoff(woff);
          const facts = readFont(bytes);
          if (typeof facts === "string") throw new Error(`${file} isn't a font the reader can use: ${facts}`);
          done += 1;
          if (!abort.signal.aborted) {
            this.#states.set(key, { kind: "getting", done, total: subsets.length });
            progress();
          }
          return { bytes, coverage: facts.coverage };
        }),
      );
      if (abort.signal.aborted) return;
      this.#ids.set(key, this.#registry.addOpen(match.family.family, files));
      this.#states.set(key, { kind: "ready" });
    } catch (error) {
      // Cancelled: cancel already put the offer back.
      if (this.#aborts.get(key) !== abort) return;
      // One file failed: the others' fetches stop too.
      abort.abort();
      console.warn(`Getting ${match.family.family} failed`, error);
      this.#states.set(key, { kind: "failed" });
    } finally {
      if (this.#aborts.get(key) === abort) this.#aborts.delete(key);
    }
  }

  /** Stops getting `match`: what arrived is dropped, and the offer stands again. */
  cancel(match: OpenMatch): void {
    const key = openFontKey(match);
    this.#aborts.get(key)?.abort();
    this.#aborts.delete(key);
    this.#states.delete(key);
  }
}
