// The gallery's routes and the settings a URL can choose: plain data, shared with the Playwright
// specs (e2e/), which enumerate every combination they screenshot. No React here.

import { PALETTES, type PaletteName } from "@laminapdf/tokens";

/** One page of the gallery. */
export interface Route {
  /** The `route` URL parameter. */
  id: string;
  /** The page's heading. */
  title: string;
  /** The `@laminapdf/ui` components whose states from `@laminapdf/ui/testing` it shows. */
  components: readonly string[];
  /** Components it renders itself (overlays and the reader parts that need a controller). */
  renders?: readonly string[];
  /** Whether it shows page content, so it is drawn in every page appearance too. */
  pageRelated?: boolean;
  /**
   * The overlay states, one open at a time (the `state` URL parameter): modal overlays cover the
   * page, so each state gets its own screenshot.
   */
  states?: readonly string[];
}

/** Every route, in the design language's §7 order. */
export const ROUTES: readonly Route[] = [
  { id: "tokens", title: "Tokens", components: [] },
  { id: "icons", title: "Icons", components: [] },
  { id: "buttons", title: "Buttons", components: ["Button", "IconButton"] },
  { id: "toggles", title: "Toggles", components: ["ToggleButton", "ToolToggle"] },
  {
    id: "modes-and-tabs",
    title: "Mode switcher and tabs",
    components: ["ModeSwitcher", "SegmentedTabs", "DocumentTabs"],
  },
  {
    id: "fields",
    title: "Form controls",
    components: ["TextInput", "TextArea", "Select", "Checkbox", "RadioGroup", "Switch"],
  },
  {
    id: "pickers",
    title: "Swatches and appearance chips",
    components: ["SwatchGroup", "PageAppearanceChips", "PageAppearanceFields"],
    pageRelated: true,
  },
  {
    id: "feedback",
    title: "Badges, notices and toasts",
    components: ["Badge", "Notice", "Toast", "ProgressBar", "Skeletons", "EmptyState"],
  },
  {
    id: "status-bar",
    title: "Status bar items",
    components: ["StatusBarItem", "PageLabel", "NetworkIndicator", "RepairedNotice", "ShortcutChip"],
  },
  {
    id: "rail",
    title: "Thumbnails, outline, history and attachments",
    components: [
      "Thumbnail",
      "OutlineRow",
      "OutlineTree",
      "HistoryPanel",
      "ThreadsPanel",
      "BookmarkEditor",
      "AttachmentsPanel",
    ],
    pageRelated: true,
  },
  {
    id: "reader",
    title: "Reader chrome",
    components: [
      "ReaderTopBar",
      "EditArea",
      "SaveButton",
      "SaveStrip",
      "FindBar",
      "FindResults",
      "PageInput",
      "ZoomControl",
      "WholeFileDownload",
      "RepairDetails",
      "OpenFailure",
      "RemoteFailure",
      "OfflineNotice",
      "RestoreNotice",
      "CrashNotice",
      "RecentList",
    ],
  },
  { id: "network", title: "Network activity", components: ["NetworkActivityPanel", "SessionNetworkPanel"] },
  { id: "reader-mode", title: "Reader mode", components: ["ReaderView", "ReaderSettingsPanel"] },
  { id: "inspector", title: "Object inspector", components: ["ObjectInspector"] },
  {
    id: "reader-shell",
    title: "Reader shell",
    components: [],
    renders: ["ReaderShell", "OpenDropZone", "DropOverlay", "DebugMenu"],
  },
  {
    id: "shell-regions",
    title: "Shell regions",
    components: [],
    renders: ["ReaderShell", "LeftRail", "Inspector", "FocusModeItem", "PhoneBottomBar", "SelectionActionBar"],
  },
  {
    id: "dialogs",
    title: "Dialogs",
    components: [],
    renders: [
      "Dialog",
      "PasswordDialog",
      "ExternalLinkDialog",
      "PrintDialog",
      "PrintProgressDialog",
      "ExportDialog",
      "ExportProgressDialog",
      "ImagesToPdfDialog",
      "PropertiesDialog",
      "InitialViewDialog",
      "InstallDialog",
      "SettingsDialog",
      "ShortcutsDialog",
      "ViewSettingsButton",
      "RemoveSignaturesDialog",
      "SignatureDetails",
      "ConformanceDialog",
      "NamedDestinationsDialog",
      "ContentsPageDialog",
      "MoveToPageDialog",
      "BlankPagesDialog",
      "SignedPageDialog",
      "CropDialog",
      "ResizeDialog",
      "PageBoxesDialog",
      "PageLabelsDialog",
      "PagesFromFileDialog",
      "MergeDialog",
      "SplitDialog",
      "ExistsDialog",
      "LocateDifferentDialog",
      "CrashReportDialog",
      "CrashRecoveredDialog",
      "ProgramWarningDialog",
      "ExportCommentsDialog",
      "ImportCommentsDialog",
      "FlattenCommentsDialog",
      "CommentSummaryDialog",
    ],
    states: [
      "default",
      "form",
      "wide",
      "alert",
      "password",
      "external-link",
      "print",
      "print-restricted",
      "print-progress",
      "export",
      "export-progress",
      "export-failed",
      "images-to-pdf",
      "properties",
      "initial-view",
      "initial-view-action",
      "install",
      "settings",
      "shortcuts",
      "view-settings",
      "remove-signatures",
      "remove-signatures-copy",
      "signature-details",
      "conformance",
      "named-destinations",
      "contents-page",
      "move-to-page",
      "blank-pages",
      "signed-page",
      "crop",
      "crop-mixed",
      "resize",
      "page-boxes",
      "page-labels",
      "page-labels-clash",
      "insert-from-file",
      "insert-password",
      "merge",
      "merge-claims",
      "split",
      "extract",
      "files-exist",
      "locate-different",
      "crash-main",
      "crash-engine",
      "crash-report",
      "crash-tabs",
      "crash-tabs-report",
      "program-warning",
      "comments-export",
      "comments-export-markdown",
      "comments-import",
      "comments-import-warnings",
      "comments-import-failed",
      "comments-flatten",
      "comments-flatten-signed",
      "comments-flatten-history",
      "comments-flatten-certified",
      "comments-summary",
      "comments-summary-making",
      "comments-summary-done",
    ],
  },
  {
    id: "sheets",
    title: "Sheets",
    components: [],
    renders: ["BottomSheet", "MoreSheet"],
    states: ["medium", "large", "non-modal", "more"],
  },
  {
    id: "menus",
    title: "Menus, popovers and tooltips",
    components: [],
    renders: ["Menu", "MenuHelpShown", "MenuTrigger", "Popover", "PopoverTrigger", "Tooltip"],
    states: ["menu", "grouped", "popover", "tooltip"],
  },
  {
    id: "link-preview",
    title: "Link preview",
    components: [],
    renders: ["LinkPreview"],
    states: ["popover", "sheet"],
  },
  {
    id: "organise",
    title: "Organise mode",
    components: ["OrganiseToolbar", "PageGrid"],
  },
  {
    id: "comment",
    title: "Comment mode",
    components: [
      "CommentToolbar",
      "AnnotationInspector",
      "AnnotateBar",
      "OptionsStrip",
      "ToolShelf",
      "CommentsPanel",
      "CommentThreadDetail",
      "CommentThreadSummary",
    ],
  },
  {
    id: "fill-sign",
    title: "Fill & Sign",
    components: [
      "FormToolbar",
      "FieldsPanel",
      "XfaNotice",
      "ScriptNotice",
      "ScriptDetails",
      "InvalidEntriesDialog",
      "SubmitFormDialog",
      "FieldConflictDialog",
      "ExportFormDataDialog",
      "ResetFormDialog",
      "FlattenFormDialog",
      "ImportErrorDialog",
    ],
  },
  {
    id: "form-design",
    title: "Form design",
    components: [
      "FormDesignToolbar",
      "DesignFieldsPanel",
      "DesignInspector",
      "CalculationOrderDialog",
      "DesignTabOrderPanel",
      "DesignLabelTools",
      "SuggestionsPanel",
      "SuggestionInspector",
      "SuggestionsLeaveDialog",
    ],
  },
  {
    id: "edit-content",
    title: "Edit mode: add content",
    components: [
      "ContentToolbar",
      "ContentInspector",
      "ParagraphInspector",
      "SymbolPicker",
      "AltTextDialog",
      "UnsupportedImageDialog",
      "ClaimsStrip",
      "ClaimBadges",
      "ClaimsCheckDialog",
      "PageMarksDialog",
      "ManagePageMarksDialog",
    ],
  },
  {
    id: "sanitise",
    title: "Sanitise",
    components: ["SanitiseDialog", "SanitiseReportPanel"],
  },
  {
    id: "redact",
    title: "Redact",
    components: ["RedactToolbar", "RedactReviewPanel", "RedactInspector"],
  },
  {
    id: "protect",
    title: "Protect",
    components: [
      "ProtectDialog",
      "RemoveProtectionDialog",
      "ProtectionPanel",
      "ProtectionStatus",
      "CopyOutDialog",
      "PasswordField",
    ],
  },
  {
    id: "link-editor",
    title: "Link editor",
    components: ["LinkEditor"],
    renders: ["LinkPanel"],
    states: ["page", "web", "refused", "script"],
  },
  {
    id: "selection-toolbar",
    title: "Selection toolbar",
    components: [],
    renders: ["SelectionToolbar", "SelectionToolbarDivider"],
  },
  {
    id: "palette",
    title: "Command palette",
    components: [],
    renders: ["CommandPalette"],
    states: ["results", "empty"],
  },
  { id: "toasts", title: "Toast region", components: [], renders: ["ToastRegion"] },
];

