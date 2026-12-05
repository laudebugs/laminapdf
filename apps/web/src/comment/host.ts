// What the web app gives Comment mode that the desktop gives differently: the fonts it embeds
// (bundled assets the page fetches) and the new tab the comment summary arrives in.

import type { CommentFonts, OpenSummaryTab } from "@laminapdf/comment/host";
import { HANDOFF_KEY, offer } from "../open/handoff.ts";
import { readArabic, readSummaryFonts } from "../pdf-font.ts";

/** The fonts the bundle carries, each fetched once per session (see pdf-font.ts). */
export const webFonts: CommentFonts = { arabic: readArabic, summary: readSummaryFonts };

/** Opens the new tab the summary will arrive in, now, while the press that asked is still a gesture. */
export const openSummaryTab: OpenSummaryTab = () => {
  const handoff = offer();
  const address = new URL(location.href);
  address.hash = `${HANDOFF_KEY}=${handoff.token}`;
  return { tab: handoff, opened: window.open(address.href, "_blank") !== null };
};
