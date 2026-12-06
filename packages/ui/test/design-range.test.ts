import { describe, expect, it } from "vitest";
import { endOf } from "../src/forms/design-behaviour.tsx";

describe("a range's end as typed", () => {
  it("reads commas that group thousands as grouping", () => {
    expect([endOf("1,000", undefined), endOf("1,234.5", undefined), endOf("12,345,678", undefined)]).toEqual([
      1000, 1234.5, 12345678,
    ]);
  });

  it("reads a lone comma before fewer or more than three digits as the decimal mark", () => {
    expect([endOf("1,5", undefined), endOf("0,25", undefined)]).toEqual([1.5, 0.25]);
  });

  it("is open when empty, and keeps the old end when the text isn't a number", () => {
    expect([endOf(" ", 3), endOf("ten", 3)]).toEqual([undefined, 3]);
  });
});
