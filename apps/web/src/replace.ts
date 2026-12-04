// The find bar's Replace row for the open document (E7g): replaces every match of a search in the
// text the pages show, as one step to undo. It searches the pages' text runs (`replaceAll` in the
// viewer), plans each match and sends the ones that can be replaced as one `replaceText` op.

import { message, type ReplaceControls } from "@laminapdf/ui";
import { replaceAll, type Viewer } from "@laminapdf/viewer";
import { useMemo } from "react";
import type { Engine } from "./session.ts";

/** Replacing for `viewer`'s document, or undefined when it can't be edited (the edit module hasn't loaded, or no document is open). */
export function useReplace(engine: Engine, viewer: Viewer | undefined, editable: boolean): ReplaceControls | undefined {
  return useMemo(() => {
    if (viewer === undefined || !editable) return undefined;
    return {
      replaceAll: async (query, options, replacement) => {
        const pages = engine.getState().pages;
        const report = await replaceAll(
          {
            pageCount: pages.length,
            textRuns: (page) => engine.textRuns(page),
            planReplaceText: (edits) => engine.planReplaceText(edits),
            pageId: (page) => pages[page]?.id ?? "",
            apply: (ops, label) => viewer.edits.apply(ops, label),
          },
          query,
          options,
          replacement,
          message("find.replace.step", { query, replacement }),
        );
        return { replaced: report.replaced, skipped: report.skipped.length };
      },
    };
  }, [engine, viewer, editable]);
}
