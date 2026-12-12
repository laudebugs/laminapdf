// The open-fonts sync (scripts/open-fonts): reading a package from its tarball, the checks that
// refuse one, the manifest, the weekly plan's choices, the upload's order, and the request signing.
import { gzipSync } from "node:zlib";
import { OPEN_FONTS_INDEX } from "@laminapdf/fonts/open";
import { describe, expect, it } from "vitest";
import { seed } from "../scripts/open-fonts/fixture.ts";
import {
  indexOf,
  type Manifest,
  type ManifestFamily,
  manifestProblems,
  parseManifest,
} from "../scripts/open-fonts/manifest.ts";
import { checkIntegrity, integrityOf, readFamily } from "../scripts/open-fonts/package.ts";
import { changesBetween, plan } from "../scripts/open-fonts/plan.ts";
import { type Listing, mapLimit, type Release, type Sources } from "../scripts/open-fonts/registry.ts";
import { type ObjectStore, sign } from "../scripts/open-fonts/s3.ts";
import { readTarball } from "../scripts/open-fonts/tarball.ts";
import { upload } from "../scripts/open-fonts/upload.ts";

const encode = (text: string) => new TextEncoder().encode(text);

/** A ustar header for a regular file `name` of `size` bytes. */
function header(name: string, size: number): Uint8Array {
  const block = new Uint8Array(512);
  const put = (text: string, at: number) => block.set(encode(text), at);
  put(name, 0);
  put("0000644\0", 100);
  put(`${size.toString(8).padStart(11, "0")}\0`, 124);
  block[156] = "0".charCodeAt(0);
  put("ustar\0", 257);
  put("00", 263);
  block.fill(32, 148, 156);
  const sum = block.reduce((total, byte) => total + byte, 0);
  put(`${sum.toString(8).padStart(6, "0")}\0 `, 148);
  return block;
}

/** A gzipped tar of `files` under `package/`, as npm publishes one. */
function tarball(files: Record<string, string>, folder = "package"): Uint8Array {
  const parts: Uint8Array[] = [];
  for (const [path, text] of Object.entries(files)) {
    const bytes = encode(text);
    parts.push(header(`${folder}/${path}`, bytes.length), bytes, new Uint8Array((512 - (bytes.length % 512)) % 512));
  }
  parts.push(new Uint8Array(1024));
  return new Uint8Array(gzipSync(Buffer.concat(parts)));
}

/** The files of a Fontsource package for `id`: two weights, one style, two subsets. */
function packageFiles(id: string, version = "1.0.0", over: { licence?: string; skip?: string[] } = {}) {
  const files: Record<string, string> = {
    "package.json": JSON.stringify({ name: `@fontsource/${id}`, version }),
    "metadata.json": JSON.stringify({
      id,
      family: id.toUpperCase(),
      subsets: ["latin", "greek"],
      weights: [400, 700],
      styles: ["normal"],
      license: { type: over.licence ?? "OFL-1.1" },
    }),
    LICENSE: `The licence of ${id}`,
  };
  for (const weight of [400, 700]) {
    for (const subset of ["latin", "greek"])
      files[`files/${id}-${subset}-${weight}-normal.woff`] = `${id} ${subset} ${weight}`;
  }
  for (const name of over.skip ?? []) delete files[name];
  return files;
}

const asMap = (files: Record<string, string>) =>
  new Map(Object.entries(files).map(([path, text]) => [path, encode(text)]));

describe("reading a tarball", () => {
  it("returns each file by its path in the package, without the package's folder", () => {
    const files = readTarball(tarball({ "package.json": "{}", "files/a.woff": "bytes" }));
    expect([...files.keys()]).toEqual(["package.json", "files/a.woff"]);
    expect(new TextDecoder().decode(files.get("files/a.woff"))).toBe("bytes");
  });

  it("refuses a path that leaves the package", () => {
    expect(() => readTarball(tarball({ "../evil.txt": "x" }))).toThrow(/outside the package/);
  });

  it("refuses an archive cut short", () => {
    const whole = tarball({ "a.txt": "x".repeat(2000) });
    expect(() => readTarball(whole.subarray(0, 60))).toThrow();
  });
});

