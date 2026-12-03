import type { PageAnnotation } from "@laminapdf/sdk";
import { describe, expect, it } from "vitest";
import { commentCount } from "./count.ts";

function record(id: string, subtype: string, inReplyTo?: string): PageAnnotation {
  return { id, subtype, ...(inReplyTo === undefined ? {} : { inReplyTo }) } as PageAnnotation;
}

describe("commentCount", () => {
  it("counts a highlight, not a redaction mark or the states accepting it", () => {
    const records = [
      record("a1.0", "Highlight"),
      record("a2.0", "Redact"),
      record("a3.0", "Text", "a2.0"),
      record("a4.0", "Text", "a1.0"),
      record("a5.0", "Popup"),
    ];
    // The highlight and its reply count; the mark and its state don't.
    expect(commentCount(records)).toBe(2);
  });
});

// The toolbar's count leaves hidden comments out (https://github.com/laudebugs/laminapdf/issues/983).
describe("commentCount with hidden comments", () => {
  it("leaves out the annotations it is given as hidden", () => {
    const records = [record("a1.0", "Square"), record("a2.0", "Square"), record("a3.0", "Text", "a2.0")];
    expect(commentCount(records, new Set(["a2.0", "a3.0"]))).toBe(1);
  });
});
