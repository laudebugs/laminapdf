// The web reader's host for reader mode (`useReaderMode` in `@laminapdf/ui`): the document
// worker's reflow and crops, and the column's code from the chunk loaded once a document is open.

import type { ReaderModeHost } from "@laminapdf/ui";
import type { Engine } from "./session.ts";

/** Reader mode's reads through `engine`. */
export function readerModeHost(engine: Engine): ReaderModeHost {
  return {
    reflow: () => engine.reflow(),
    renderPart: (request, signal) => engine.renderPart(request, signal),
    loadParts: () => import("./later.ts"),
  };
}
