import { describe, expect, it } from "vitest";
import { CHANNELS_LAUNCHED, offersInstall } from "./launch.ts";

describe("the launch switch", () => {
  it("is off until the Beta and Stable channels launch", () => {
    expect(CHANNELS_LAUNCHED).toBe(false);
  });

  it("keeps Install out while it is off, even when the browser offers one", () => {
    expect(offersInstall({ launched: false, browserOffers: true })).toBe(false);
  });

  it("offers Install once it is on, only while the browser offers one", () => {
    expect(offersInstall({ launched: true, browserOffers: true })).toBe(true);
    expect(offersInstall({ launched: true, browserOffers: false })).toBe(false);
  });
});
