// What the Sanitise dialog and its report decide, apart from how they look (Paper G07): the
// categories in the order the dialog lists them, the presets and which categories each ticks, the
// counts a preview gives each row and the button, the words for each item a report lists, what
// stayed, and the report as text and JSON for Export report… and Copy as text. The report holds
// object numbers, PDF names and counts, never the document's text, and so do these words.

import { CATALOGUE_LOCALE, laterCountMessage, laterList, laterMessage } from "../later-messages.js";

/** A sanitise category, as the SDK's `SanitiseCategory` names it. */
export type SanitiseCategoryName =
  | "history"
  | "metadata"
  | "attachments"
  | "active-content"
  | "annotations"
  | "hidden-content";

/** One item a sanitise removes, as the SDK's `Removed`. */
export interface SanitiseItem {
  readonly kind: string;
  readonly object?: number | undefined;
  readonly holder?: number | undefined;
  /** The page an annotation or hidden content is on (0-based); a revision's number, oldest first. */
  readonly index?: number | undefined;
  readonly subtype?: string | undefined;
  readonly trigger?: string | undefined;
}

/** Hidden content a sanitise kept, and why, as the SDK's `KeptItem`. */
export interface SanitiseKept {
  readonly kind: string;
  readonly object?: number | undefined;
  readonly index?: number | undefined;
  readonly count: number;
}

/** What a sanitise changes besides, as the SDK's `SanitiseWarning`: its `code` and what it names. */
interface SanitiseNote {
  readonly code: string;
  readonly fields?: readonly number[] | undefined;
  readonly annotations?: readonly number[] | undefined;
  readonly pdfa?: number | undefined;
  readonly pdfua?: number | undefined;
}

/** A sanitise's report (`laminapdf.sanitise/1`), as the SDK's `SanitiseReport`. */
export interface SanitiseReportData {
  readonly schema: string;
  readonly categories: readonly SanitiseCategoryName[];
  readonly kept: readonly SanitiseCategoryName[];
  readonly metadata: readonly SanitiseItem[];
  readonly annotations: readonly SanitiseItem[];
  readonly attachments: readonly SanitiseItem[];
  readonly activeContent: readonly SanitiseItem[];
  readonly hiddenContent: readonly SanitiseItem[];
  readonly hiddenKept: readonly SanitiseKept[];
  readonly history: readonly SanitiseItem[];
  readonly warnings: readonly SanitiseNote[];
}

/** The categories in the order the dialog and the report list them; "Earlier versions" last. */
export const SANITISE_ROWS: readonly SanitiseCategoryName[] = [
  "metadata",
  "annotations",
  "attachments",
  "active-content",
  "hidden-content",
  "history",
];

/** The presets of the dialog's Preset select, in its order. */
export const SANITISE_PRESETS = ["custom", "sharing", "everything"] as const;

/** One of them. */
export type SanitisePreset = (typeof SANITISE_PRESETS)[number];

/** What each preset ticks: before sharing outside the organisation keeps the comments. */
const PRESET_TICKS: Readonly<Record<Exclude<SanitisePreset, "custom">, readonly SanitiseCategoryName[]>> = {
  sharing: ["metadata", "attachments", "active-content", "hidden-content", "history"],
  everything: SANITISE_ROWS,
};

/** The preset the dialog opens with. */
export const DEFAULT_PRESET: SanitisePreset = "sharing";

/** The categories `preset` ticks; Custom keeps `current`. Earlier versions are always ticked. */
export function presetSelection(
  preset: SanitisePreset,
  current: ReadonlySet<SanitiseCategoryName>,
): ReadonlySet<SanitiseCategoryName> {
  const ticks = preset === "custom" ? [...current] : PRESET_TICKS[preset];
  return new Set<SanitiseCategoryName>([...ticks, "history"]);
}

/** The preset `selection` matches, or Custom. */
export function presetOf(selection: ReadonlySet<SanitiseCategoryName>): SanitisePreset {
  for (const preset of ["sharing", "everything"] as const) {
    const ticks = PRESET_TICKS[preset];
    if (ticks.length === selection.size && ticks.every((c) => selection.has(c))) return preset;
  }
  return "custom";
}

/** `selection` with `category` ticked or not; Earlier versions can't be unticked. */
export function toggled(
  selection: ReadonlySet<SanitiseCategoryName>,
  category: SanitiseCategoryName,
  on: boolean,
): ReadonlySet<SanitiseCategoryName> {
  if (category === "history") return selection;
  const next = new Set(selection);
  if (on) next.add(category);
  else next.delete(category);
  return next;
}