/**
 * The UI themes the gallery draws (`data-theme`). `high-contrast` is the tokens' system-colour
 * theme (forced colours, the sites); the reader's High contrast is a palette.
 */
export const THEMES = ["light", "dark", "high-contrast"] as const;
/** The palettes the gallery draws (`data-palette`; Paper sets none), each in the light or dark theme. */
export const PALETTE_CHOICES: readonly ("paper" | PaletteName)[] = [
  "paper",
  ...(Object.keys(PALETTES) as PaletteName[]),
];
/** The page appearances (`data-page-appearance`), for page-related routes. */
export const APPEARANCES = ["original", "sepia", "dark", "high-contrast"] as const;
/** The densities (`DensityProvider`). */
export const DENSITIES = ["desktop", "touch"] as const;
/** The text directions (`dir` on the root). */
export const DIRECTIONS = ["ltr", "rtl"] as const;
/** Full motion, or reduced: nothing moves, fades stay (design language §7.0). */
export const MOTIONS = ["full", "reduce"] as const;

/** What the URL chooses. */
export interface Settings {
  route: string;
  theme: (typeof THEMES)[number];
  palette: (typeof PALETTE_CHOICES)[number];
  appearance: (typeof APPEARANCES)[number];
  density: (typeof DENSITIES)[number];
  dir: (typeof DIRECTIONS)[number];
  motion: (typeof MOTIONS)[number];
  state: string;
}

