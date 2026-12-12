// What counts as a pasted link, and how a remote file is named (src/reader/web-link.ts).
import { describe, expect, it } from "vitest";
import { fileNameIn, linkIn, remoteName, secured } from "../src/reader/web-link.ts";

describe("a link on its own", () => {
  it("is one https: or http: address, trimmed, kept as written", () => {
    expect(linkIn("  https://example.com/a.pdf\n")).toEqual({ url: "https://example.com/a.pdf", secure: true });
    expect(linkIn("http://example.com/a.pdf")).toEqual({ url: "http://example.com/a.pdf", secure: false });
    expect(linkIn("HTTPS://Example.com/A%20B.pdf?x=1#page=2")).toEqual({
      url: "HTTPS://Example.com/A%20B.pdf?x=1#page=2",
      secure: true,
    });
  });

  it.each([
    "",
    "   ",
    "Q3 board report",
    "example.com/a.pdf",
    "see https://example.com/a.pdf please",
    "https://example.com/a.pdf https://example.com/b.pdf",
    "https://example.com/a b.pdf",
    "javascript:alert(1)",
    "data:text/html,<script>alert(1)</script>",
    "file:///etc/passwd",
    "ftp://example.com/a.pdf",
    "blob:https://example.com/0000",
    "https://",
  ])("is not %j", (text) => {
    expect(linkIn(text)).toBeUndefined();
  });
});

describe("securing an address", () => {
  it("changes only the scheme", () => {
    expect(secured("http://example.com/a.pdf?next=http://x")).toBe("https://example.com/a.pdf?next=http://x");
    expect(secured("HTTP://example.com/")).toBe("https://example.com/");
    expect(secured("https://example.com/")).toBe("https://example.com/");
  });
});

describe("a remote file's name", () => {
  it("is the last path segment, decoded, else the host", () => {
    expect(remoteName("https://example.com/reports/q3%20board.pdf?x=1")).toBe("q3 board.pdf");
    expect(remoteName("https://example.com/reports/")).toBe("reports");
    expect(remoteName("https://example.com/")).toBe("example.com");
    expect(remoteName("https://example.com/%E0%A4%A.pdf")).toBe("%E0%A4%A.pdf");
  });
});

describe("what is not worth asking about", () => {
  it("is an address with a name or password, which fetch refuses, and one too long to be a link", () => {
    expect(linkIn("https://user:secret@example.com/a.pdf")).toBeUndefined();
    expect(linkIn(`https://example.com/${"a".repeat(2100)}`)).toBeUndefined();
    expect(linkIn(`https://example.com/${"a".repeat(2000)}`)?.secure).toBe(true);
  });

  it("names a file without control or direction characters in it", () => {
    expect(remoteName("https://example.com/q3%E2%80%AEfdp.exe")).toBe("q3fdp.exe");
    expect(remoteName("https://example.com/a%0Ab.pdf")).toBe("ab.pdf");
  });
});

describe("the file an address names", () => {
  it("is its last path segment, or nothing for an address that names only a site", () => {
    expect(fileNameIn("https://example.com/reports/q3.pdf")).toBe("q3.pdf");
    expect(fileNameIn("https://www.example.com/")).toBeUndefined();
    expect(fileNameIn("https://www.example.com")).toBeUndefined();
    expect(remoteName("https://www.example.com/")).toBe("www.example.com");
  });
});
