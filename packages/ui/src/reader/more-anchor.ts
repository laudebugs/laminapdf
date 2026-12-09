// The top bar's More button, as the place View settings opens from (U8a): the bar provides it
// around its `view` slot, so the View popover sits against More instead of a button of its own.

import { createContext, type RefObject } from "react";

/** The element around the top bar's More button; undefined outside the desktop top bar. */
export const MoreAnchor = createContext<RefObject<Element | null> | undefined>(undefined);
