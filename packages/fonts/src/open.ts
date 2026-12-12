// The open-fonts mirror's shape (issue #1081): the font files of pinned Fontsource packages, served
// from the app's own origin, and an index of their families. The reader fetches the index, and a
// family's files only when the person asks for that font. The sync that fills the mirror's bucket
// (apps/web/scripts/open-fonts) writes what this module describes, and the reader
// (@laminapdf/content) reads it, so both name the files the same way.

/** The licences the mirror takes, as SPDX ids: those ADR 0019 allows for fonts. The sync refuses any other. */
export const OPEN_LICENCES = ["OFL-1.1", "Apache-2.0"] as const;

/** The index's path on the app's origin. */
export const OPEN_FONTS_INDEX = "open-fonts.json";

/** A face: its weight (100 to 900) and style, as Fontsource names its files. */
export interface OpenFace {
  readonly weight: number;
  readonly style: "normal" | "italic";
}

/** One family the mirror holds. */
export interface OpenFamily {
  /** Fontsource's id: `inter`, `noto-sans`. */
  readonly id: string;
  /** The family's name: `Inter`, `Noto Sans`. */
  readonly family: string;
  /** Its licence, an SPDX id: `OFL-1.1`. */
  readonly licence: string;
  /** The folder its files are in, relative to the index: `open-fonts/inter-5.3.0/`. */
  readonly folder: string;
  /** The faces it has, as `400-normal` or `700-italic`. */
  readonly faces: readonly string[];
  /** The subsets each face comes in, one file each: `latin`, `latin-ext`, `cyrillic`. */
  readonly subsets: readonly string[];
}

/** The index: every family, in the order the build lists them. */
export interface OpenFontIndex {
  readonly families: readonly OpenFamily[];
}

/** How a face is named in the index and in file names: `400-normal`. */
export function faceKey(face: OpenFace): string {
  return `${face.weight}-${face.style}`;
}

/** The name of a face's file for one subset, as Fontsource's packages name it: `inter-latin-400-normal.woff`. */
export function openFontFile(id: string, subset: string, face: OpenFace): string {
  return `${id}-${subset}-${faceKey(face)}.woff`;
}
