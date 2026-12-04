// Find in a reader (R05): the find bar in the secondary-toolbar slot while find is open, and the
// registry's find commands on the find controller. Ctrl+F or ⌘F (`find.open`) opens the bar, or
// puts the focus back in its field; Close or Escape closes it and clears the highlights; another
// document closes it too. Both readers use it: the web's and the desktop's, each handing it its
// viewer's `find`, which fits the shape below.

import { type ReactNode, useEffect, useMemo, useState } from "react";
import { FindBar, type FindControls, type ReplaceControls } from "./find-bar.js";

/** Find as the commands and the bar drive it: `viewer.find` fits. */
export interface FindSession extends FindControls {
  /** Moves to the next match. */
  next(): void;
  /** Moves to the previous match. */
  previous(): void;
  /** Ends the search and clears its highlights. */
  close(): void;
}

/** The handlers of the registry's find commands. */
export type FindActions = Readonly<Record<"find.open" | "find.next" | "find.previous", () => void>>;

/** Find's commands, and a search for given text (the selection's `Search for`). */
export interface Find {
  readonly actions: FindActions;
  /** The find bar, while find is open. */
  readonly bar: ReactNode | undefined;
  readonly open: boolean;
  /** Opens find searching for `text`, the bar's field holding it. */
  readonly searchFor: (text: string) => void;
}

/**
 * The find commands' handlers, the bar while find is open, whether it is, and a search from outside
 * the bar. `document` is anything that changes when another document shows (or none): find closes.
 * `replace`, for a document that can be edited, gives the bar its Replace row.
 */
export function useFind(find: FindSession | undefined, document: unknown, replace?: ReplaceControls): Find {
  const [open, setOpen] = useState(false);
  // A new bar for each search started from outside it, so its field starts with that search's text.
  const [searches, setSearches] = useState(0);
  // Counts `find.open` while the bar is open, which puts the focus back in its field.
  const [focusRequest, setFocusRequest] = useState(0);
  // Another document, or none: find closes.
  // biome-ignore lint/correctness/useExhaustiveDependencies: only another document closes find
  useEffect(() => {
    setOpen(false);
    find?.close();
  }, [document]);
  const actions = useMemo(
    () => ({
      "find.open": () => {
        if (!open) setOpen(true);
        else setFocusRequest((n) => n + 1);
      },
      "find.next": () => find?.next(),
      "find.previous": () => find?.previous(),
    }),
    [find, open],
  );
  const close = () => {
    find?.close();
    setOpen(false);
  };
  const bar =
    open && find !== undefined ? (
      <FindBar key={searches} find={find} onClose={close} focusRequest={focusRequest} replace={replace} />
    ) : undefined;
  const searchFor = (text: string) => {
    const query = text.replace(/\s+/g, " ").trim();
    if (find === undefined || query === "") return;
    find.find(query, find.getState().options);
    setSearches((n) => n + 1);
    setOpen(true);
  };
  return { actions, bar, open: bar !== undefined, searchFor };
}
