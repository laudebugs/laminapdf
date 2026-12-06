// Pictures for Edit mode (Paper A02): reading a file the picker, a drop or a paste gave, and the
// size it is placed at. The core takes JPEG and PNG only, so a picture of another kind the browser
// or the OS can decode (GIF, WebP, BMP, TIFF, AVIF; HEIC on macOS) is converted to PNG here, at the
// edge; one nothing here can decode is named to the person, not dropped.

import { imageType } from "@laminapdf/comment/image-type";
import { MARGIN } from "./geometry.ts";

/** A picture read from a file. */
export interface ReadImage {
  readonly name: string;
  readonly bytes: Uint8Array;
  readonly type: "image/png" | "image/jpeg";
  /** Its size in pixels. */
  readonly width: number;
  readonly height: number;
}

/** CSS pixels to points: a picture 96 px wide is 72 pt wide. */
const POINTS_PER_PIXEL = 0.75;

/**
 * Reads `file` as a picture: a JPEG or PNG as it is, another kind the browser can decode converted
 * to PNG. Undefined when nothing here can decode it.
 */
export async function readImage(file: {
  readonly name: string;
  arrayBuffer(): Promise<ArrayBuffer>;
}): Promise<ReadImage | undefined> {
  const bytes = new Uint8Array(await file.arrayBuffer());
  const type = imageType(bytes);
  let bitmap: ImageBitmap;
  try {
    bitmap = await createImageBitmap(new Blob([bytes], type === undefined ? {} : { type }));
  } catch {
    return undefined;
  }
  try {
    const size = { width: bitmap.width, height: bitmap.height };
    if (type !== undefined) return { name: file.name, bytes, type, ...size };
    const png = await pngOf(bitmap);
    return png === undefined ? undefined : { name: file.name, bytes: png, type: "image/png", ...size };
  } finally {
    bitmap.close();
  }
}

/** `bitmap` drawn and written as PNG; undefined where the browser has no canvas to do it. */
async function pngOf(bitmap: ImageBitmap): Promise<Uint8Array | undefined> {
  if (typeof OffscreenCanvas === "undefined" || bitmap.width === 0 || bitmap.height === 0) return undefined;
  try {
    const canvas = new OffscreenCanvas(bitmap.width, bitmap.height);
    const context = canvas.getContext("2d");
    if (context === null) return undefined;
    context.drawImage(bitmap, 0, 0);
    const blob = await canvas.convertToBlob({ type: "image/png" });
    return new Uint8Array(await blob.arrayBuffer());
  } catch {
    return undefined;
  }
}

/**
 * The size, in points, to place `image` at on a page `page` wide and high: its own size in CSS
 * pixels, scaled down to fit between the margins when it is bigger, which `smaller` says.
 */
export function fittedSize(
  image: { readonly width: number; readonly height: number },
  page: { readonly width: number; readonly height: number },
): { readonly width: number; readonly height: number; readonly smaller: boolean } {
  const width = image.width * POINTS_PER_PIXEL;
  const height = image.height * POINTS_PER_PIXEL;
  const room = { width: Math.max(page.width - 2 * MARGIN, 1), height: Math.max(page.height - 2 * MARGIN, 1) };
  const scale = Math.min(1, room.width / width, room.height / height);
  return { width: width * scale, height: height * scale, smaller: scale < 1 };
}

/** The name of a file without its extension: a picture's first alternative text. */
export function stemOf(name: string): string {
  return name.replace(/\.[^.]*$/, "");
}
