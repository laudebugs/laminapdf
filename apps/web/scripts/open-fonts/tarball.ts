// Reads an npm package's tarball: a gzipped tar whose every path starts with one folder (`package/`).
// Only regular files are returned; the first path segment is dropped. Nothing is written to disk.
import { gunzipSync } from "node:zlib";

const BLOCK = 512;

/** The text in `header[from, from + length)`, up to its first NUL. */
function field(header: Uint8Array, from: number, length: number): string {
  const bytes = header.subarray(from, from + length);
  const end = bytes.indexOf(0);
  return new TextDecoder().decode(end === -1 ? bytes : bytes.subarray(0, end));
}

/** One entry's header: its path, its type and the size of the data after it. */
function headerOf(block: Uint8Array): { name: string; type: string; size: number } {
  const prefix = field(block, 345, 155);
  const name = prefix === "" ? field(block, 0, 100) : `${prefix}/${field(block, 0, 100)}`;
  return {
    name,
    type: String.fromCharCode(block[156] ?? 0),
    size: Number.parseInt(field(block, 124, 12).trim() || "0", 8),
  };
}

/** `name` without its first segment, the package's folder. @throws when it leaves the package. */
function insidePackage(name: string): string {
  const [, ...path] = name.split("/");
  if (name.startsWith("/") || path.includes(".."))
    throw new Error(`the tarball has a path outside the package: ${name}`);
  return path.join("/");
}

/**
 * The files of `tarball`, by their path inside the package (`package.json`, `files/inter-latin-400-normal.woff`).
 *
 * PAX extended headers are skipped, so a path longer than the ustar header holds comes back
 * truncated: a Fontsource file with one is then missing, and the package fails its checks by name.
 *
 * @throws when the archive is cut short, or a path leaves the package (an absolute path or a `..`).
 */
export function readTarball(tarball: Uint8Array): Map<string, Uint8Array> {
  const tar = gunzipSync(tarball);
  const files = new Map<string, Uint8Array>();
  let at = 0;
  while (at + BLOCK <= tar.length) {
    const block = tar.subarray(at, at + BLOCK);
    if (block.every((byte) => byte === 0)) break;
    const { name, type, size } = headerOf(block);
    const start = at + BLOCK;
    if (start + size > tar.length) throw new Error(`the tarball is cut short in ${name}`);
    if (type === "0" || type === "\0") files.set(insidePackage(name), tar.slice(start, start + size));
    at = start + Math.ceil(size / BLOCK) * BLOCK;
  }
  return files;
}
