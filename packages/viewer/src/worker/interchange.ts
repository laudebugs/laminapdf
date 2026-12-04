// Comments to and from other apps, and the comment summary, in the document worker.
// Export and the import preview read the extract module's document, which follows the edit
// session, so they give the document as it is now, edits included. Import is an edit (edit.ts's
// `importComments`). The summary is a new document, laid out by the open model in the text module
// (which has the fonts), so an encrypted file is read with the password it opened with and any
// permissions password given since. The worker may first move the model to its text-module copy,
// which has the same history and rights. The summary adds no edit, and the page only ever holds
// its saved bytes.

import type { ExportCommentsOptions, ImportCommentsOptions, ImportSummary } from "@laminapdf/sdk";
import { Font } from "@laminapdf/sdk";
import type { CommentSummaryRequest, MadeSummary } from "../protocol.js";
import { current, switchToTextCopy, textModel } from "./document.js";
import { serial } from "./edit.js";

/** Document `id`'s comments as a file in the format `options` name, as its edits leave them; the PDF doesn't change. */
export function exportComments(options: ExportCommentsOptions, id: number, signal: AbortSignal): Promise<Uint8Array> {
  return serial(current(id), async () => {
    const model = await textModel(signal);
    return model.ensure(() => model.exportAnnotations(options), { signal });
  });
}

/**
 * What importing `bytes` into document `id` would do, without doing it.
 *
 * @throws `interchange-malformed`, `interchange-unknown-format`, `interchange-dtd`,
 *   `interchange-too-large`.
 */
export function previewImport(
  bytes: Uint8Array,
  options: ImportCommentsOptions,
  id: number,
  signal: AbortSignal,
): Promise<ImportSummary> {
  return serial(current(id), async () => {
    const model = await textModel(signal);
    return model.ensure(() => model.previewImport(bytes, options), { signal });
  });
}

/**
 * A summary of document `id`'s comments as its edits leave them. The model becomes its
 * text-module copy if it isn't one yet, as for a text box in any font. The worker runs the
 * summary as one call, not a stepped job, so a cancel only drops the answer: the call stops
 * waiting and the bytes are let go. A cancel during the move to the text copy takes effect
 * once the copy is open.
 *
 * @throws `missing-glyph` for text no given font draws, `font-not-embedded`, `invalid-font`,
 *   `limit-exceeded`; the text module's load error; an Error when the file's bytes were let go,
 *   so no text copy can open.
 */
export function commentSummary(request: CommentSummaryRequest, id: number, signal: AbortSignal): Promise<MadeSummary> {
  const opened = current(id);
  return serial(opened, async () => {
    await switchToTextCopy(opened, true);
    signal.throwIfAborted();
    const { model } = opened;
    const [font, ...fallbacks] = request.fonts.map((face) => Font.fromBytes(face));
    if (font === undefined) throw new Error("a comment summary needs a font");
    const { fonts: _, ...asked } = request;
    const summary = await model.ensure(() => model.commentSummary({ ...asked, font, fallbacks }), { signal });
    try {
      const warnings = summary.warnings.map(({ code, data }) => ({ code, ...(data === undefined ? {} : { data }) }));
      signal.throwIfAborted();
      return { bytes: summary.save(), warnings };
    } finally {
      summary.free();
    }
  });
}
