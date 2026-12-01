// Remove what a PDF hides before you share it: metadata, attachments, scripts and comments, with a
// report of every item removed. The save rewrites the whole file, so no earlier revision keeps what
// was removed.
import { Document } from "@laminapdf/sdk";

/** What removing every category took out of `bytes`, as text, and the file as it saves. */
export function sanitiseAFile(bytes: Uint8Array): { report: string; clean: Uint8Array<ArrayBuffer> } {
  using doc = Document.open(bytes);
  const { sanitised } = doc.sanitise();
  if (sanitised === undefined) throw new Error("a sanitise always reports");
  const lines = [
    `metadata: ${sanitised.metadata.length} removed`,
    `attachments: ${sanitised.attachments.length} removed`,
    `active-content: ${sanitised.activeContent.length} removed`,
    `annotations: ${sanitised.annotations.length} removed`,
    `history: ${sanitised.history.length} removed`,
    ...sanitised.warnings.map((w) => `warning: ${w.code}`),
  ];
  return { report: `${lines.join("\n")}\n`, clean: doc.save() };
}
