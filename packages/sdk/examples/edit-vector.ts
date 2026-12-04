// Reshape and recolour the vector shapes a page already draws.
//
// Reads the first page's shapes with `pathDetails`, then changes two of them in one edit: pulls the
// first shape's top edge up by 20 points (every point of its outline keeps its place except the ones
// on that edge), and gives the second shape an orange fill and a dashed 3-point black stroke. The
// edit names each shape as `content.objects` lists it, and only the shapes it names are written
// again: the rest of the page keeps its bytes.
import { Document, type PathOutline, type PathStep } from "@laminapdf/sdk";

/** The document with its first two shapes changed. Needs `init({ extract: true })`. */
export function editVector(bytes: Uint8Array): Uint8Array<ArrayBuffer> {
  using doc = Document.open(bytes);
  const [first, second] = doc.content.objects(0).filter((o) => o.kind === "path" && !o.readOnly);
  if (!first || !second) {
    throw new Error("the page needs two shapes");
  }
  const { path } = doc.content.pathDetails(0, first.object);
  doc.content.edit(0, [
    { editPath: { object: first.object, path: raiseTopEdge(path) } },
    {
      setPaint: {
        object: second.object,
        fill: { colour: [1, 0.5, 0] },
        stroke: { colour: [0] },
        line: { width: 3, dash: "dashed" },
      },
    },
  ]);
  return doc.save();
}

/** `path` with the points on its top edge (the least y, the highest on the page) 20 points higher. Page space: y down. */
function raiseTopEdge(path: PathOutline): PathOutline {
  const ys = path.steps.flatMap((step): number[] => {
    if (typeof step === "string") return [];
    if ("curve" in step) return [step.curve[1], step.curve[3], step.curve[5]];
    return [("move" in step ? step.move : step.line)[1]];
  });
  const top = Math.min(...ys);
  const raise = (y: number): number => (Math.abs(y - top) < 1e-6 ? y - 20 : y);
  const steps = path.steps.map((step): PathStep => {
    if (typeof step === "string") return step;
    if ("move" in step) return { move: [step.move[0], raise(step.move[1])] };
    if ("line" in step) return { line: [step.line[0], raise(step.line[1])] };
    const [x1, y1, x2, y2, x, y] = step.curve;
    return { curve: [x1, raise(y1), x2, raise(y2), x, raise(y)] };
  });
  return { steps };
}