describe("reading a family", () => {
  it("lists the faces that have a file in every subset, with the licence put last", () => {
    const read = readFamily("inter", asMap(packageFiles("inter", "5.2.8")));
    expect(read.facts).toEqual({
      id: "inter",
      family: "INTER",
      version: "5.2.8",
      licence: "OFL-1.1",
      faces: ["400-normal", "700-normal"],
      subsets: ["latin", "greek"],
    });
    const keys = [...read.files.keys()];
    expect(keys.at(-1)).toBe("open-fonts/inter-5.2.8/LICENSE.txt");
    expect(keys).toContain("open-fonts/inter-5.2.8/inter-greek-700-normal.woff");
  });

  it("leaves out a face that lacks a file in some subset, and says so", () => {
    const read = readFamily(
      "inter",
      asMap(packageFiles("inter", "1.0.0", { skip: ["files/inter-greek-700-normal.woff"] })),
    );
    expect(read.facts.faces).toEqual(["400-normal"]);
    expect(read.incomplete).toEqual(["700-normal"]);
  });

  it.each([
    [
      "a licence that isn't open",
      packageFiles("inter", "1.0.0", { licence: "UFL-1.0" }),
      /UFL-1.0, isn't one the mirror takes/,
    ],
    ["another package's files", packageFiles("roboto"), /the package is @fontsource\/roboto/],
    ["no licence file", packageFiles("inter", "1.0.0", { skip: ["LICENSE"] }), /no LICENSE/],
    [
      "no complete face",
      packageFiles("inter", "1.0.0", {
        skip: ["files/inter-greek-400-normal.woff", "files/inter-greek-700-normal.woff"],
      }),
      /no face has a file in every subset/,
    ],
  ])("refuses %s", (_what, files, message) => {
    expect(() => readFamily("inter", asMap(files))).toThrow(message);
  });

  it("takes a reserved font name: Lato's licence is OFL-1.1 and the sync only checks the licence's type", () => {
    const files = packageFiles("lato");
    files.LICENSE = 'Copyright 2010 The Lato Project Authors. with Reserved Font Name "Lato".';
    expect(readFamily("lato", asMap(files)).facts.licence).toBe("OFL-1.1");
  });
});

describe("the tarball's integrity", () => {
  const bytes = tarball(packageFiles("inter"));

  it("is the sha512 hash npm writes", () => {
    expect(integrityOf(bytes)).toMatch(/^sha512-[A-Za-z0-9+/]{86}==$/);
  });

  it("is refused when it isn't the one the manifest records", () => {
    expect(() => checkIntegrity("inter", bytes, integrityOf(encode("another file")))).toThrow(/the manifest records/);
    expect(() => checkIntegrity("inter", bytes, integrityOf(bytes))).not.toThrow();
  });
});

/** A manifest entry for `id` at `version`, with the integrity of `bytes`. */
const entry = (id: string, version: string, bytes: Uint8Array): ManifestFamily => ({
  id,
  family: id.toUpperCase(),
  version,
  integrity: integrityOf(bytes),
  licence: "OFL-1.1",
  faces: ["400-normal", "700-normal"],
  subsets: ["latin", "greek"],
});

describe("the manifest", () => {
  const bytes = tarball(packageFiles("inter"));
  const good: Manifest = { families: [entry("inter", "1.0.0", bytes)] };

  it("is read back as it was written", () => {
    expect(parseManifest(JSON.stringify(good))).toEqual(good);
  });

  it("says what is wrong with each family", () => {
    const bad = {
      families: [{ ...good.families[0], version: "^1.0.0", licence: "MIT" }, good.families[0], good.families[0]],
    };
    expect(manifestProblems(bad)).toEqual([
      "inter: its version isn't exact",
      "inter: its licence, MIT, isn't one the mirror takes",
      "inter: it is listed twice",
      "inter: it is listed twice",
    ]);
  });

  it("names each family's folder by its version in the index", () => {
    expect(indexOf(good).families[0]?.folder).toBe("open-fonts/inter-1.0.0/");
  });
});

/** Sources over fake families: `listing` in Fontsource's order, downloads by id, and the tarballs. */
function sourcesOf(
  families: Record<string, { downloads: number; license?: string; files?: Record<string, string>; version?: string }>,
): Sources & { readonly fetched: string[] } {
  const fetched: string[] = [];
  const tarballs = new Map<string, Uint8Array>();
  const releaseOf = (id: string): Release => {
    const f = families[id];
    const bytes = tarball(f?.files ?? packageFiles(id, f?.version ?? "1.0.0"));
    tarballs.set(id, bytes);
    return { version: f?.version ?? "1.0.0", integrity: integrityOf(bytes), tarball: id };
  };
  return {
    fetched,
    listing: async (): Promise<Listing[]> =>
      Object.entries(families).map(([id, f]) => ({ id, family: id, license: f.license ?? "OFL-1.1" })),
    downloads: async (id) => families[id]?.downloads ?? 0,
    release: async (id) => releaseOf(id),
    tarball: async (release) => {
      fetched.push(release.tarball);
      return tarballs.get(release.tarball) as Uint8Array;
    },
  };
}

