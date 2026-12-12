// The open-fonts mirror's Worker answers (worker/open-fonts.ts): headers, methods, missing files, and
// that its two constants that other files also define still match them.
import { readFileSync } from "node:fs";
import { OPEN_FONTS_INDEX } from "@laminapdf/fonts/open";
import { describe, expect, it } from "vitest";
import { typeOfKey } from "../scripts/open-fonts/upload.ts";
import {
  FILES_PATH,
  type FontStore,
  INDEX_PATH,
  isMirrorPath,
  SECURITY_HEADERS,
  type StoredFont,
  serveMirror,
} from "../worker/open-fonts.ts";

const FONT = "open-fonts/inter-5.2.8/inter-latin-400-normal.woff";
const LICENCE = "open-fonts/inter-5.2.8/LICENSE.txt";
const ETAG = '"font-etag"';

/** A bucket holding `objects`: an `If-None-Match` that names the object's entity tag finds it current. */
function storeOf(objects: Record<string, string>): FontStore {
  const find = (key: string): StoredFont | null => {
    const text = objects[key];
    return text === undefined ? null : { httpEtag: ETAG, body: new Blob([text]).stream() };
  };
  return {
    get: async (key, conditions) => {
      const found = find(key);
      return found !== null && conditions.get("If-None-Match") === ETAG ? { httpEtag: ETAG } : found;
    },
    head: async (key) => {
      const found = find(key);
      return found === null ? null : { httpEtag: found.httpEtag };
    },
  };
}

const STORE = storeOf({ [FONT]: "woff-bytes", [LICENCE]: "The licence", [OPEN_FONTS_INDEX]: '{"families":[]}' });

const ask = (path: string, init: RequestInit = {}) =>
  serveMirror(new Request(`https://app.laminapdf.com${path}`, init), STORE);

describe("the mirror's constants", () => {
  it("names the index where @laminapdf/fonts says it is", () => {
    expect(INDEX_PATH).toBe(`/${OPEN_FONTS_INDEX}`);
  });

  it("sets the headers public/_headers sets on every path", () => {
    const rules = readFileSync(new URL("../public/_headers", import.meta.url), "utf8");
    const block = rules.split("\n/assets/*")[0] ?? "";
    const lines = block.split("\n").filter((line) => line.startsWith("  "));
    const fromFile = Object.fromEntries(
      lines.map((line) =>
        line
          .trim()
          .split(/: (.*)/s)
          .slice(0, 2),
      ),
    );
    expect(SECURITY_HEADERS).toEqual(fromFile);
  });

  it("takes the index and everything under the files' folder as its own", () => {
    expect([INDEX_PATH, `${FILES_PATH}x`, `${FILES_PATH}a/b.woff`].map(isMirrorPath)).toEqual([true, true, true]);
    expect(["/", "/assets/index.js", "/open-fonts-extra", "/open-fonts.json/x"].map(isMirrorPath)).toEqual([
      false,
      false,
      false,
      false,
    ]);
  });
});

describe("content types", () => {
  it.each([FONT, LICENCE, OPEN_FONTS_INDEX])("answers %s with the type the sync stores it with", async (key) => {
    expect((await ask(`/${key}`)).headers.get("Content-Type")).toBe(typeOfKey(key));
  });
});

describe("a font file", () => {
  it("is served with its bytes, as a font, cached for good", async () => {
    const response = await ask(`/${FONT}`);
    expect([response.status, await response.text()]).toEqual([200, "woff-bytes"]);
    expect(response.headers.get("Content-Type")).toBe("font/woff");
    expect(response.headers.get("Cache-Control")).toBe("public, max-age=31536000, immutable");
    expect(response.headers.get("ETag")).toBe(ETAG);
  });

  it("carries the reader's security headers, and no Access-Control-Allow-Origin even when another site asks", async () => {
    const response = await ask(`/${FONT}`, { headers: { Origin: "https://example.com" } });
    for (const [name, value] of Object.entries(SECURITY_HEADERS)) expect(response.headers.get(name)).toBe(value);
    expect(response.headers.get("Cross-Origin-Resource-Policy")).toBe("same-origin");
    expect(response.headers.has("Access-Control-Allow-Origin")).toBe(false);
  });

  it("is a 304 with no body for a copy the caller already holds", async () => {
    const response = await ask(`/${FONT}`, { headers: { "If-None-Match": ETAG } });
    expect([response.status, await response.text()]).toEqual([304, ""]);
    expect(response.headers.get("ETag")).toBe(ETAG);
  });

  it("is answered to a HEAD with its headers and no body", async () => {
    const response = await ask(`/${FONT}`, { method: "HEAD" });
    expect([response.status, await response.text()]).toEqual([200, ""]);
    expect(response.headers.get("Content-Type")).toBe("font/woff");
  });

  it("has a licence beside it, as text", async () => {
    const response = await ask(`/${LICENCE}`);
    expect([response.status, await response.text()]).toEqual([200, "The licence"]);
    expect(response.headers.get("Content-Type")).toBe("text/plain; charset=utf-8");
  });
});

describe("the index", () => {
  it("is JSON, revalidated on every load", async () => {
    const response = await ask(INDEX_PATH);
    expect([response.status, await response.text()]).toEqual([200, '{"families":[]}']);
    expect(response.headers.get("Content-Type")).toBe("application/json; charset=utf-8");
    expect(response.headers.get("Cache-Control")).toBe("public, max-age=0, must-revalidate");
  });
});

describe("what the bucket doesn't hold", () => {
  it.each([
    ["a file it lacks", "/open-fonts/inter-5.2.8/inter-latin-900-normal.woff"],
    ["a folder it lacks", "/open-fonts/nothing-1.0.0/a.woff"],
    ["a path that is no file's", "/open-fonts/inter-5.2.8/"],
    ["a file of another type", "/open-fonts/inter-5.2.8/a.html"],
    ["a path with a dot-dot", "/open-fonts/inter-5.2.8/../../index.html"],
    ["an encoded slash", "/open-fonts/inter-5.2.8%2f..%2fa.woff"],
  ])("is a 404 for %s, never the app's page", async (_what, path) => {
    const response = await ask(path);
    expect(response.status).toBe(404);
    expect(response.headers.get("Cache-Control")).toBe("no-store");
    expect(response.headers.get("Content-Type")).toBe("text/plain; charset=utf-8");
  });

  it("is a 404 for the index before the sync has made one", async () => {
    const response = await serveMirror(new Request("https://app.laminapdf.com/open-fonts.json"), storeOf({}));
    expect(response.status).toBe(404);
  });
});

describe("methods and failures", () => {
  it.each(["POST", "PUT", "DELETE", "PATCH"])("refuses %s with a 405 that allows GET and HEAD", async (method) => {
    const response = await ask(`/${FONT}`, { method });
    expect(response.status).toBe(405);
    expect(response.headers.get("Allow")).toBe("GET, HEAD");
  });

  it("is a 503 that says nothing of the bucket's error when it fails", async () => {
    const failing: FontStore = {
      get: async () => {
        throw new Error("R2 said: key open-fonts/secret");
      },
      head: async () => null,
    };
    const response = await serveMirror(new Request(`https://app.laminapdf.com/${FONT}`), failing);
    expect(response.status).toBe(503);
    expect(await response.text()).not.toContain("secret");
  });
});
