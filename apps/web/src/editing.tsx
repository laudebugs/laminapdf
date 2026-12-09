// The edit session in the reader (Paper O01): the view's session (`viewer.edits`) in the commands'
// context, with the shell's handlers for Show history and turning the current page; the More
// menu's edit items; the History tab once an edit was made; the browser tab's "•" while there are
// unsaved changes, and the browser's own prompt when the tab closes (`beforeunload`); saving (Save,
// Save as…, Save as optimised, and Download a copy with the edits, in save-flow.ts) and the strip
// under the top bar that says how the file saves. What waits
// until a document is open (the commands, toasts, the close confirmation, the tools) is in
// editing-runtime.tsx, which loads then, with the History tab's panel, so none of it is in the
// startup script (#380).

import { COMMENT_INSPECTOR, COMMENTS_PANEL } from "@laminapdf/comment/inspector-id";
import { CONTENT_INSPECTOR } from "@laminapdf/content/inspector-id";
import {
  type CommandRegistry,
  type EditControls,
  type GatedEntry,
  type KeyPlatform,
  type ModeRegistry,
  type Platform,
  pageLabel,
  type RailTab,
  type ShellLayout,
  StatusBarItem,
  sessionStarted,
  type ToastQueue,
  useCommands,
  useLatest,
  usePhone,
  useStoreState,
} from "@laminapdf/ui";
import type { ProtectFlow } from "@laminapdf/ui/editing";
import type { Viewer } from "@laminapdf/viewer";
import { type ReactNode, useCallback, useEffect, useMemo, useState, useSyncExternalStore } from "react";
import type { EditMenuId } from "./edit-menu.ts";
import { FORM_DESIGN, FORM_DESIGN_INSPECTOR } from "./forms/design/ids.ts";
import type { PageInfo } from "./outline.ts";
import { REDACT_INSPECTOR } from "./redact/ids.ts";
import type { SaveFlow } from "./save-flow.ts";
import { PROTECTION_PANEL, SANITISE_REPORT } from "./security/inspector-id.ts";
import type { Engine } from "./session.ts";

/** The History tab's id in the rail. */
export const HISTORY_TAB = "history";

/** The runtime and the History tab's panel load once a document is open (later.ts). */
/** What later.ts exports. */
type Later = typeof import("./later.ts");

export type { EditMenuId } from "./edit-menu.ts";

/**
 * later.ts once a document is open (undefined until it has loaded): one import, read directly,
 * which costs the startup script less than a React.lazy wrapper per part. A chunk that can't load
 * (a lost connection) is reported, and the parts it holds stay away.
 */
function useLater(open: boolean): Later | undefined {
  const [later, setLater] = useState<Later | undefined>(undefined);
  useEffect(() => {
    if (open && later === undefined) void loadLater().then(setLater, reportError);
  }, [open, later]);
  return later;
}

/** Loads later.ts: outside the hook, as the React Compiler can't compile a function with an `import()` in it. */
function loadLater(): Promise<Later> {
  return import("./later.ts");
}

/** A store's subscribe with nothing to hear, for the session while no document is open. */
const NOTHING_TO_HEAR = () => () => undefined;

/** The delegated edit commands' handlers: Show history, Initial view…, the thread parts, turning the current page, and the saves. */
export type EditActions = Readonly<
  Partial<
    Record<
      | "edit.history"
      | "organise.initial-view"
      | "edit.check-claims"
      | "pages.rotate-right"
      | "pages.rotate-left"
      | "pages.delete"
      | "pages.duplicate"
      | "pages.reverse"
      | "pages.move-to"
      | "pages.insert-blank"
      | "pages.select-all"
      | "file.save"
      | "file.save-as"
      | "file.save-optimised"
      | "file.save-copy"
      | "nav.next-thread-part"
      | "nav.previous-thread-part"
      | "security.sanitise"
      | "security.protect"
      | "security.remove-protection"
      | "security.enter-permissions-password",
      () => void
    >
  >
>;

/** No handlers, before the edit commands load. */
const NO_ACTIONS: EditActions = {};