/** What the report lists for `category`. */
export function itemsOf(report: SanitiseReportData, category: SanitiseCategoryName): readonly SanitiseItem[] {
  switch (category) {
    case "metadata":
      return report.metadata;
    case "annotations":
      return report.annotations;
    case "attachments":
      return report.attachments;
    case "active-content":
      return report.activeContent;
    case "hidden-content":
      return report.hiddenContent;
    case "history":
      return report.history;
  }
}

/** Every item the report lists, in every category. */
export function totalFound(report: SanitiseReportData): number {
  return SANITISE_ROWS.reduce((sum, category) => sum + itemsOf(report, category).length, 0);
}

/** How many items removing `selection` takes out, by the preview's counts. */
export function selectedCount(report: SanitiseReportData, selection: ReadonlySet<SanitiseCategoryName>): number {
  return SANITISE_ROWS.reduce(
    (sum, category) => sum + (selection.has(category) ? itemsOf(report, category).length : 0),
    0,
  );
}

/** The order the categories run in: the one the SDK's report keeps. */
export function chosenCategories(selection: ReadonlySet<SanitiseCategoryName>): SanitiseCategoryName[] {
  return SANITISE_ROWS.filter((category) => selection.has(category) || category === "history");
}

/** A category's name: "Scripts and actions". */
export function categoryName(category: SanitiseCategoryName): string {
  return laterMessage(`sanitise.category.${category}`);
}

/** "3 items". */
export function itemCount(count: number): string {
  return laterCountMessage(count, { one: "sanitise.items.one", many: "sanitise.items" }, { count: countText(count) });
}

/** `count` in the catalogues' digits, grouped: "99,800". */
export function countText(count: number): string {
  return new Intl.NumberFormat(CATALOGUE_LOCALE).format(count);
}

/** An item kind's words: "Highlight", "Script that runs when the file opens". */
function kindWords(item: SanitiseItem): string {
  if (item.kind === "hidden-text" && item.subtype !== undefined && HIDDEN_TEXT.has(item.subtype)) {
    return laterMessage(`sanitise.hiddenText.${item.subtype}` as Parameters<typeof laterMessage>[0]);
  }
  if (item.kind === "action" || item.kind === "trigger") {
    const action = actionWords(item.subtype);
    return item.kind === "trigger" && item.trigger !== undefined ? `${action} ${triggerWords(item.trigger)}` : action;
  }
  if (item.kind === "annotation" && item.subtype !== undefined && ANNOTATIONS.has(item.subtype)) {
    return laterMessage(`sanitise.annotation.${item.subtype}` as Parameters<typeof laterMessage>[0]);
  }
  // Every other subtype is a name the file chose, or a detail the words don't need.
  return LABELLED.has(item.kind)
    ? laterMessage(`sanitise.kind.${item.kind}` as Parameters<typeof laterMessage>[0])
    : laterMessage("sanitise.kind.other");
}

/** The annotation subtypes with words of their own. */
const ANNOTATIONS: ReadonlySet<string> = new Set([
  "Text",
  "FreeText",
  "Highlight",
  "Underline",
  "StrikeOut",
  "Squiggly",
  "Ink",
  "Square",
  "Circle",
  "Line",
  "Polygon",
  "PolyLine",
  "Stamp",
  "Caret",
  "FileAttachment",
  "Sound",
  "Popup",
]);

/** The action types with words of their own (`/S`). */
const ACTIONS: ReadonlySet<string> = new Set([
  "JavaScript",
  "Launch",
  "URI",
  "SubmitForm",
  "ImportData",
  "GoToR",
  "GoToE",
]);

/** What an action does: "Script", "Link to the web"; another type is an action. */
function actionWords(subtype: string | undefined): string {
  return subtype !== undefined && ACTIONS.has(subtype)
    ? laterMessage(`sanitise.action.${subtype}` as Parameters<typeof laterMessage>[0])
    : laterMessage("sanitise.kind.action");
}

/** The document and page events (`/AA` keys) with words of their own. */
const EVENTS: ReadonlySet<string> = new Set(["WC", "WS", "DS", "WP", "DP", "O", "C"]);

/** When a trigger fires: "that runs when the file opens", "that runs before the file closes". */
function triggerWords(trigger: string): string {
  if (trigger === "OpenAction") return laterMessage("sanitise.trigger.open");
  if (trigger === "JavaScript") return laterMessage("sanitise.trigger.named");
  if (trigger === "A") return laterMessage("sanitise.trigger.activate");
  const key = trigger.startsWith("AA/") ? trigger.slice(3) : "";
  return EVENTS.has(key)
    ? laterMessage(`sanitise.trigger.${key}` as Parameters<typeof laterMessage>[0])
    : laterMessage("sanitise.trigger.other");
}

