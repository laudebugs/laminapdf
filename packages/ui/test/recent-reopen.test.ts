import { describe, expect, it } from "vitest";
import { newestReopenable, type RecentFile } from "../src/index.js";

const entry = (id: string, extra: Partial<RecentFile> = {}): RecentFile => ({
  id,
  name: `${id}.pdf`,
  size: 1,
  lastOpened: 0,
  ...extra,
});

describe("newestReopenable", () => {
  it("skips local files without a kept handle, which only the picker can find again", () => {
    const local = entry("local");
    const link = entry("link", { url: "https://example.com/a.pdf" });
    const kept = entry("kept", { hasHandle: true });
    expect(newestReopenable([local, link, kept])?.id).toBe("link");
    expect(newestReopenable([local, kept, link])?.id).toBe("kept");
  });

  it("finds nothing when every entry needs the picker", () => {
    expect(newestReopenable([entry("a"), entry("b")])).toBeUndefined();
    expect(newestReopenable([])).toBeUndefined();
  });
});