/** What the reader gets from `useEditing`. */
export interface Editing {
  /** The open document's session, for the commands, the top bar and the History tab. */
  readonly edits: EditControls | undefined;
  /** Handlers of the delegated edit commands. */
  readonly actions: EditActions;
  /** later.ts, once a document is open and it has loaded. */
  readonly later: Later | undefined;
  /**
   * The top bar's editing parts while a document is open: the save state, Undo and Redo after the
   * file name (`editArea`), and Save, its last control.
   */
  readonly topBar: { readonly editArea?: ReactNode; readonly save?: ReactNode };
  /** The top bar's mode switcher, once later.ts has loaded and a second mode is registered. */
  readonly modeArea: ReactNode;
  /** The strip under the top bar: how the file saves, and a save that failed. */
  readonly notice: ReactNode;
  /** The History tab, once the document has an edit session. */
  readonly tab: RailTab | undefined;
  /** The Fields tab while Fill & Sign or Form design is the mode (P01, P05), the Review tab while Redact is (G08). */
  readonly fields: RailTab | undefined;
  /** The status bar's form note, once later.ts has loaded and the document has a form. */
  readonly formStatus: ReactNode;
  /** The status bar's claim badge, while an edit breaks a standard the file claims. */
  readonly claimStatus: ReactNode;
  /** The status bar's security item, while the file is protected (G06). */
  readonly protectStatus: ReactNode;
  /** Comment mode's inspector, while its selection holds the shell's inspector. */
  readonly inspector: ReactNode;
  /** Whether the document has changes no save has written. */
  readonly unsaved: boolean;
  /** What the Attachments tab works with (O14): whether Organise is on, and how to save, pick and say. */
  readonly attachments: AttachmentsContext;
  /**
   * What runs while a document is open, given the commands' registry: the edit commands, the
   * toasts, the tools, and the confirmation before a document with unsaved changes closes.
   */
  readonly runtime: (registry: CommandRegistry) => ReactNode;
}

/** The open document's saving, once later.ts has loaded; the file name it names is read when a save runs (Save as… changes it). */
function useSaveFlow(
  reader: {
    readonly engine: Engine;
    readonly viewer: Viewer | undefined;
    readonly platform: Platform;
    readonly toasts: ToastQueue;
    readonly fileName: string | undefined;
  },
  later: Later | undefined,
): SaveFlow | undefined {
  const { engine, viewer, platform, toasts } = reader;
  const name = useLatest(reader.fileName);
  return useMemo(
    () =>
      later === undefined || viewer === undefined
        ? undefined
        : new later.SaveFlow({ engine, viewer, platform, toasts, fileName: () => name.current ?? "" }),
    [engine, viewer, platform, toasts, later, name],
  );
}

/**
 * The Organise mode's state for this document, and whether it is the mode: the page commands act on
 * the grid's selection then.
 */
function useOrganise(
  later: Later | undefined,
  engine: Engine,
  viewer: Viewer | undefined,
  toasts: ToastQueue,
  modes: ModeRegistry,
  platform: Platform,
  flow: SaveFlow | undefined,
) {
  const organise = useMemo(
    () =>
      later === undefined || viewer === undefined || flow === undefined
        ? undefined
        : new later.OrganiseController(engine, viewer, toasts, platform, flow),
    [later, viewer, engine, toasts, platform, flow],
  );
  const organising = useSyncExternalStore(
    (listener) => modes.subscribe(listener),
    () => modes.getState().current === "organise",
  );
  return { organise, organising };
}

/** What the Attachments tab (O14) works with besides the engine and the layout. */
export interface AttachmentsContext {
  readonly platform: Platform;
  readonly toasts: ToastQueue;
  readonly modes: ModeRegistry;
  readonly organising: boolean;
  /** Save an optimised copy…, once the save flow has loaded. */
  readonly saveOptimised: (() => void) | undefined;
}

/** What the Attachments tab works with, made again only when one of its parts changes. */
function useAttachmentsContext(
  platform: Platform,
  toasts: ToastQueue,
  modes: ModeRegistry,
  organising: boolean,
  flow: SaveFlow | undefined,
): AttachmentsContext {
  return useMemo(
    () => ({
      platform,
      toasts,
      modes,
      organising,
      saveOptimised: flow === undefined ? undefined : () => void flow.save("optimised"),
    }),
    [platform, toasts, modes, organising, flow],
  );
}

/**
 * Comment mode's inspector, or its Comments panel, or the Sanitise report, while one holds the
 * shell's right dock.
 */
