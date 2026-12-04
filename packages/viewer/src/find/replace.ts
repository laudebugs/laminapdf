// Replace in a document (the find bar's Replace row): the matches of a search in the text runs a
// page shows, each named as the glyphs it covers, planned run by run and sent as one `replaceText`
// op, so the whole replace is one step to undo. Find's own matches come from the page's text
// layer, which has no glyph ranges, so this searches the runs itself with find's rules (`fold`);
// a match that crosses two runs can't be named and is not replaced.

import type { ContentTextRun, Op, ReplacementPlan, TextReplacement } from "@laminapdf/sdk";
import { type FindOptions, fold, foldQuery, matches } from "./fold.js";

/** What replacing needs of the viewer's engine and its pages. */
export interface ReplaceHost {
  readonly pageCount: number;
  /** The runs of text page `page` (0-based) shows, as its edits leave them. */
  textRuns(page: number): Promise<readonly ContentTextRun[]>;
  /** What each of `edits` would do, without doing it. */
  planReplaceText(edits: readonly TextReplacement[]): Promise<readonly ReplacementPlan[]>;
  /** The ID of page `page`, for an op. */
  pageId(page: number): string;
  /** Makes `ops` as one step named `label`. */
  apply(ops: readonly Op[], label: string): Promise<unknown>;
}

/** What a replace did: the matches replaced and the pages they were on, and the matches left as they were. */
export interface ReplaceReport {
  readonly replaced: number;
  /** The pages (0-based) with a replaced match, in order. */
  readonly pages: readonly number[];
  /** The matches that can't be replaced, each with its page and why (`content-not-editable`, `missing-glyph`, …). */
  readonly skipped: readonly { readonly page: number; readonly reason: string }[];
}

/** Where `query` is in `run`'s text, as `[start, end)` of its glyphs (a character is a glyph). */
export function glyphMatches(run: ContentTextRun, query: string, options: FindOptions): [number, number][] {
  const folded = fold(run.text, options);
  // `folded.from[i]` is the UTF-16 index in `run.text` that folded unit `i` came from.
  const glyphsBefore = (unit: number) => [...run.text.slice(0, unit)].length;
  return matches(folded.text, foldQuery(query, options), options.wholeWords === true).map(([start, end]) => {
    const first = folded.from[start] ?? 0;
    const last = folded.from[end - 1] ?? first;
    const lastChar = String.fromCodePoint(run.text.codePointAt(last) ?? 0);
    return [glyphsBefore(first), glyphsBefore(last + lastChar.length)];
  });
}

/** Every match of `query` in the runs of the pages, as the edits that replace each with `replacement`. */
export async function replacementsFor(
  host: ReplaceHost,
  query: string,
  options: FindOptions,
  replacement: string,
): Promise<TextReplacement[]> {
  const edits: TextReplacement[] = [];
  for (let page = 0; page < host.pageCount; page++) {
    for (const run of await host.textRuns(page)) {
      for (const [start, end] of glyphMatches(run, query, options)) {
        edits.push({
          page,
          run: { ...run.run, start: run.run.start + start, end: run.run.start + end },
          text: replacement,
        });
      }
    }
  }
  return edits;
}

/** Why a plan's match can't be replaced: the reason the error gives, else its code. */
function reasonOf(plan: ReplacementPlan): string {
  const data = plan.error?.data;
  const reason = typeof data?.reason === "string" ? data.reason : undefined;
  return reason ?? plan.error?.code ?? "unknown";
}

/**
 * Replaces every match of `query` with `replacement` as one step named `label`, leaving out the
 * matches that can't be replaced and saying which. Nothing is made when none can be.
 */
export async function replaceAll(
  host: ReplaceHost,
  query: string,
  options: FindOptions,
  replacement: string,
  label: string,
): Promise<ReplaceReport> {
  const edits = await replacementsFor(host, query, options, replacement);
  const plans = edits.length === 0 ? [] : await host.planReplaceText(edits);
  const replaceable: TextReplacement[] = [];
  const skipped: ReplaceReport["skipped"][number][] = [];
  edits.forEach((edit, i) => {
    const plan = plans[i];
    if (plan?.error === undefined) replaceable.push(edit);
    else skipped.push({ page: edit.page, reason: reasonOf(plan) });
  });
  if (replaceable.length === 0) return { replaced: 0, pages: [], skipped };
  const op: Op = {
    op: "replaceText",
    args: { edits: replaceable.map(({ page, run, text }) => ({ page: host.pageId(page), run, text })) },
  };
  await host.apply([op], label);
  return { replaced: replaceable.length, pages: [...new Set(replaceable.map((e) => e.page))], skipped };
}
