// Sanitise document… (Paper G07) from opening the dialog to the report: the preview of what each
// category holds while the checklist shows "Looking through the file…", the preset and the ticks,
// the preview of the categories ticked (what Earlier versions holds depends on what else goes), the
// signatures the rewrite removes, the removal as one step, and then the scan of what it left. A
// category whose preview fails is shown as unavailable with the reason; the others go on. The app
// gives the calls (`SanitiseHost`): the web reader's document worker, the desktop's engine. A
// store, so the dialog and the report panel draw from one state.

import { laterMessage } from "../later-messages.js";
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
  type SanitiseCategoryName,
  type SanitisePreset,
  type SanitiseReportData,
  selectedCount,
  toggled,
  totalFound,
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
      /** The categories whose preview failed, each with why, in words: their rows can't be ticked. */
      readonly unavailable: ReadonlyMap<SanitiseCategoryName, string>;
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
  /** How many signatures the rewrite removes when the file is saved. */
  readonly signatures: number;
}

/** What the dialog and the report draw. */
export interface SanitiseState {
  readonly dialog: SanitiseDialogState;
  readonly selection: ReadonlySet<SanitiseCategoryName>;
  readonly preset: SanitisePreset;
  /**
   * The preview of the categories ticked, for the button's count and Earlier versions; undefined
   * while it is read again after the ticks changed.
   */
  readonly chosen: SanitiseReportData | undefined;
  /** The removal is running. */
  readonly busy: boolean;
  /** Why the last removal failed, in words (nothing was removed). */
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
  chosen: undefined,
  busy: false,
  error: undefined,
  report: undefined,
  reportOpen: false,
};

/** The categories the base module previews too: all but hidden content, which needs content editing. */
const BASE: readonly SanitiseCategoryName[] = ["history", "metadata", "attachments", "active-content", "annotations"];

/** The error codes with words of their own. */
const KNOWN_ERRORS = [
  "sanitise-incomplete",
  "sanitise-limit",
  "extract-module-not-loaded",
  "owner-password-required",
  "password-required",
  "encrypted-base",
  "edit-diverged",
  "document-not-shown",
] as const;

/**
 * Why a call failed, in words: the error's code (a Lamina PDF error's `code`, or one the desktop's
 * engine sends as its message) mapped to a sentence; anything else gets a general one. A raw
 * message never reaches the person.
 */
export function failureWords(error: unknown): string {
  const code = typeof error === "object" && error !== null ? (error as { code?: unknown }).code : undefined;
  const message = error instanceof Error ? error.message : "";
  const known =
    KNOWN_ERRORS.find((k) => k === code) ??
    // A worker's or engine's own failure carries the code it passed on in its message.
    KNOWN_ERRORS.find((k) => message.includes(`(${k})`) || message === k);
  return laterMessage(known === undefined ? "sanitise.error.other" : `sanitise.error.${known}`);
}

/** `into`, with the lists of `categories` taken from `from`. */
function merged(
  into: SanitiseReportData,
  from: SanitiseReportData,
  categories: readonly SanitiseCategoryName[],
): SanitiseReportData {
  const take = (category: SanitiseCategoryName) => categories.includes(category);
  return {
    ...into,
    metadata: take("metadata") ? from.metadata : into.metadata,
    annotations: take("annotations") ? from.annotations : into.annotations,
    attachments: take("attachments") ? from.attachments : into.attachments,
    activeContent: take("active-content") ? from.activeContent : into.activeContent,
    hiddenContent: take("hidden-content") ? from.hiddenContent : into.hiddenContent,
    hiddenKept: take("hidden-content") ? from.hiddenKept : into.hiddenKept,
    history: take("history") ? from.history : into.history,
    warnings: [...into.warnings, ...from.warnings.filter((w) => !into.warnings.some((v) => v.code === w.code))],
  };
}

/** How long the ticks rest before the categories ticked are previewed again, in ms. */
const SETTLE_MS = 150;