function useCommentInspector(
  later: Later | undefined,
  viewer: Viewer | undefined,
  layout: ShellLayout,
  report: {
    readonly engine: Engine;
    readonly toasts: ToastQueue;
    readonly platform: Platform;
    readonly fileName: string | undefined;
    readonly keys: KeyPlatform;
  },
  protect: ProtectFlow | undefined,
): ReactNode {
  const holder = useStoreState(layout, (s) => s.inspector?.id);
  if (later === undefined || viewer === undefined) return undefined;
  if (holder === PROTECTION_PANEL && protect !== undefined) {
    return <later.ProtectionDock flow={protect} fileName={report.fileName ?? ""} />;
  }
  if (holder === SANITISE_REPORT) {
    return <later.SanitiseReportDock {...report} viewer={viewer} layout={layout} fileName={report.fileName ?? ""} />;
  }
  if (holder === COMMENT_INSPECTOR) return <later.CommentInspector viewer={viewer} layout={layout} />;
  if (holder === CONTENT_INSPECTOR) return <later.ContentInspectorView viewer={viewer} layout={layout} />;
  if (holder === FORM_DESIGN_INSPECTOR) return <later.FormDesignInspectorView viewer={viewer} layout={layout} />;
  if (holder === REDACT_INSPECTOR) return <later.RedactInspectorView viewer={viewer} layout={layout} />;
  if (holder === COMMENTS_PANEL) return <later.CommentPanel viewer={viewer} layout={layout} />;
  return undefined;
}

/**
 * The protect flow of the open document, once later.ts and the save flow have loaded, and the
 * handlers of Protect document… and, while the file is protected, Remove protection….
 */
function useProtect(
  later: Later | undefined,
  engine: Engine,
  viewer: Viewer | undefined,
  flow: SaveFlow | undefined,
  shell: { readonly toasts: ToastQueue; readonly modes: ModeRegistry },
): { readonly protect: ProtectFlow | undefined; readonly actions: EditActions } {
  const { toasts, modes } = shell;
  const protect = useMemo(
    () =>
      later === undefined || viewer === undefined || flow === undefined
        ? undefined
        : later.protectFlow(engine, viewer, flow, toasts),
    [later, engine, viewer, flow, toasts],
  );
  const protectedNow = useSyncExternalStore(
    protect?.subscribe ?? NOTHING_TO_HEAR,
    () => protect?.getState().now?.info !== undefined,
  );
  // Limits bind whoever opened the file: Enter the permissions password… lifts them.
  const limited = useSyncExternalStore(
    protect?.subscribe ?? NOTHING_TO_HEAR,
    () => (protect?.getState().now?.forbidden?.length ?? 0) > 0,
  );
  const actions = useMemo(
    () =>
      protect === undefined || later === undefined
        ? NO_ACTIONS
        : later.protectActions(protect, modes, { protectedNow, limited }),
    [protect, later, modes, protectedNow, limited],
  );
  return { protect, actions };
}

/** The History tab (O01), once later.ts has loaded and the document's edit session has started. */
function useHistoryTab(
  later: Later | undefined,
  edits: EditControls | undefined,
  pages: readonly PageInfo[],
  openedAt: number | undefined,
): RailTab | undefined {
  return useMemo(
    () => (edits === undefined || later === undefined ? undefined : later.historyTab(edits, pages, openedAt)),
    [edits, pages, openedAt, later],
  );
}

/**
 * Fill & Sign's parts outside its mode, once later.ts has loaded (P01): the Fields tab while it is
 * the mode, and the status bar's form note; Redact's Review tab and status note while it is (G08).
 */
function useFormParts(
  later: Later | undefined,
  viewer: Viewer | undefined,
  shell: { readonly modes: ModeRegistry; readonly layout: ShellLayout },
  pages: readonly PageInfo[],
): { fields: RailTab | undefined; formStatus: ReactNode } {
  const { modes, layout } = shell;
  const mode = useSyncExternalStore(
    (listener) => modes.subscribe(listener),
    () => modes.getState().current,
  );
  const fields = useMemo(() => {
    if (later === undefined || viewer === undefined) return undefined;
    const name = (index: number) => pageLabel(pages, index);
    if (mode === later.FILL_SIGN) return later.fieldsTab(viewer, name);
    if (mode === later.REDACT) return later.redactReviewTab(viewer, name);
    return mode === later.FORM_DESIGN ? later.designFieldsTab(viewer, name) : undefined;
  }, [later, viewer, mode, pages]);
  const formStatus =
    later === undefined || viewer === undefined ? null : (
      <>
        <later.FormStatus viewer={viewer} modes={modes} />
        <later.RedactStatus modes={modes} layout={layout} />
      </>
    );
  return { fields, formStatus };
}

