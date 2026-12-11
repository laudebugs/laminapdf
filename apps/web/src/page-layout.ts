// View ▸ Page layout: one page at a time, two pages side by side or one continuous column,
// for every document. The choice is kept in localStorage, as the appearance is, and applied to each
// viewer the reader opens.

import { PageLayoutField } from "@laminapdf/ui";
import { isPageArrangement, type PageArrangement, type Viewer } from "@laminapdf/viewer";
import { createElement, type ReactNode, useEffect, useMemo, useState } from "react";

/** Where the choice is kept. */
const PAGE_LAYOUT_KEY = "lamina.page-layout";

/** The stored choice, or Continuous where storage is blocked or holds nothing it knows. */
function readPageLayout(): PageArrangement {
  try {
    const stored = localStorage.getItem(PAGE_LAYOUT_KEY);
    return isPageArrangement(stored) ? stored : "continuous";
  } catch {
    return "continuous";
  }
}

function savePageLayout(layout: PageArrangement): void {
  try {
    localStorage.setItem(PAGE_LAYOUT_KEY, layout);
  } catch {
    // Storage blocked (a private window, a policy): the choice lasts until the tab closes.
  }
}

/** `view.page-layout`'s handler, and the field View settings shows. */
export interface PageLayout {
  readonly actions: { readonly "view.page-layout": (layout: unknown) => void };
  readonly section: ReactNode;
  /** The layout chosen now, which the command palette ticks. */
  readonly current: PageArrangement;
}

/** `view.page-layout`'s handler and field, with the choice applied to `viewer` and kept. */
export function usePageLayout(viewer: Viewer | undefined): PageLayout {
  const [layout, setLayout] = useState(readPageLayout);
  useEffect(() => {
    viewer?.setArrangement(layout);
  }, [viewer, layout]);
  const actions = useMemo(
    () => ({
      "view.page-layout": (next: unknown) => {
        if (!isPageArrangement(next)) return;
        setLayout(next);
        savePageLayout(next);
      },
    }),
    [],
  );
  const section = useMemo(
    () => createElement(PageLayoutField, { value: layout, onChange: actions["view.page-layout"] }),
    [layout, actions],
  );
  return useMemo(() => ({ actions, section, current: layout }), [actions, section, layout]);
}