/** The kinds with words of their own; another (a newer SDK's) is an other hidden item. */
const LABELLED: ReadonlySet<string> = new Set([
  "info",
  "xmp",
  "metadata-stream",
  "piece-info",
  "thumbnail",
  "last-modified",
  "annotation",
  "embedded-file",
  "associated-files",
  "collection",
  "action",
  "script",
  "external-reference",
  "xfa",
  "xfa-packet",
  "revision",
  "unreferenced-object",
  "trailer-entry",
  "layer-content",
  "off-page-content",
  "hidden-text",
  "optional-content-group",
  "alternate-text",
]);

/** The hidden text subtypes with words of their own. */
const HIDDEN_TEXT: ReadonlySet<string> = new Set(["low-contrast", "tiny", "covered", "off-page"]);

/**
 * Where an item is: " · page 3 · object 12", or the object that held it when it had no number of its
 * own (" · in object 1"); "" when nothing says.
 */
function where(item: {
  readonly kind: string;
  readonly index?: number | undefined;
  readonly object?: number | undefined;
  readonly holder?: number | undefined;
}): string {
  const parts: string[] = [];
  // A revision's index is its number, not a page.
  if (item.index !== undefined && item.kind !== "revision") {
    parts.push(laterMessage("sanitise.page", { page: item.index + 1 }));
  }
  if (item.object !== undefined) parts.push(laterMessage("sanitise.object", { object: item.object }));
  else if (item.holder !== undefined) parts.push(laterMessage("sanitise.holder", { object: item.holder }));
  return parts.map((p) => ` · ${p}`).join("");
}

/** One removed item in words: "Comment (Highlight) · page 3 · object 40". No document text. */
export function itemText(item: SanitiseItem): string {
  if (item.kind === "revision") {
    return laterMessage("sanitise.kind.revision.n", { n: (item.index ?? 0) + 1 });
  }
  return `${kindWords(item)}${where(item)}`;
}

/** The kept kinds with words of their own. */
const KEPT_KINDS: ReadonlySet<string> = new Set([
  "invisible-text",
  "clipped-text",
  "redaction-mark",
  "hidden-text-in-form",
  "undecided-layer",
  "layer-in-use",
  "not-removable",
  "unreadable-content",
  "form-field",
  "covered-by-annotation",
  "near-page-edge",
  "blended-text",
  "alternate-text-kept",
  "covered-text-width",
]);

/** Something hidden that stayed, in words: "Invisible text, 2 runs · page 1". */
export function keptText(item: SanitiseKept): string {
  const name = KEPT_KINDS.has(item.kind)
    ? laterMessage(`sanitise.kept.${item.kind}` as Parameters<typeof laterMessage>[0])
    : laterMessage("sanitise.kind.other");
  const count = item.count > 1 ? ` (${item.count})` : "";
  return `${name}${count}${where(item)}`;
}

/** `words` to follow another in a list: its first letter lower case, unless it starts an acronym ("XMP"). */
function inList(words: string): string {
  const [first = "", second = ""] = words;
  return second === second.toUpperCase() && /\p{L}/u.test(second) ? words : first.toLowerCase() + words.slice(1);
}

/** What a row says it found, in plain words: its kinds, each with how many when more than one. */
export function categoryDetail(report: SanitiseReportData, category: SanitiseCategoryName): string {
  const items = itemsOf(report, category);
  if (category === "history") {
    const versions = items.filter((i) => i.kind === "revision").length;
    const unused = items.length - versions;
    if (versions === 0) {
      return unused === 0
        ? laterMessage("sanitise.history.none")
        : laterCountMessage(unused, { one: "sanitise.history.onlyUnused.one", many: "sanitise.history.onlyUnused" });
    }
    const start = laterCountMessage(versions, { one: "sanitise.history.one", many: "sanitise.history" });
    return unused === 0
      ? start
      : `${start}${laterCountMessage(unused, { one: "sanitise.history.unused.one", many: "sanitise.history.unused" })}`;
  }
  if (items.length === 0) return laterMessage("sanitise.none");
  const counts = new Map<string, number>();
  for (const item of items) {
    // Triggers count by what they run, not by what fires them.
    const words = kindWords(item.kind === "trigger" ? { ...item, trigger: undefined } : item);
    counts.set(words, (counts.get(words) ?? 0) + 1);
  }
  return laterList([...counts].map(([words, n], i) => `${i === 0 ? words : inList(words)}${n > 1 ? ` (${n})` : ""}`));
}

