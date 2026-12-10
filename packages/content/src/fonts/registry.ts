// The fonts a reader session can set added text in (owner's decision, issue #532): the standard 14
// families, which need no bytes; the fonts the app bundles, fetched from its own origin when the
// font picker opens and kept by the service worker; font files the user adds; and, on the desktop,
// fonts on the computer the user picks, read when picked; and a file's open-source fonts, got whole
// from the open-fonts mirror when the person asks (`open-fonts.ts`). The core embeds whatever bytes it is
// given, so this only names the fonts, holds the bytes, and refuses a file the core would refuse,
// early and in words.

import { PDF_FONTS, type PdfFont } from "@laminapdf/fonts/pdf";
import { type CodePoints, parseRange } from "./ranges.ts";
import { readFont } from "./sfnt.ts";

/** Where a font comes from. */
type FontSource = "standard" | "bundled" | "added" | "system" | "open";

/** A font the picker offers. */
export interface FontChoice {
  /** What ops name it by: `helvetica`, `times` or `courier` for the standard fonts. */
  readonly id: string;
  /** The name the picker shows. */
  readonly family: string;
  readonly source: FontSource;
  /** The characters it has; the standard fonts have what `WinAnsiEncoding` encodes. */
  readonly coverage: CodePoints;
  /** What fetching it downloads, in bytes: a bundled font only. The picker names a large one first. */
  readonly bytes?: number;
  /** Whether a fallback is tried before the others: `PdfFont.preferred` says why. */
  readonly preferred: boolean;
  /** Left out of the font selects: `PdfFont.fallbackOnly` says why. */
  readonly fallbackOnly?: boolean;
}

/** What `WinAnsiEncoding` encodes, which Helvetica, Times and Courier draw (ISO 32000-2 Annex D). */
const WIN_ANSI = parseRange(
  "U+0020-007E,U+00A0-00FF,U+0152-0153,U+0160-0161,U+0178,U+017D-017E,U+0192,U+02C6,U+02DC,U+2013-2014,U+2018-201A,U+201C-201E,U+2020-2022,U+2026,U+2030,U+2039-203A,U+20AC,U+2122",
);

/** The standard fonts: no bytes, in every module that lays out text boxes. */
export const STANDARD_FONTS: readonly FontChoice[] = [
  { id: "helvetica", family: "Helvetica", source: "standard", coverage: WIN_ANSI, preferred: false },
  { id: "times", family: "Times", source: "standard", coverage: WIN_ANSI, preferred: false },
  { id: "courier", family: "Courier", source: "standard", coverage: WIN_ANSI, preferred: false },
];

/** Why a font file was refused. */
export type FontFileProblem =
  | "empty"
  | "damaged"
  | "web-font"
  | "unknown-format"
  /** Its licence forbids embedding it (`OS/2` `fsType`); the core refuses it too, with `content-font-not-embeddable`. */
  | "not-embeddable"
  | "too-big";

/** The largest font file taken, in bytes: a font with every script is about 25 MB. */
export const MAX_FONT_BYTES = 32 * 1024 * 1024;

/** A refused font file. */
export class FontFileError extends Error {
  readonly problem: FontFileProblem;

  constructor(problem: FontFileProblem, file: string) {
    super(`${file} can't be used as a font: ${problem}`);
    this.name = "FontFileError";
    this.problem = problem;
  }
}

/** Fetches a bundled font's file: `fetch` unless a test says otherwise. */
export type FontFetch = (href: string) => Promise<Uint8Array>;

async function fetchFont(href: string): Promise<Uint8Array> {
  const answer = await fetch(href);
  if (!answer.ok) throw new Error(`the bundled font ${href} answered ${answer.status}`);
  return new Uint8Array(await answer.arrayBuffer());
}

/** What a session knows of its fonts. */
export class FontRegistry {
  readonly #bundled: readonly (FontChoice & { readonly href: string })[];
  readonly #fetch: FontFetch;
  readonly #added = new Map<string, { readonly choice: FontChoice; readonly bytes: Uint8Array }>();
  readonly #fetched = new Map<string, Promise<Uint8Array>>();
  #sequence = 0;
  /** What `list()`, `get` and `selectable()` answer: made again when a font comes or goes (`#rebuildList`). */
  #list: readonly FontChoice[] = [];
  #byId = new Map<string, FontChoice>();
  #selectable: readonly FontChoice[] = [];
  #version = 0;

