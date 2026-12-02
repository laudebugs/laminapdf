// Sanitise document… (Paper G07) from opening the dialog to the report: the preview of every
// category while the checklist shows "Looking through the file…", the preset and the ticks, the
// signatures the rewrite removes, the removal as one step, and then the scan of what it left. The
// app gives the calls (`SanitiseHost`): the web reader's document worker, the desktop's engine. A
// store, so the dialog and the report panel draw from one state.

import type { Platform } from "../platform/types.js";
import {
  chosenCategories,
  DEFAULT_PRESET,
  leftAfter,
  presetOf,
  presetSelection,
  removedCount,
  reportJson,
  reportText,
  SANITISE_ROWS,
  type SanitiseCategoryName,
  type SanitisePreset,
  type SanitiseReportData,
  toggled,
} from "./sanitise.js";

/** What the flow asks of the app. */
export interface SanitiseHost {
  /** What a sanitise of `categories` would remove, with nothing removed. */
  preview(categories: readonly SanitiseCategoryName[]): Promise<SanitiseReportData>;
  /** How many signatures a sanitise of `categories` breaks (the rewrite removes them). */
  signatures(categories: readonly SanitiseCategoryName[]): Promise<number>;
  /** Sanitises `categories` as one step of the edit session; resolves to what it removed. */
  apply(categories: readonly SanitiseCategoryName[]): Promise<SanitiseReportData>;
  /** Told once a sanitise removed `count` items, for the toast with its Undo. */
  removed(count: number): void;
}

/** The dialog's state. */
export type SanitiseDialogState =
  | { readonly phase: "closed" }
  | { readonly phase: "scanning" }
  | {
      readonly phase: "ready";
      /** What every category holds. */
      readonly preview: SanitiseReportData;
      /** How many signatures removing breaks. */
      readonly signatures: number;
    }
  | { readonly phase: "failed"; readonly reason: string };

/** A sanitise's report, kept until the file closes. */
export interface SanitiseReportState {
  readonly report: SanitiseReportData;
  /** What the dialog's preview found, for the Kept section's counts. */
  readonly preview: SanitiseReportData;
  /** What the scan after the removal still found in the removed categories; undefined when it couldn't run. */
  readonly left: number | undefined;
  /** When the removal was made. */
  readonly at: Date;
}

/** What the dialog and the report draw. */
export interface SanitiseState {
  readonly dialog: SanitiseDialogState;
  readonly selection: ReadonlySet<SanitiseCategoryName>;
  readonly preset: SanitisePreset;
  /** The removal is running. */
  readonly busy: boolean;
  /** Why the last removal failed (nothing was removed). */
  readonly error: string | undefined;
  /** The last sanitise's report, while the panel shows it. */
  readonly report: SanitiseReportState | undefined;
  /** Whether the report panel shows. */
  readonly reportOpen: boolean;
}

const START: SanitiseState = {
  dialog: { phase: "closed" },
  selection: presetSelection(DEFAULT_PRESET, new Set()),
  preset: DEFAULT_PRESET,
  busy: false,
  error: undefined,
  report: undefined,
  reportOpen: false,
};