/** A warning a row shows: the dynamic XFA form's, on Scripts and actions. */
export function rowWarning(report: SanitiseReportData, category: SanitiseCategoryName): string | undefined {
  if (category === "active-content" && report.warnings.some((w) => w.code === "xfa-only-content-removed")) {
    return laterMessage("sanitise.xfa");
  }
  return undefined;
}

/** What the removals change besides, as notes under the report's summary. */
export function reportNotes(report: SanitiseReportData, signatures = 0): string[] {
  const signed =
    signatures === 0
      ? []
      : [laterCountMessage(signatures, { one: "sanitise.note.signatures.one", many: "sanitise.note.signatures" })];
  return [
    ...signed,
    ...report.warnings.flatMap((w) => {
      switch (w.code) {
        case "field-formatting-removed":
          return [
            laterCountMessage(w.fields?.length ?? 0, {
              one: "sanitise.note.formatting.one",
              many: "sanitise.note.formatting",
            }),
          ];
        case "xfa-only-content-removed":
          return [laterMessage("sanitise.note.xfa")];
        case "conformance-claim-removed":
          return [laterMessage("sanitise.note.claim")];
        case "hidden-content-kept":
          return [laterMessage("sanitise.note.hiddenKept")];
        default:
          // Redaction marks kept are listed in the Kept section.
          return [];
      }
    }),
  ];
}

/** The categories a report removed something from, with their items: the report's sections but Kept. */
export function removedSections(
  report: SanitiseReportData,
): { readonly category: SanitiseCategoryName; readonly items: readonly SanitiseItem[] }[] {
  return SANITISE_ROWS.filter((c) => report.categories.includes(c))
    .map((category) => ({ category, items: itemsOf(report, category) }))
    .filter((section) => section.items.length > 0);
}

/** How many lines of a list the dialog and the report show; an export keeps every one. */
const SHOWN = 200;

/** The first lines of `list` to show, and how many more there are. */
export function capped<T>(list: readonly T[]): { readonly shown: readonly T[]; readonly more: number } {
  return { shown: list.slice(0, SHOWN), more: Math.max(0, list.length - SHOWN) };
}

/** The words of the first items of `items` to show, and how many more: only those shown are put in words. */
export function shownItems(items: readonly SanitiseItem[]): {
  readonly lines: readonly string[];
  readonly more: number;
} {
  const { shown, more } = capped(items);
  return { lines: shown.map(itemText), more };
}

/** What a capped list says after its last line: "and 99,800 more". */
export function moreText(more: number): string {
  return laterMessage("sanitise.more", { count: countText(more) });
}

/** How many items the report removed, earlier versions included. */
export function removedCount(report: SanitiseReportData): number {
  return removedSections(report).reduce((sum, s) => sum + s.items.length, 0);
}

/**
 * The report's Kept section: each category left alone with what the preview found in it, then the
 * unapplied redactions and the rest of the hidden content that stayed.
 */
export function keptLines(report: SanitiseReportData, preview: SanitiseReportData | undefined): string[] {
  // A category left alone that held nothing kept nothing: it isn't listed.
  const left = SANITISE_ROWS.filter(
    (c) => report.kept.includes(c) && (preview === undefined || itemsOf(preview, c).length > 0),
  );
  const categories = left.map((category) => {
    const found = preview === undefined ? undefined : itemsOf(preview, category).length;
    return found === undefined
      ? laterMessage("sanitise.kept.category.unknown", { name: categoryName(category) })
      : laterMessage("sanitise.kept.category", { name: categoryName(category), count: itemCount(found) });
  });
  return [...categories, ...report.hiddenKept.map(keptText)];
}

/** How many items the Kept section holds: what the categories left alone held, and the hidden content kept. */
export function keptCount(report: SanitiseReportData, preview: SanitiseReportData | undefined): number {
  const categories = SANITISE_ROWS.filter((c) => report.kept.includes(c));
  const held = preview === undefined ? 0 : categories.reduce((sum, c) => sum + itemsOf(preview, c).length, 0);
  return held + report.hiddenKept.length;
}

/**
 * What the scan after the removals found still in the categories that ran: earlier versions go at
 * the save, so they aren't counted. Zero is the report's positive summary.
 */