  constructor(options: { readonly bundled?: readonly PdfFont[]; readonly fetch?: FontFetch } = {}) {
    this.#bundled = (options.bundled ?? PDF_FONTS).map((font) => ({
      id: font.id,
      family: font.family,
      source: "bundled",
      coverage: parseRange(font.coverage),
      bytes: font.bytes,
      preferred: font.preferred,
      ...(font.fallbackOnly ? { fallbackOnly: true } : {}),
      href: font.href,
    }));
    this.#fetch = options.fetch ?? fetchFont;
    this.#rebuildList();
  }

  /**
   * Counts the changes of what a font select shows: a font added or removed, a bundled font's
   * download started or failed. Whatever is made from the list is made again when it changes.
   */
  get version(): number {
    return this.#version;
  }

  /**
   * Every font, in order: standard, bundled, then the user's, oldest first. The fallback chain takes
   * them all; a font select takes `selectable`.
   */
  list(): readonly FontChoice[] {
    return this.#list;
  }

  /** The fonts a font select offers: all but the ones that only fill in for others. */
  selectable(): readonly FontChoice[] {
    return this.#selectable;
  }

  /**
   * The bundled fonts among `ids` not fetched yet, with their sizes: what the picker names, Noto
   * Sans Symbols 2 (about 660 KB) above all, before `bytes` downloads them.
   */
  toFetch(ids: readonly string[]): readonly FontChoice[] {
    return this.#bundled.filter((font) => ids.includes(font.id) && !this.#fetched.has(font.id));
  }

  /** The font named `id`. */
  get(id: string): FontChoice | undefined {
    return this.#byId.get(id);
  }

  /**
   * The bytes of font `id`: fetched from the app's own origin the first time for a bundled font
   * (a failed fetch is tried again next time), as added for the user's, and none for a standard
   * font, which needs none.
   *
   * @throws if the font is unknown or the fetch fails.
   */
  async bytes(id: string): Promise<Uint8Array | undefined> {
    if (STANDARD_FONTS.some((font) => font.id === id)) return undefined;
    const added = this.#added.get(id);
    if (added) return added.bytes;
    const bundled = this.#bundled.find((font) => font.id === id);
    if (!bundled) throw new Error(`no font ${id}`);
    let pending = this.#fetched.get(id);
    if (!pending) {
      pending = this.#fetch(bundled.href);
      this.#fetched.set(id, pending);
      this.#version += 1;
      pending.catch(() => {
        this.#fetched.delete(id);
        this.#version += 1;
      });
    }
    return pending;
  }

  /**
   * Adds a font file the user chose, or a font on the computer they picked (`source` "system"). A
   * TrueType or OpenType file is taken; a web font (WOFF, WOFF2), which the core can't read, and a
   * font whose licence forbids embedding are refused.
   *
   * @throws {FontFileError}
   */
  add(file: string, bytes: Uint8Array, source: "added" | "system" = "added"): FontChoice {
    if (bytes.length > MAX_FONT_BYTES) throw new FontFileError("too-big", file);
    const facts = readFont(bytes);
    if (typeof facts === "string") throw new FontFileError(facts, file);
    if (facts.restricted) throw new FontFileError("not-embeddable", file);
    this.#sequence += 1;
    const id = `added-${this.#sequence}`;
    const stem = file.replace(/\.[^.]*$/, "");
    const choice: FontChoice = {
      id,
      family: facts.family || stem || id,
      source,
      coverage: facts.coverage,
      preferred: true,
    };
    this.#added.set(id, { choice, bytes });
    this.#rebuildList();
    return choice;
  }

  /**
   * Adds the files of an open-source font got from the open-fonts mirror, one per subset of the
   * face, already checked by the mirror's build. They stand in for the file's own subset of that
   * font, so no font select lists them (`fallbackOnly`) and the fallback chain takes them only for
   * text set in that font. Returns their ids.
   */
  addOpen(family: string, files: readonly { readonly bytes: Uint8Array; readonly coverage: CodePoints }[]): string[] {
    const ids = files.map(({ bytes, coverage }) => {
      this.#sequence += 1;
      const id = `open-${this.#sequence}`;
      const choice: FontChoice = { id, family, source: "open", coverage, preferred: true, fallbackOnly: true };
      this.#added.set(id, { choice, bytes });
      return id;
    });
    this.#rebuildList();
    return ids;
  }

  /** Takes a font the user added off the list. */
  remove(id: string): void {
    if (this.#added.delete(id)) this.#rebuildList();
  }

  /** Makes `list()`, `selectable()` and the lookup by id again after a font came or went. */
  #rebuildList(): void {
    this.#list = [...STANDARD_FONTS, ...this.#bundled, ...[...this.#added.values()].map((a) => a.choice)];
    this.#byId = new Map(this.#list.map((font) => [font.id, font]));
    this.#selectable = this.#list.filter((font) => !font.fallbackOnly);
    this.#version += 1;
  }
}