/** Whether an edit puts a claim the file makes at risk, which is when Check before saving… is offered. */
function useClaimsAtRisk(flow: SaveFlow | undefined): boolean {
  return useSyncExternalStore(
    flow?.subscribe ?? NOTHING_TO_HEAR,
    () => (flow?.getState().claims.issues.length ?? 0) > 0,
  );
}

/**
 * The delegated commands' handlers, with the commands they run, which register once later.ts has
 * loaded. Download a copy is the output's (the file as opened) until there are changes, then the
 * flow's (with them).
 */
function useActions(
  later: Later | undefined,
  parts: {
    readonly engine: Engine;
    readonly layout: ShellLayout;
    readonly viewer: Viewer | undefined;
    readonly flow: SaveFlow | undefined;
    readonly modes: ModeRegistry;
    readonly toasts: ToastQueue;
    readonly organise: ReturnType<typeof useOrganise>["organise"];
    readonly organising: boolean;
    readonly protectActions: EditActions;
    readonly session: Parameters<Later["editActions"]>[4];
  },
): EditActions {
  const { engine, layout, viewer, flow, modes, toasts, organise, organising, protectActions } = parts;
  const { unsaved, threads, claimsAtRisk } = parts.session;
  // A phone isn't offered Redact (G08) or Form design (P05): their commands say so instead.
  const phone = usePhone();
  // Form design's commands leave a phone, so a window narrowed to one while the mode is on goes back
  // to Edit rather than keep a mode whose Done and tools no longer run.
  useEffect(() => {
    if (phone && modes.getState().current === FORM_DESIGN) modes.switchTo("edit");
  }, [phone, modes]);
  return useMemo(
    () =>
      later === undefined || viewer === undefined || flow === undefined
        ? NO_ACTIONS
        : {
            ...later.editActions(engine, layout, viewer, flow, { unsaved, threads, claimsAtRisk }),
            ...later.commentActions(viewer, modes),
            ...later.fieldActions(viewer, modes, layout, phone),
            ...later.contentActions(viewer, modes),
            ...later.sanitiseActions(engine, viewer, modes, toasts),
            ...later.redactActions(viewer, modes, phone),
            ...protectActions,
            ...(organising && organise !== undefined ? later.organiseActions(organise) : {}),
          },
    [
      engine,
      layout,
      viewer,
      later,
      flow,
      unsaved,
      threads,
      claimsAtRisk,
      organising,
      organise,
      modes,
      toasts,
      protectActions,
      phone,
    ],
  );
}

/** The top bar's editing parts, once the session and later.ts are both there. */
function editingTopBar(
  edits: EditControls | undefined,
  later: Later | undefined,
  keys: KeyPlatform,
): Editing["topBar"] {
  if (edits === undefined || later === undefined) return {};
  return { editArea: <later.EditArea edits={edits} keys={keys} />, save: <later.SaveButton keys={keys} /> };
}

