// G07's offer before a file is shared: "This file contains 1 attachment and 1 script. Sanitise
// first?" with Sanitise…, which opens Sanitise document…. The counts come from a sanitise preview
// of the attachments and the scripts and actions, which the shell reads.

import type { ReactNode } from "react";
import { Button } from "../components/button.js";
import { Notice } from "../components/notice.js";
import { laterCountMessage, laterList, laterMessage } from "../later-messages.js";

/** What a sanitise preview of the attachments and active content found, as the offer reads it. */
export interface OfferPreview {
  readonly attachments: readonly { readonly kind: string }[];
  readonly activeContent: readonly { readonly kind: string }[];
}

/** What the file holds that sharing it passes on, and how to sanitise it first. */
export interface SanitiseOffer {
  /** A preview of the `attachments` and `active-content` categories. */
  readonly found: OfferPreview;
  /** Opens Sanitise document…. */
  readonly onSanitise: () => void;
}

/** The kinds of what `activeContent` lists that count as a script each: the triggers and scripts, not the action objects they fired. */
const SCRIPT_KINDS: ReadonlySet<string> = new Set(["trigger", "script", "xfa"]);

/** The offer's counts from a preview of the attachments and active content. */
function offerCounts(preview: OfferPreview): { readonly attachments: number; readonly scripts: number } {
  return {
    attachments: preview.attachments.filter((a) => a.kind === "embedded-file").length,
    scripts: preview.activeContent.filter((a) => SCRIPT_KINDS.has(a.kind)).length,
  };
}

/** The offer's sentence, or undefined when the file holds neither. */
function offerText(offer: { readonly attachments: number; readonly scripts: number }): string | undefined {
  const parts = [
    ...(offer.attachments === 0
      ? []
      : [
          laterCountMessage(offer.attachments, {
            one: "sanitise.offer.attachments.one",
            many: "sanitise.offer.attachments",
          }),
        ]),
    ...(offer.scripts === 0
      ? []
      : [laterCountMessage(offer.scripts, { one: "sanitise.offer.scripts.one", many: "sanitise.offer.scripts" })]),
  ];
  return parts.length === 0 ? undefined : laterMessage("sanitise.offer", { what: laterList(parts) });
}

/** The offer as a notice with Sanitise…, or nothing. */
export function SanitiseOfferNotice({ offer }: { readonly offer: SanitiseOffer | undefined }): ReactNode {
  const text = offer === undefined ? undefined : offerText(offerCounts(offer.found));
  if (offer === undefined || text === undefined) return null;
  return (
    <div className="paper-sanitise-offer">
      <Notice tone="warning" title={text} />
      <Button size={26} onPress={offer.onSanitise}>
        {laterMessage("sanitise.offer.go")}
      </Button>
    </div>
  );
}
