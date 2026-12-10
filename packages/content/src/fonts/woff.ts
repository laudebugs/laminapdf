// A WOFF 1.0 file back to the TrueType or OpenType font it wraps (W3C WOFF File Format 1.0, §3–§5):
// the open-fonts mirror serves Fontsource's WOFF files unchanged, and the core reads only sfnt
// fonts. Each table is stored zlib-compressed unless that made it no smaller, so unwrapping is a
// new sfnt header and table directory, and each table inflated and padded to four bytes.

const WOFF_SIGNATURE = 0x774f4646;
const WOFF_HEADER_BYTES = 44;
const WOFF_ENTRY_BYTES = 20;
const SFNT_HEADER_BYTES = 12;
const SFNT_ENTRY_BYTES = 16;

/** One table of a WOFF file, where it is stored and what it was. */
interface WoffTable {
  readonly tag: number;
  readonly offset: number;
  readonly storedLength: number;
  readonly length: number;
  readonly checksum: number;
}

/** `bytes` inflated with zlib (RFC 1950), as WOFF compresses its tables. */
async function inflate(bytes: Uint8Array): Promise<Uint8Array> {
  const stream = new Blob([bytes as Uint8Array<ArrayBuffer>]).stream().pipeThrough(new DecompressionStream("deflate"));
  return new Uint8Array(await new Response(stream).arrayBuffer());
}

/** The largest power of two not above `n`, as the sfnt header's search fields need. */
function floorPowerOfTwo(n: number): number {
  return 2 ** Math.floor(Math.log2(n));
}

/**
 * The sfnt font `woff` wraps.
 *
 * @throws when `woff` isn't a WOFF 1.0 file, or a table is cut short or inflates to the wrong length.
 */
export async function sfntFromWoff(woff: Uint8Array): Promise<Uint8Array> {
  const view = new DataView(woff.buffer, woff.byteOffset, woff.byteLength);
  if (woff.length < WOFF_HEADER_BYTES || view.getUint32(0) !== WOFF_SIGNATURE) throw new Error("not a WOFF file");
  const flavor = view.getUint32(4);
  const count = view.getUint16(12);
  const tables: WoffTable[] = [];
  for (let i = 0; i < count; i++) {
    const at = WOFF_HEADER_BYTES + WOFF_ENTRY_BYTES * i;
    const table = {
      tag: view.getUint32(at),
      offset: view.getUint32(at + 4),
      storedLength: view.getUint32(at + 8),
      length: view.getUint32(at + 12),
      checksum: view.getUint32(at + 16),
    };
    if (table.offset + table.storedLength > woff.length) throw new Error("a WOFF table runs past the file's end");
    tables.push(table);
  }
  const datas = await Promise.all(
    tables.map(async (table) => {
      const stored = woff.subarray(table.offset, table.offset + table.storedLength);
      const data = table.storedLength < table.length ? await inflate(stored) : stored;
      if (data.length !== table.length) throw new Error("a WOFF table inflated to the wrong length");
      return data;
    }),
  );

  const directoryEnd = SFNT_HEADER_BYTES + SFNT_ENTRY_BYTES * count;
  const padded = (length: number) => (length + 3) & ~3;
  const size = datas.reduce((total, data) => total + padded(data.length), directoryEnd);
  const sfnt = new Uint8Array(size);
  const out = new DataView(sfnt.buffer);
  const searchRange = floorPowerOfTwo(count) * SFNT_ENTRY_BYTES;
  out.setUint32(0, flavor);
  out.setUint16(4, count);
  out.setUint16(6, searchRange);
  out.setUint16(8, Math.log2(searchRange / SFNT_ENTRY_BYTES));
  out.setUint16(10, count * SFNT_ENTRY_BYTES - searchRange);
  let offset = directoryEnd;
  tables.forEach((table, i) => {
    const data = datas[i] ?? new Uint8Array();
    const at = SFNT_HEADER_BYTES + SFNT_ENTRY_BYTES * i;
    out.setUint32(at, table.tag);
    out.setUint32(at + 4, table.checksum);
    out.setUint32(at + 8, offset);
    out.setUint32(at + 12, table.length);
    sfnt.set(data, offset);
    offset += padded(data.length);
  });
  return sfnt;
}
