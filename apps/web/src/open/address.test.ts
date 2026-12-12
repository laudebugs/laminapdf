import { describe, expect, it } from "vitest";
import { openAddress } from "./address.ts";
import { parseFragment, remoteUrl } from "./url-fragment.ts";

describe("opening an address", () => {
  it("writes it, encoded, into the fragment, where the watcher opens it", () => {
    const win = { location: { hash: "" } };
    openAddress(win, "https://example.com/reports/q3.pdf?x=1&y=2");
    expect(win.location.hash).toBe("url=https%3A%2F%2Fexample.com%2Freports%2Fq3.pdf%3Fx%3D1%26y%3D2");
    expect(remoteUrl(parseFragment(win.location.hash))).toEqual({
      kind: "url",
      url: "https://example.com/reports/q3.pdf?x=1&y=2",
    });
  });

  it("replaces the link a document was opened from", () => {
    const win = { location: { hash: "#url=https%3A%2F%2Fexample.com%2Fold.pdf" } };
    openAddress(win, "https://example.com/new.pdf");
    expect(remoteUrl(parseFragment(win.location.hash))).toEqual({ kind: "url", url: "https://example.com/new.pdf" });
  });
});