/** The edit session's part of the reader, for the document `viewer` shows (undefined: none). */
export function useEditing(options: {
  readonly engine: Engine;
  /** The rail's layout and the modes. */
  readonly shell: { readonly layout: ShellLayout; readonly modes: ModeRegistry };
  readonly viewer: Viewer | undefined;
  readonly toasts: ToastQueue;
  readonly fileName: string | undefined;
  /** How shortcut chips are written. */
  readonly keys: KeyPlatform;
  readonly platform: Platform;
}): Editing {
  const { engine, viewer, toasts, platform, keys, fileName } = options;
  const { layout, modes } = options.shell;
  const pages = useStoreState(engine, (s) => s.pages);
  const edits = viewer?.edits;
  const later = useLater(viewer !== undefined);
  // Only what the reader's root shows: the rest of the session (busy, the last edit's time, Undo's
  // step) changes with every edit, and is read by the parts that show it.
  const started = useSyncExternalStore(
    edits?.subscribe ?? NOTHING_TO_HEAR,
    () => edits !== undefined && sessionStarted(edits.getState()),
  );
  const unsaved = useSyncExternalStore(
    edits?.subscribe ?? NOTHING_TO_HEAR,
    () => (edits?.getState().history.unsaved ?? 0) > 0,
  );
  const openedAt = useStoreState(engine, (s) => s.openedAt);
  const threads = useStoreState(engine, (s) => s.threads);
  const flow = useSaveFlow({ engine, viewer, platform, toasts, fileName }, later);
  const { organise, organising } = useOrganise(later, engine, viewer, toasts, modes, platform, flow);
  const claimsAtRisk = useClaimsAtRisk(flow);
  const { protect, actions: protectActions } = useProtect(later, engine, viewer, flow, { toasts, modes });
  const actions = useActions(later, {
    ...{ engine, layout, viewer, flow, modes, toasts, organise, organising, protectActions },
    session: { unsaved, threads, claimsAtRisk },
  });
  const attachments = useAttachmentsContext(platform, toasts, modes, organising, flow);
  return {
    edits,
    actions,
    tab: useHistoryTab(later, started ? edits : undefined, pages, openedAt),
    ...useFormParts(later, viewer, { modes, layout }, pages),
    inspector: useCommentInspector(later, viewer, layout, { engine, toasts, platform, fileName, keys }, protect),
    unsaved,
    attachments,
    later,
    topBar: editingTopBar(edits, later, keys),
    modeArea: later === undefined ? undefined : <later.ModeArea modes={modes} />,
    notice: flow === undefined || later === undefined ? undefined : <later.SaveNotices flow={flow} />,
    claimStatus: flow === undefined || later === undefined ? null : <later.ClaimStatus flow={flow} />,
    protectStatus:
      protect === undefined || later === undefined ? null : (
        <later.ProtectStatusItem flow={protect} layout={layout} fileName={fileName ?? ""} />
      ),
    runtime: (registry) =>
      viewer === undefined ||
      fileName === undefined ||
      later === undefined ||
      flow === undefined ||
      organise === undefined ? null : (
        <>
          <later.EditingRuntime
            {...{ engine, viewer, registry, toasts, fileName, flow, layout, modes, keys, platform }}
            organise={organise}
          />
          {protect === undefined ? null : <later.ProtectEditing flow={protect} />}
        </>
      ),
  };
}

/** The More menu's edit items before the edit commands load: none. */
const NO_EDIT_ITEMS_JSON = "[]";

/**
 * The More menu's edit items, in the commands' context, and how to run one; none until later.ts
 * has loaded. Read by the menus that show them, not the reader's root: Undo's title names the step
 * it takes back, so the items change with every edit. They are kept as their JSON, so the menu
 * draws again only when an item changed.
 */
export function useEditMenu(later: Later | undefined): {
  readonly items: GatedEntry<EditMenuId>[];
  readonly run: (id: EditMenuId) => void;
} {
  const { registry, context, subscribe } = useCommands();
  const read = () =>
    later === undefined ? NO_EDIT_ITEMS_JSON : JSON.stringify(later.editMenuItems(registry, context));
  // The Link item follows the tool on, which the commands' subscription doesn't hear.
  const subscribeAll = useCallback(
    (listener: () => void) => {
      const stopCommands = subscribe(listener);
      const stopTools = later?.subscribeEditMenuTools(context, listener);
      return () => {
        stopCommands();
        stopTools?.();
      };
    },
    [subscribe, later, context],
  );
  const itemsJson = useSyncExternalStore(subscribeAll, read, read);
  const items = useMemo(() => JSON.parse(itemsJson) as GatedEntry<EditMenuId>[], [itemsJson]);
  const run = useCallback(
    (id: EditMenuId) => later?.runEditMenuItem(registry, context, id),
    [later, registry, context],
  );
  return useMemo(() => ({ items, run }), [items, run]);
}

/** The status bar's time of the last edit, undo or redo, from the call to its pages redrawn (#debug). */
export function LastEditTime({ edits }: { edits: Viewer["edits"] }): ReactNode {
  const lastMs = useStoreState(edits, (s) => s.lastMs);
  if (lastMs === undefined) return null;
  return <StatusBarItem>{`last edit drawn in ${Math.round(lastMs)} ms`}</StatusBarItem>;
}