/** The Sanitise dialog's and report's store over `host`. */
export class SanitiseFlow {
  readonly #host: SanitiseHost;
  #state: SanitiseState = START;
  readonly #listeners = new Set<() => void>();
  /** Counts openings, so a preview that answers after its dialog closed is dropped. */
  #opening = 0;
  /** The preview of the ticks waits for them to rest. */
  #timer: ReturnType<typeof setTimeout> | undefined;
  /** A preview of the ticks is running: one at a time, and the last ticks are read again after it. */
  #reading = false;
  #again = false;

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
      chosen: undefined,
      error: undefined,
    });
    const unavailable = new Map<SanitiseCategoryName, string>();
    let preview: SanitiseReportData;
    try {
      preview = await this.#base(unavailable);
    } catch (error) {
      if (opening === this.#opening) this.#set({ dialog: { phase: "failed", reason: failureWords(error) } });
      return;
    }
    // Hidden content needs content editing (the web reader's extract-module copy): apart, so a
    // module that can't load leaves the other categories.
    try {
      const hidden = await this.#host.preview(["hidden-content"]);
      // A build without content editing keeps hidden content and says so: nothing to tick there.
      if (hidden.warnings.some((w) => w.code === "hidden-content-kept")) {
        unavailable.set("hidden-content", laterMessage("sanitise.error.hidden-content-kept"));
      } else preview = merged(preview, hidden, ["hidden-content"]);
    } catch (error) {
      unavailable.set("hidden-content", failureWords(error));
    }
    let selection = presetSelection(DEFAULT_PRESET, new Set());
    for (const category of unavailable.keys()) selection = toggled(selection, category, false);
    const signatures = await this.#host.signatures(chosenCategories(selection)).catch(() => 0);
    if (opening !== this.#opening) return;
    this.#set({ dialog: { phase: "ready", preview, signatures, unavailable }, selection });
    this.#settle();
  }

  /**
   * What the base categories hold: one preview, or, when that fails, one per category, each that
   * fails listed in `unavailable`. Throws when not even Earlier versions can be read.
   */
  async #base(unavailable: Map<SanitiseCategoryName, string>): Promise<SanitiseReportData> {
    try {
      return await this.#host.preview(BASE);
    } catch {
      let report = await this.#host.preview(["history"]);
      for (const category of BASE.filter((c) => c !== "history")) {
        try {
          report = merged(report, await this.#host.preview([category]), [category]);
        } catch (error) {
          unavailable.set(category, failureWords(error));
        }
      }
      return report;
    }
  }

  /** Closes the dialog without removing anything. */
  close(): void {
    this.#opening += 1;
    clearTimeout(this.#timer);
    this.#set({ dialog: { phase: "closed" }, busy: false, chosen: undefined });
  }

  /** Ticks what `preset` ticks, but the categories that are unavailable. */
  choosePreset(preset: SanitisePreset): void {
    let selection = presetSelection(preset, this.#state.selection);
    const { dialog } = this.#state;
    if (dialog.phase === "ready") for (const c of dialog.unavailable.keys()) selection = toggled(selection, c, false);
    this.#set({ preset, selection });
    this.#settle();
  }

  /** Ticks or unticks `category`; the preset follows. */
  tick(category: SanitiseCategoryName, on: boolean): void {
    const selection = toggled(this.#state.selection, category, on);
    this.#set({ selection, preset: presetOf(selection) });
    this.#settle();
  }

  /** Previews the categories ticked once the ticks rest. */
  #settle(): void {
    clearTimeout(this.#timer);
    this.#set({ chosen: undefined });
    this.#timer = setTimeout(() => void this.#readChosen(), SETTLE_MS);
  }

  async #readChosen(): Promise<void> {
    if (this.#reading) {
      this.#again = true;
      return;
    }
    this.#reading = true;
    try {
      do {
        this.#again = false;
        const { selection, dialog } = this.#state;
        if (dialog.phase !== "ready") return;
        const opening = this.#opening;
        // A preview that fails leaves the first one's counts, which every category had.
        const chosen = await this.#host.preview(chosenCategories(selection)).catch(() => dialog.preview);
        if (opening === this.#opening && this.#state.selection === selection) this.#set({ chosen });
      } while (this.#again);
    } finally {
      this.#reading = false;
    }
  }

  /** Removes what is ticked as one step, then scans what is left and shows the report. */
  async remove(): Promise<void> {
    const { dialog, selection, chosen } = this.#state;
    if (dialog.phase !== "ready" || chosen === undefined || this.#state.busy) return;
    const categories = chosenCategories(selection);
    this.#set({ busy: true, error: undefined });
    let report: SanitiseReportData;
    try {
      report = await this.#host.apply(categories);
    } catch (error) {
      this.#set({ busy: false, error: failureWords(error) });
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
      chosen: undefined,
      report: { report, preview: dialog.preview, left, at: new Date(), signatures: dialog.signatures },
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

/** How many items the dialog says the file holds: Earlier versions as the ticks' preview counts them, as their row does. */
export function foundCount(state: SanitiseState): number {
  const { dialog } = state;
  if (dialog.phase !== "ready") return 0;
  const { preview } = dialog;
  return totalFound(preview) - preview.history.length + (state.chosen ?? preview).history.length;
}

/**
 * Whether the dialog may say there is nothing hidden to remove: it found nothing, and read every
 * category. A category it couldn't read may hold anything, so its row stays, saying why.
 */
export function nothingHidden(state: SanitiseState): boolean {
  return state.dialog.phase === "ready" && state.dialog.unavailable.size === 0 && foundCount(state) === 0;
}

/** How many items the button removes: from the preview of the categories ticked; undefined while it is read. */
export function removeCount(state: SanitiseState): number | undefined {
  return state.chosen === undefined ? undefined : selectedCount(state.chosen, state.selection);
}

/** When a report was made, in words: "1 Dec 2026, 10:04". */
export function reportTime(at: Date): string {
  return new Intl.DateTimeFormat(undefined, { dateStyle: "medium", timeStyle: "short" }).format(at);
}

/** The report as text, as Copy as text puts it on the clipboard. */
export function sanitiseReportText(state: SanitiseReportState): string {
  return reportText(state.report, {
    when: reportTime(state.at),
    left: state.left,
    preview: state.preview,
    signatures: state.signatures,
  });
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
  const stem = name.replace(/\.pdf$/i, "").trim();
  const base = stem === "" ? "sanitise-report" : `${stem}-sanitise-report`;
  const [content, type, file] =
    format === "json"
      ? [reportJson(state.report, state.left), "application/json", `${base}.json`]
      : [sanitiseReportText(state), "text/plain", `${base}.txt`];
  const bytes = new TextEncoder().encode(content);
  const result = await (platform.saveExport?.(new Blob([bytes], { type }), file) ?? platform.saveAs(bytes, file));
  return result.saved;
}
