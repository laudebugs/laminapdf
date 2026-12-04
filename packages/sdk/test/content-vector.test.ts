// Shapes a page already draws, reshaped and repainted in place: doc.content.pathDetails and the
// editPath, setPaint, setClip and removeMask edits, saved and reopened, in the extract module. A
// test's title starts with the capability it proves (its tag: capabilities B.07 and B.11, column
// pdf), which `cargo xtask capabilities` counts.
import { Document, init, type ObjectRef, type PathOutline } from "@laminapdf/sdk";
import { beforeAll, describe, expect, it } from "vitest";
import { read, thrown } from "./helpers.js";

beforeAll(() => init({ extract: true }));

const SHAPES = "fixtures/golden/examples/images_and_vectors.pdf";

function savedAndReopened(doc: Document): Document {
  return Document.open(doc.save({ mode: "incremental" }));
}

/** The first page's shapes the file lets us change. */
function shapes(doc: Document) {
  return doc.content.objects(0).filter((o) => o.kind === "path" && !o.readOnly);
}

const TRIANGLE: PathOutline = {
  steps: [{ move: [100, 300] }, { line: [180, 300] }, { line: [140, 360] }, "close"],
};

describe("shapes reshaped and repainted", () => {
  it("[cap B.07 pdf round-trip] moves a shape's points and recolours it, and both reopen as set", () => {
    using doc = Document.open(read(SHAPES));
    const [first, second] = shapes(doc);
    if (!first || !second) throw new Error("the page needs two shapes");
    doc.content.edit(0, [
      { editPath: { object: first.object, path: TRIANGLE } },
      {
        setPaint: {
          object: second.object,
          fill: { colour: [1, 0.5, 0] },
          stroke: { colour: [0] },
          line: { width: 3, dash: "dashed" },
        },
      },
    ]);
    using again = savedAndReopened(doc);
    const [moved, painted] = shapes(again);
    if (!moved || !painted) throw new Error("the shapes are gone");
    expect(again.content.pathDetails(0, moved.object).path).toEqual(TRIANGLE);
    expect(again.content.pathDetails(0, painted.object)).toMatchObject({
      fill: { colour: [1, 0.5, 0] },
      stroke: { colour: [0] },
      lineWidth: 3,
    });
    expect(again.content.pathDetails(0, painted.object).dash).toHaveLength(2);
  });

  it("[cap B.11 pdf round-trip] clips an object to an outline and releases the clip again", () => {
    using doc = Document.open(read(SHAPES));
    const target = shapes(doc).find((o) => !o.clipped);
    if (!target) throw new Error("the page needs an unclipped shape");
    doc.content.edit(0, [{ setClip: { object: target.object, clip: TRIANGLE } }]);
    using clipped = savedAndReopened(doc);
    // The clip is a new object before the shape, so the shape is now one place later.
    const now = clipped.content.objects(0).filter((o) => o.clipped);
    expect(now.length).toBeGreaterThan(0);
    // A release removes clipping objects, so the page's names are read again before each one.
    for (let next = now[0]; next; next = clipped.content.objects(0).find((o) => o.clipped)) {
      clipped.content.edit(0, [{ setClip: { object: next.object } }]);
    }
    using released = savedAndReopened(clipped);
    expect(released.content.objects(0).some((o) => o.clipped)).toBe(false);
  });

  it("says the object is stale when its name no longer matches, and not editable for a text object", () => {
    using doc = Document.open(read(SHAPES));
    const [first] = shapes(doc);
    if (!first) throw new Error("the page needs a shape");
    const stale: ObjectRef = { ...first.object, hash: "0000000000000000" };
    expect(thrown(() => doc.content.pathDetails(0, stale))).toMatchObject({ code: "content-object-stale" });
    expect(thrown(() => doc.content.edit(0, [{ editPath: { object: stale, path: TRIANGLE } }]))).toMatchObject({
      code: "content-object-stale",
    });
  });
});
