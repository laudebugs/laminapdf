import { describe, expect, it } from "vitest";
import { type XfaFill, xfaChoice } from "./xfa-limits.ts";

const FILL: XfaFill = { xfa: "static", applying: false, refused: false, forbidsEdit: false, noted: false };

describe("a fill on a static XFA form", () => {
  it("takes the XFA part out where the limits allow it", () => {
    expect(xfaChoice(FILL)).toEqual({ remove: true, note: false });
  });

  it("leaves the part in where the limits forbid changing the content, and says so once", () => {
    expect(xfaChoice({ ...FILL, forbidsEdit: true })).toEqual({ remove: false, note: true });
    expect(xfaChoice({ ...FILL, forbidsEdit: true, noted: true })).toEqual({ remove: false, note: false });
  });

  it("says nothing on a form without a static XFA part", () => {
    expect(xfaChoice({ ...FILL, xfa: "dynamic", forbidsEdit: true })).toEqual({ remove: false, note: false });
  });
});