describe("the weekly plan", () => {
  const none: Manifest = { families: [] };

  it("takes the most downloaded open families, the most popular first", async () => {
    const sources = sourcesOf({
      a: { downloads: 10 },
      b: { downloads: 500 },
      c: { downloads: 30 },
      d: { downloads: 20 },
    });
    const { manifest } = await plan(none, sources, 3);
    expect(manifest.families.map((f) => f.id)).toEqual(["b", "c", "d"]);
  });

  it("leaves out a family whose licence Fontsource lists as another", async () => {
    const sources = sourcesOf({ a: { downloads: 9 }, b: { downloads: 8, license: "UFL-1.0" }, c: { downloads: 7 } });
    const { manifest } = await plan(none, sources, 2);
    expect(manifest.families.map((f) => f.id)).toEqual(["a", "c"]);
  });

  it("skips a family whose package fails a check, says so, and takes the next in its place", async () => {
    const sources = sourcesOf({
      a: { downloads: 9 },
      b: { downloads: 8, files: packageFiles("b", "1.0.0", { licence: "UFL-1.0" }) },
      c: { downloads: 7 },
    });
    const { manifest, notes } = await plan(none, sources, 2);
    expect(manifest.families.map((f) => f.id)).toEqual(["a", "c"]);
    expect(notes).toEqual(["b: its licence, UFL-1.0, isn't one the mirror takes"]);
  });

  it("keeps a family's entry, without downloading it, while its version is unchanged", async () => {
    const sources = sourcesOf({ a: { downloads: 9 } });
    const first = await plan(none, sources, 1);
    const again = sourcesOf({ a: { downloads: 9 } });
    const second = await plan(first.manifest, again, 1);
    expect(second.manifest).toEqual(first.manifest);
    expect(again.fetched).toEqual([]);
  });

  it("downloads a family again when its version changes", async () => {
    const first = await plan(none, sourcesOf({ a: { downloads: 9 } }), 1);
    const newer = sourcesOf({ a: { downloads: 9, version: "1.1.0" } });
    const second = await plan(first.manifest, newer, 1);
    expect(second.manifest.families[0]?.version).toBe("1.1.0");
    expect(newer.fetched).toEqual(["a"]);
  });

  it("refuses a version npm now hashes differently from the manifest", async () => {
    const first = await plan(none, sourcesOf({ a: { downloads: 9 } }), 1);
    const changed = sourcesOf({ a: { downloads: 9, files: { ...packageFiles("a"), LICENSE: "changed" } } });
    const second = await plan(first.manifest, changed, 1);
    expect(second.manifest.families).toEqual([]);
    expect(second.notes[0]).toMatch(/changed from the manifest's/);
  });
});

describe("what a plan changed", () => {
  const family = (id: string, version: string): ManifestFamily => ({
    ...entry(id, version, tarball(packageFiles(id, version))),
  });

  it("names each family added, removed or moved to a new version", () => {
    const before: Manifest = { families: [family("a", "1.0.0"), family("b", "1.0.0"), family("c", "2.0.0")] };
    const after: Manifest = { families: [family("a", "1.1.0"), family("c", "2.0.0"), family("d", "3.0.0")] };
    expect(changesBetween(before, after)).toEqual(["added d 3.0.0", "removed b 1.0.0", "updated a 1.0.0 to 1.1.0"]);
  });

  it("says nothing when nothing changed", () => {
    const same: Manifest = { families: [family("a", "1.0.0")] };
    expect(changesBetween(same, same)).toEqual([]);
  });
});

/** A bucket in memory, that keeps the order of its puts. */
function memoryStore(
  held: string[] = [],
): ObjectStore & { readonly puts: string[]; readonly bodies: Map<string, Uint8Array> } {
  const puts: string[] = [];
  const bodies = new Map<string, Uint8Array>();
  return {
    puts,
    bodies,
    has: async (key) => held.includes(key) || bodies.has(key),
    put: async (key, bytes) => {
      puts.push(key);
      bodies.set(key, bytes);
    },
  };
}

describe("the upload", () => {
  const bytes = tarball(packageFiles("inter", "5.2.8"));
  const manifest: Manifest = { families: [entry("inter", "5.2.8", bytes)] };

  it("puts a family's files, its licence last, then the index last of all", async () => {
    const store = memoryStore();
    const done = await upload(manifest, store, async () => bytes);
    expect(done).toEqual({ uploaded: ["inter"], present: [] });
    expect(store.puts.at(-2)).toBe("open-fonts/inter-5.2.8/LICENSE.txt");
    expect(store.puts.at(-1)).toBe(OPEN_FONTS_INDEX);
    expect(store.puts).toHaveLength(4 + 1 + 1);
  });

  it("doesn't download a family whose folder already has its licence", async () => {
    const store = memoryStore(["open-fonts/inter-5.2.8/LICENSE.txt"]);
    const done = await upload(manifest, store, async () => {
      throw new Error("downloaded");
    });
    expect(done).toEqual({ uploaded: [], present: ["inter"] });
    expect(store.puts).toEqual([OPEN_FONTS_INDEX]);
  });

  it("puts nothing of a family whose tarball isn't the one the manifest hashes", async () => {
    const store = memoryStore();
    const swapped = tarball({ ...packageFiles("inter", "5.2.8"), LICENSE: "another licence" });
    await expect(upload(manifest, store, async () => swapped)).rejects.toThrow(/the manifest records/);
    expect(store.puts).toEqual([]);
  });

  it("keeps the files of a family the manifest dropped, and leaves it out of the index", async () => {
    const store = memoryStore();
    await upload(manifest, store, async () => bytes);
    const kept = [...store.bodies.keys()].filter((key) => key.startsWith("open-fonts/inter-5.2.8/"));
    await upload({ families: [] }, store, async () => bytes);
    expect(kept.every((key) => store.bodies.has(key))).toBe(true);
    const index = JSON.parse(new TextDecoder().decode(store.bodies.get(OPEN_FONTS_INDEX))) as { families: unknown[] };
    expect(index.families).toEqual([]);
  });

  it("refuses a package whose faces differ from the manifest's", async () => {
    const store = memoryStore();
    const fewer = tarball(packageFiles("inter", "5.2.8", { skip: ["files/inter-greek-700-normal.woff"] }));
    const stale: Manifest = { families: [{ ...entry("inter", "5.2.8", fewer) }] };
    await expect(upload(stale, store, async () => fewer)).rejects.toThrow(/differ from the manifest's/);
    expect(store.puts).toEqual([]);
  });
});

describe("a local mirror for the reader's tests", () => {
  it("puts the installed family's files and an index of it", async () => {
    const store = memoryStore();
    const put = await seed(store, ["noto-sans"]);
    expect(put.at(-1)).toBe(OPEN_FONTS_INDEX);
    const index = JSON.parse(new TextDecoder().decode(store.bodies.get(OPEN_FONTS_INDEX))) as {
      families: { id: string; folder: string }[];
    };
    expect(index.families.map((f) => f.id)).toEqual(["noto-sans"]);
    expect(put).toContain(`${index.families[0]?.folder}noto-sans-latin-400-normal.woff`);
  });
});

describe("signing a request for R2", () => {
  // The example in AWS's S3 documentation, "GET Object" with a Range header: the signature it lists.
  const credentials = {
    accessKeyId: "AKIAIOSFODNN7EXAMPLE",
    secretAccessKey: "wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY",
  };
  const scope = { region: "us-east-1", service: "s3" };
  const when = new Date("2013-05-24T00:00:00Z");

  it("signs as AWS's S3 documentation does", () => {
    const headers = sign(
      {
        method: "GET",
        url: new URL("https://examplebucket.s3.amazonaws.com/test.txt"),
        body: new Uint8Array(),
        headers: { range: "bytes=0-9" },
      },
      credentials,
      when,
      scope,
    );
    expect(headers["x-amz-content-sha256"]).toBe("e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
    expect(headers.authorization).toBe(
      "AWS4-HMAC-SHA256 Credential=AKIAIOSFODNN7EXAMPLE/20130524/us-east-1/s3/aws4_request, SignedHeaders=host;range;x-amz-content-sha256;x-amz-date, Signature=f0e8bdb87c964420e857bd35b5d6ed310bd44f0170aba48dd91039c6036bdb41",
    );
  });

  it("encodes a key's characters once, as S3 signs them", () => {
    // AWS's example "PUT Object" key `test$file.text` is signed as test%24file.text.
    const url = new URL("https://examplebucket.s3.amazonaws.com/open-fonts/a+b/test$file.text");
    const plain = sign({ method: "PUT", url, body: new Uint8Array() }, credentials, when, scope).authorization;
    const encoded = new URL("https://examplebucket.s3.amazonaws.com/open-fonts/a%2Bb/test%24file.text");
    expect(sign({ method: "PUT", url: encoded, body: new Uint8Array() }, credentials, when, scope).authorization).toBe(
      plain,
    );
  });

  it("refuses an address with a query, which the sync never sends", () => {
    const url = new URL("https://examplebucket.s3.amazonaws.com/test.txt?versionId=1");
    expect(() => sign({ method: "GET", url, body: new Uint8Array() }, credentials, when, scope)).toThrow(/no query/);
  });
});

describe("mapLimit", () => {
  it("keeps the items' order and never runs more than the limit at once", async () => {
    let open = 0;
    let most = 0;
    const out = await mapLimit([1, 2, 3, 4, 5, 6], 2, async (n) => {
      open++;
      most = Math.max(most, open);
      await new Promise((resolve) => setTimeout(resolve, 5 * (7 - n)));
      open--;
      return n * 2;
    });
    expect(out).toEqual([2, 4, 6, 8, 10, 12]);
    expect(most).toBe(2);
  });
});
