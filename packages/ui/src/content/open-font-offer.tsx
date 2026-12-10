// The edit-text inspector's offer of a file's open-source font: most PDFs hold a font's letters
// only as far as their pages need, so new letters can't be typed in it. When the font is open
// source, the offer gets it whole: found, getting, ready, or failed; a font that isn't open source
// gets a file or a near match instead.
import { Icon } from "@laminapdf/icons/react";
import type { ReactNode } from "react";
import { Button } from "../components/button.js";
import { ProgressBar } from "../components/progress.js";
import { laterMessage } from "../later-messages.js";

/** Where the offer of a block's whole font stands. */
export type OpenFontOffer =
  /** The font is open source and the mirror has it: Get it. */
  | {
      readonly kind: "found";
      /** The family the offer names: "Inter". */
      readonly family: string;
      /** Its licence, in words: "SIL Open Font License". */
      readonly licence: string;
      /** Gets the font's files. */
      readonly onGet: () => void;
    }
  /** Its files are on their way: how many of how many. */
  | {
      readonly kind: "getting";
      readonly family: string;
      readonly done: number;
      readonly total: number;
      /** Stops getting the font; the offer stands again. */
      readonly onCancel: () => void;
    }
  /** The person can type any letter the font has; Done puts the offer away. */
  | {
      readonly kind: "ready";
      readonly family: string;
      /** Puts the offer away. */
      readonly onDone: () => void;
    }
  /** The fetch failed (offline, say): the text is unchanged, and Get can be tried again. */
  | {
      readonly kind: "failed";
      readonly family: string;
      /** Tries getting the font again. */
      readonly onGet: () => void;
    }
  /** The font isn't open source: add its file, or use a bundled font that looks close. */
  | {
      readonly kind: "closed";
      readonly family: string;
      /** Opens the picker for a font file. */
      readonly onAddFont: () => void;
      /** A bundled font that looks close, and setting the block in it. */
      readonly near?: {
        readonly family: string;
        /** Sets the block in the near font. */
        readonly onUse: () => void;
      };
    };

/** The offer, under the inspector's notice; nothing when there is none. */
export function OpenFontPanel({ offer }: { readonly offer: OpenFontOffer | undefined }): ReactNode {
  if (offer === undefined) return null;
  const family = offer.family;
  switch (offer.kind) {
    case "found":
      return (
        <section
          className="paper-open-font"
          data-open-font="found"
          aria-label={laterMessage("content.openFont.get", { family })}
        >
          <div className="paper-open-font-lead">
            <Icon name="add-text" />
            <div>
              <p className="paper-open-font-text">{laterMessage("content.openFont.found", { family })}</p>
              <p className="paper-open-font-note">
                {laterMessage("content.openFont.licence", { family, licence: offer.licence })}
              </p>
            </div>
          </div>
          <Button size={30} variant="primary" icon="download" onPress={offer.onGet}>
            {laterMessage("content.openFont.get", { family })}
          </Button>
          <p className="paper-open-font-note">{laterMessage("content.openFont.source")}</p>
        </section>
      );
    case "getting":
      return (
        <section className="paper-open-font" data-open-font="getting" aria-busy="true">
          <div className="paper-open-font-row">
            <ProgressBar
              label={laterMessage("content.openFont.getting", { family })}
              value={(100 * offer.done) / Math.max(1, offer.total)}
            />
            <Button size={30} variant="ghost" onPress={offer.onCancel}>
              {laterMessage("content.openFont.cancel")}
            </Button>
          </div>
        </section>
      );
    case "ready":
      return (
        <section className="paper-open-font" data-open-font="ready" data-tone="positive">
          <p className="paper-open-font-text paper-open-font-ready" role="status">
            <Icon name="positive" /> {laterMessage("content.openFont.ready", { family })}
          </p>
          <p className="paper-open-font-note">{laterMessage("content.openFont.ready.detail", { family })}</p>
          <Button size={30} variant="primary" onPress={offer.onDone}>
            {laterMessage("content.done")}
          </Button>
        </section>
      );
    case "failed":
      return (
        <section className="paper-open-font" data-open-font="failed" data-tone="warning">
          <p className="paper-open-font-text" role="status">
            {laterMessage("content.openFont.failed", { family })}
          </p>
          <Button size={30} onPress={offer.onGet}>
            {laterMessage("content.openFont.retry")}
          </Button>
        </section>
      );
    case "closed":
      return (
        <section className="paper-open-font" data-open-font="closed" data-tone="neutral">
          <p className="paper-open-font-text">{laterMessage("content.openFont.closed", { family })}</p>
          <div className="paper-open-font-row">
            <Button size={30} onPress={offer.onAddFont}>
              {laterMessage("content.addFont")}
            </Button>
            {offer.near === undefined ? null : (
              <Button size={30} variant="ghost" onPress={offer.near.onUse}>
                {laterMessage("content.openFont.use", { family: offer.near.family })}
              </Button>
            )}
          </div>
        </section>
      );
  }
}
