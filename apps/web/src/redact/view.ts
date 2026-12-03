// What Redact mode's layer draws for the mode's state, as plain data: each mark's boxes, its state
// and its name for assistive technology, the preview, the draft and whether the marks take the
// pointer. The fixed-width boxes applying draws for an area over text show for the selected mark
// only, so a page of marks isn't crowded with them.

import type { RedactMark } from "@laminapdf/sdk";
import { laterMessage, type RedactTool, redactRowName } from "@laminapdf/ui/editing";
import type { LayerMark, RedactLayerView } from "./layer.ts";
import { type Box, type PagePreview, quadBox, reviewOf, rowsOf, snappedOf } from "./marks.ts";

/** What the layer reads of the mode's state. */
export interface ViewState {
  readonly marks: readonly RedactMark[];
  readonly selected: string | undefined;
  readonly preview: boolean;
  readonly previews: ReadonlyMap<number, PagePreview | "failed">;
  readonly draft: { readonly page: number; readonly boxes: readonly Box[] } | undefined;
  readonly tool: RedactTool;
}

/** What the layer draws for `state`: each mark named for what it takes and its state. */
export function layerViewOf(state: ViewState): RedactLayerView {
  const rows = new Map(rowsOf(state).map((row) => [row.id, row]));
  const marks = state.marks.map((mark): LayerMark => {
    const row = rows.get(mark.id);
    const review = reviewOf(mark);
    return {
      id: mark.id,
      page: mark.page,
      boxes: mark.quads.map(quadBox),
      review,
      label: laterMessage("redact.mark.name", {
        name: row === undefined ? "" : redactRowName(row),
        state: laterMessage(`redact.state.${review}`),
      }),
      snapped: mark.id === state.selected ? snappedOf(mark) : [],
    };
  });
  return {
    marks,
    selected: state.selected,
    preview: state.preview ? state.previews : undefined,
    draft: state.draft,
    pickable: state.tool === "select",
  };
}