/** The settings when the URL leaves them out. */
const DEFAULTS: Settings = {
  route: "",
  theme: "light",
  palette: "paper",
  appearance: "original",
  density: "desktop",
  dir: "ltr",
  motion: "full",
  state: "",
};

/** `value` when it is one of `allowed`, else `fallback`. */
function oneOf<T extends string>(allowed: readonly T[], value: string | null, fallback: T): T {
  return allowed.find((a) => a === value) ?? fallback;
}

/** The settings a query string chooses: unknown values fall back to the defaults. */
export function parseSettings(search: string): Settings {
  const params = new URLSearchParams(search);
  return {
    route: params.get("route") ?? DEFAULTS.route,
    theme: oneOf(THEMES, params.get("theme"), DEFAULTS.theme),
    palette: oneOf(PALETTE_CHOICES, params.get("palette"), DEFAULTS.palette),
    appearance: oneOf(APPEARANCES, params.get("appearance"), DEFAULTS.appearance),
    density: oneOf(DENSITIES, params.get("density"), DEFAULTS.density),
    dir: oneOf(DIRECTIONS, params.get("dir"), DEFAULTS.dir),
    motion: oneOf(MOTIONS, params.get("motion"), DEFAULTS.motion),
    state: params.get("state") ?? DEFAULTS.state,
  };
}

/** The query string for `settings`, leaving out what equals the defaults. */
export function settingsQuery(settings: Partial<Settings>): string {
  const params = new URLSearchParams();
  for (const [key, value] of Object.entries(settings)) {
    if (value !== undefined && value !== DEFAULTS[key as keyof Settings]) params.set(key, value);
  }
  const query = params.toString();
  return query === "" ? "" : `?${query}`;
}
