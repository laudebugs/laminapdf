import { describe, expect, it } from "vitest";
import { type PageInfo, withTouchedPages } from "./outline.ts";

/** Page `index` of a letter-size document, as the viewer opened it. */
function page(index: number, facts: Partial<PageInfo> = {}): PageInfo {
  return { index, id: `p${index + 1}.0`, width: 612, height: 792, rotation: 0, ...facts } as PageInfo;
}

describe("the pages an edit touched", () => {
  it("leave the list as it was when no page changed", () => {
    const pages = [page(0), page(1)];
    expect(withTouchedPages(pages, [page(1)])).toBe(pages);
  });

  it("take the place of the pages they changed", () => {
    const pages = [page(0), page(1)];
    const turned = page(1, { width: 792, height: 612, rotation: 90 });
    expect(withTouchedPages(pages, [page(0), turned])).toEqual([page(0), turned]);
  });

  it("leave out a page past the end of the list", () => {
    const pages = [page(0)];
    expect(withTouchedPages(pages, [page(3, { rotation: 90 })])).toBe(pages);
  });
});