export function leftAfter(report: SanitiseReportData, scan: SanitiseReportData): number {
  return report.categories
    .filter((c) => c !== "history")
    .reduce((sum, category) => sum + itemsOf(scan, category).length, 0);
}

/** The report's summary sentence after the count: the scan's result. */
export function scanSentence(left: number | undefined): string {
  if (left === undefined) return laterMessage("sanitise.scan.unknown");
  return left === 0
    ? laterMessage("sanitise.scan.clean")
    : laterCountMessage(left, { one: "sanitise.scan.left.one", many: "sanitise.scan.left" });
}

/** The names an item's `subtype` and `trigger` may carry in an export; any other is `other`. */
const EXPORTED_NAMES: ReadonlySet<string> = new Set([
  ...ANNOTATIONS,
  ...ACTIONS,
  ...HIDDEN_TEXT,
  ...[...EVENTS].map((e) => `AA/${e}`),
  "OpenAction",
  "A",
  "text",
  "path",
  "image",
  "form",
  "shading",
  "xobject",
  "F",
  "Movie",
]);

/** `name` as an export writes it: a known name, else `other` (a file may write anything there). */
function exportedName(name: string | undefined): string | undefined {
  return name === undefined ? undefined : EXPORTED_NAMES.has(name) ? name : "other";
}

/** One removed item as an export writes it, field by field. */
function exportedItem(item: SanitiseItem): Record<string, string | number> {
  const out: Record<string, string | number> = { kind: LABELLED.has(item.kind) ? item.kind : "other" };
  if (item.object !== undefined) out.object = item.object;
  if (item.holder !== undefined) out.holder = item.holder;
  if (item.index !== undefined) out.index = item.index;
  const subtype = exportedName(item.subtype);
  if (subtype !== undefined) out.subtype = subtype;
  const trigger = exportedName(item.trigger);
  if (trigger !== undefined) out.trigger = trigger;
  return out;
}

/**
 * The report as Export report… writes it as JSON: the `laminapdf.sanitise/1` report, built field by
 * field with every name the file chose replaced by `other`, and the scan's result.
 */
export function reportJson(report: SanitiseReportData, left: number | undefined): string {
  const out = {
    schema: report.schema,
    categories: report.categories,
    kept: report.kept,
    metadata: report.metadata.map(exportedItem),
    annotations: report.annotations.map(exportedItem),
    attachments: report.attachments.map(exportedItem),
    activeContent: report.activeContent.map(exportedItem),
    hiddenContent: report.hiddenContent.map(exportedItem),
    hiddenKept: report.hiddenKept.map((k) => ({
      kind: KEPT_KINDS.has(k.kind) ? k.kind : "other",
      ...(k.object === undefined ? {} : { object: k.object }),
      ...(k.index === undefined ? {} : { index: k.index }),
      count: k.count,
    })),
    history: report.history.map(exportedItem),
    warnings: report.warnings.map((w) => ({
      code: w.code,
      ...(w.fields === undefined ? {} : { fields: w.fields }),
      ...(w.annotations === undefined ? {} : { annotations: w.annotations }),
      ...(w.pdfa === undefined ? {} : { pdfa: w.pdfa }),
      ...(w.pdfua === undefined ? {} : { pdfua: w.pdfua }),
    })),
    scan: left === undefined ? null : { left },
  };
  return `${JSON.stringify(out, null, 2)}\n`;
}

/**
 * The report as text, for Copy as text and Export report… as text: the summary, each category's
 * items, the Kept section and the notes. `when` is the time it was made, already in words.
 */
export function reportText(
  report: SanitiseReportData,
  details: {
    readonly when: string;
    readonly left: number | undefined;
    readonly preview?: SanitiseReportData | undefined;
    /** How many signatures the rewrite removes when the file is saved. */
    readonly signatures?: number | undefined;
  },
): string {
  const lines = [
    laterMessage("sanitise.report.title"),
    details.when,
    "",
    `${laterCountMessage(removedCount(report), { one: "sanitise.removed.one", many: "sanitise.removed" })} ${scanSentence(details.left)}`,
  ];
  for (const note of reportNotes(report, details.signatures ?? 0)) lines.push(note);
  for (const { category, items } of removedSections(report)) {
    lines.push("", `${categoryName(category)}: ${items.length}`);
    for (const item of items) lines.push(`- ${itemText(item)}`);
  }
  const kept = keptLines(report, details.preview);
  if (kept.length > 0) {
    lines.push("", laterMessage("sanitise.kept"));
    for (const line of kept) lines.push(`- ${line}`);
  }
  return `${lines.join("\n")}\n`;
}