/** Why a call failed, in its own words. */
function reasonOf(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

/** The Sanitise dialog's and report's store over `host`. */
export class SanitiseFlow {
  readonly #host: SanitiseHost;
  #state: SanitiseState = START;
  readonly #listeners = new Set<() => void>();
  /** Counts openings, so a preview that answers after its dialog closed is dropped. */
  #opening = 0;

  constructor(host: SanitiseHost) {
    this.#host = host;
  }

  /** What the dialog and the report draw now. */
  getState(): SanitiseState {
    return this.#state;
  }

  /** Calls `listener` after each change; returns the function that stops it. */
  subscribe(listener: () => void): () => void {
    this.#listeners.add(listener);
    return () => this.#listeners.delete(listener);
  }

  #set(next: Partial<SanitiseState>): void {
    this.#state = { ...this.#state, ...next };
    for (const listener of [...this.#listeners]) listener();
  }

  /** Opens the dialog at the default preset and looks through the file. */
  async open(): Promise<void> {
    const opening = ++this.#opening;
    this.#set({
      dialog: { phase: "scanning" },
      selection: presetSelection(DEFAULT_PRESET, new Set()),
      preset: DEFAULT_PRESET,
      error: undefined,
    });
    try {
      const [preview, signatures] = await Promise.all([
        this.#host.preview(SANITISE_ROWS),
        this.#host.signatures(SANITISE_ROWS),
      ]);
      if (opening === this.#opening) this.#set({ dialog: { phase: "ready", preview, signatures } });
    } catch (error) {
      if (opening === this.#opening) this.#set({ dialog: { phase: "failed", reason: reasonOf(error) } });
    }
  }

  /** Closes the dialog without removing anything. */
  close(): void {
    this.#opening += 1;
    this.#set({ dialog: { phase: "closed" }, busy: false });
  }

  /** Ticks what `preset` ticks. */
  choosePreset(preset: SanitisePreset): void {
    this.#set({ preset, selection: presetSelection(preset, this.#state.selection) });
  }

  /** Ticks or unticks `category`; the preset follows. */
  tick(category: SanitiseCategoryName, on: boolean): void {
    const selection = toggled(this.#state.selection, category, on);
    this.#set({ selection, preset: presetOf(selection) });
  }

  /** Removes what is ticked as one step, then scans what is left and shows the report. */
  async remove(): Promise<void> {
    const { dialog, selection } = this.#state;
    if (dialog.phase !== "ready" || this.#state.busy) return;
    const categories = chosenCategories(selection);
    this.#set({ busy: true, error: undefined });
    let report: SanitiseReportData;
    try {
      report = await this.#host.apply(categories);
    } catch (error) {
      this.#set({ busy: false, error: reasonOf(error) });
      return;
    }
    // The scan after the removal: the same preview, which must find nothing left but the earlier
    // versions, which go when the file is saved.
    const left = await this.#host.preview(categories).then(
      (scan) => leftAfter(report, scan),
      () => undefined,
    );
    this.#opening += 1;
    this.#set({
      busy: false,
      dialog: { phase: "closed" },
      report: { report, preview: dialog.preview, left, at: new Date() },
      reportOpen: true,
    });
    this.#host.removed(removedCount(report));
  }

  /** Shows the last report again. */
  showReport(): void {
    if (this.#state.report !== undefined) this.#set({ reportOpen: true });
  }

  /** Hides the report panel; the report is kept until the file closes. */
  closeReport(): void {
    this.#set({ reportOpen: false });
  }

  /** The step was undone: the report no longer describes the file. */
  forget(): void {
    this.#set({ report: undefined, reportOpen: false });
  }
}

/** When a report was made, in words: "1 Dec 2026, 10:04". */
export function reportTime(at: Date): string {
  return new Intl.DateTimeFormat(undefined, { dateStyle: "medium", timeStyle: "short" }).format(at);
}

/** The report as text, as Copy as text puts it on the clipboard. */
export function sanitiseReportText(state: SanitiseReportState): string {
  return reportText(state.report, { when: reportTime(state.at), left: state.left, preview: state.preview });
}

/**
 * Offers the report for saving as `format`, named after the file (`name`, its `.pdf` dropped):
 * JSON or text, with object numbers and counts and none of the document's text. True when saved.
 */
export async function saveSanitiseReport(
  platform: Platform,
  state: SanitiseReportState,
  format: "json" | "text",
  name: string,
): Promise<boolean> {
  const base = `${name.replace(/\.pdf$/i, "")}-sanitise-report`;
  const [content, type, file] =
    format === "json"
      ? [reportJson(state.report, state.left), "application/json", `${base}.json`]
      : [sanitiseReportText(state), "text/plain", `${base}.txt`];
  const bytes = new TextEncoder().encode(content);
  const result = await (platform.saveExport?.(new Blob([bytes], { type }), file) ?? platform.saveAs(bytes, file));
  return result.saved;
}
