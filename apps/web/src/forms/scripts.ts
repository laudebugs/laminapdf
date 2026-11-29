// The script report (Paper P02): what a form's scripts are, as the notice and its Details panel tell
// them. Lamina PDF runs none of them (ADR 0021); `formScripts` lists each with whether its helper
// call was done natively. No package value is imported, so the tests run in Node.

import type { FormScript } from "@laminapdf/sdk";
import { laterMessage, type ScriptReport, type ScriptRow } from "@laminapdf/ui/editing";

/** What fires a script, in words: "Format", "When it opens", "Named script hello". */
function triggerWords(trigger: string | null | undefined): string {
  if (!trigger) return "";
  if (trigger === "open" || trigger === "activate") return laterMessage(`form.scripts.trigger.${trigger}`);
  if (trigger.startsWith("named:")) return laterMessage("form.scripts.trigger.named", { name: trigger.slice(6) });
  if (trigger === "K" || trigger === "F" || trigger === "V" || trigger === "C") {
    return laterMessage(`form.scripts.trigger.${trigger}`);
  }
  return laterMessage("form.scripts.trigger.other", { key: trigger });
}

/** Where a script is: its field's name, its page, the document. */
function whereWords(script: FormScript): string {
  switch (script.owner) {
    case "field":
      return script.name ?? "";
    case "page":
      return laterMessage("form.scripts.where.page", { page: (script.page ?? 0) + 1 });
    case "annotation":
      return laterMessage("form.scripts.where.annotation", { page: (script.page ?? 0) + 1 });
    case "xfa":
      return laterMessage("form.scripts.where.xfa", { name: script.name ?? "" });
    default:
      return laterMessage("form.scripts.where.document");
  }
}

/** One script as a row of the panel. */
function rowOf(script: FormScript): ScriptRow {
  const state = script.state === "handled" ? "handled" : script.state === "xfa" ? "xfa" : "skipped";
  return { where: whereWords(script), what: triggerWords(script.trigger), state };
}

/**
 * The report for a form's `scripts`, or undefined when no script was skipped: a form whose scripts
 * are all handled has no notice (the status bar says "Scripts: 3 handled").
 */
export function reportOf(scripts: readonly FormScript[]): ScriptReport | undefined {
  const rows = scripts.map((s) => ({ script: s, row: rowOf(s) }));
  const skipped = rows.filter((r) => r.row.state !== "handled");
  if (skipped.length === 0) return undefined;
  const fields = [
    ...new Set(
      skipped.flatMap(({ script }) =>
        script.owner === "field" && typeof script.name === "string" ? [script.name] : [],
      ),
    ),
  ];
  return {
    handled: rows.length - skipped.length,
    skipped: skipped.length,
    fields,
    rows: [...skipped, ...rows.filter((r) => r.row.state === "handled")].map((r) => r.row),
  };
}

/** How many scripts were handled and skipped: the status bar's count. */
export function countScripts(scripts: readonly FormScript[]): { handled: number; skipped: number } {
  const handled = scripts.filter((s) => s.state === "handled").length;
  return { handled, skipped: scripts.length - handled };
}
