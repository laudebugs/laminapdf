import { describe, expect, it } from "vitest";
import { CHANNELS_LAUNCHED, offersInstall } from "./launch.ts";

describe("the launch switch", () => {
  it("is off until the Beta and Stable channels launch", () => {
    expect(CHANNELS_LAUNCHED).toBe(false);
  });

  it("keeps Install out while it is off, even when the browser offers one", () => {
    expect(offersInstall(true)).toBe(false);
    expect(offersInstall(true, false)).toBe(false);
  });

  it("offers Install once it is on, only while the browser offers one", () => {
    expect(offersInstall(true, true)).toBe(true);
    expect(offersInstall(false, true)).toBe(false);
  });
});
