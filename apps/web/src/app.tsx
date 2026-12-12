// The reader: @laminapdf/ui's chrome around @laminapdf/viewer's view. The home screen opens a file
// from Choose a file, a drop anywhere in the window or a paste; the canvas then shows the document,
// or the failure page when it can't be opened. A repaired file gets the status bar's notice and
// the repair details panel, docked as the shell's inspector. Focus mode (Ctrl+\ or the palette) hides
// the secondary toolbar. The rail holds the open document's thumbnails and outline (on a phone, the
// Contents sheet), and the page input takes its page labels. #debug adds the backend switch and the
// first page's timing.

import { KEYS } from "@laminapdf/comment/keys";
import {
  type CommandContext,
  type CommandId,
  CommandRegistry,
  CommandsProvider,
  DebugMenu,
  ExternalLinkDialog,
  type ExternalStore,
  type FindActions,
  FocusModeItem,
  type GatedEntry,
  Inspector,
  LeftRail,
  type MenuEntry,
  MenuHelpShown,
  type ModeRegistry,
  type MoreItems,
  message,
  OpenDropZone,
  OpenFailure,
  PasswordDialog,
  PhoneBottomBar,
  type Platform,
  type PlatformFile,
  pageLabel,
  type RailTab,
  type ReaderController,
  type ReaderError,
  type ReaderMode,
  ReaderShell,
  type ReaderState,
  ReaderTopBar,
  type ReaderTopBarProps,
  RegistryPalette,
  type RegistryPaletteProps,
  RemoteFailure,
  RepairDetails,
  RepairedNotice,
  registerReaderCommands,
  type ShellLayout,
  StatusBarItem,
  shellActions,
  ToastQueue,
  ToastRegion,
  useFind,
  useGatedEntries,
  usePhone,
  useReaderMode,
  useReaderState,
  useShell,
  useStoreState,
  useViewSwitch,
  type ViewSwitchKind,
} from "@laminapdf/ui";
import type { HistoryState, Viewer } from "@laminapdf/viewer";
import { Fragment, type ReactNode, useEffect, useMemo, useRef, useState, useSyncExternalStore } from "react";
import { useAnnouncements } from "./announce.tsx";
import { type CapabilityRoute, useCapabilityRoute } from "./capabilities.tsx";
import { type Copy, copier } from "./copy.ts";
import { APP_NAME, repairsText, windowTitle } from "./document.ts";
import {
  type AttachmentsContext,
  type EditActions,
  type Editing,
  type EditMenuId,
  LastEditTime,
  useEditing,
  useEditMenu,
} from "./editing.tsx";
import { type Inspecting, useInspector } from "./inspecting.tsx";
import { arrangeMore } from "./more-menu.ts";
import type { NetworkMonitor } from "./network/monitor.ts";
import { NETWORK_PANEL, useNetworkPanel } from "./network/panel.tsx";
import { clearDocumentCache } from "./offline/document-cache.ts";
import { useInstall } from "./offline/install.tsx";
import { useOffline } from "./offline/offline.tsx";
import type { AppUpdates } from "./offline/updates.ts";
import { openAddress } from "./open/address.ts";
import { remoteUrlOf } from "./open/remote-file.ts";
import type { PageInfo } from "./outline.ts";
import { type Output, type OutputCommand, useOutput } from "./output.tsx";
import { usePageAppearance } from "./page-appearance.tsx";
import { usePageLayout } from "./page-layout.ts";
import { type OutlineEditor, railTabs } from "./rail.tsx";
import { readerModeHost } from "./reader-mode.ts";
import { type Recent, useRecent } from "./recent.tsx";
import { useReplace } from "./replace.ts";
import type { SelectionSurfaces } from "./selection.tsx";
import { useSelection } from "./selection.tsx";
import type { Engine, EngineState } from "./session.ts";
import { type Settings, useSettings } from "./settings.tsx";

/** The website's privacy page, which states the reader's privacy promises. */
const PRIVACY_URL = "https://laminapdf.com/privacy/";

/** The More menu's own items; the edit items join them (`useMoreItems`). */
type ReaderMoreId =
  | "save-copy"
  | "export"
  | "print"
  | "properties"
  | "inspect"
  | "install"
  | "open"
  | "close"
  | "rotate"
  | "settings"
  | "shortcuts"
  | "capabilities"
  | "privacy";

/** The More menu's items that aren't one of the output's commands: the menu handles each itself. */
type OwnMoreId =
  | "inspect"
  | "install"
  | "open"
  | "close"
  | "rotate"
  | "settings"
  | "shortcuts"
  | "capabilities"
  | "privacy";

/** The More menu's commands, by item. */
const MORE_COMMANDS = {
  "save-copy": "file.save-copy",
  export: "file.export",
  print: "file.print",
  properties: "file.properties",
} as const satisfies Record<Exclude<ReaderMoreId, OwnMoreId>, OutputCommand>;

/** Every item of the More menu: the edit items and its own. */
type MoreId = EditMenuId | ReaderMoreId;

/**
 * The More menu's own items (R09): Download a copy, Export…, Print… and Document properties, which
 * need an open document; then the reader's own, with Close document (R19) while the reader holds a
 * document in any phase (`holding`). The edit items (the web's Edit menu, O01) join them once a
 * document is open, and `arrangeMore` puts them all in their groups (`useMoreItems`).
 */
function moreEntries(
  open: boolean,
  holding: boolean,
  installable: boolean,
  inspectable: boolean,
): GatedEntry<ReaderMoreId>[] {
  const noDocument = { isDisabled: true, disabledReason: message("command.reason.noDocument") };
  const needsDocument = open ? {} : noDocument;
  return [
    { id: "save-copy", label: message("command.file.save-copy"), icon: "download", ...needsDocument },
    { id: "export", label: message("command.file.export"), icon: "download", ...needsDocument },
    {
      id: "print",
      label: message("print.print"),
      icon: "printer",
      shortcut: { mac: "Mod+P", other: "Mod+P" },
      ...needsDocument,
    },
    { id: "properties", label: message("menu.properties"), icon: "info", ...needsDocument },
    // O15: off the main path, and not on a phone.
    ...(inspectable ? [{ id: "inspect" as const, label: message("menu.inspect"), icon: "structure" as const }] : []),
    // R15: only while the browser offers an install, once the channels have launched (launch.ts).
    ...(installable
      ? [{ id: "install" as const, label: message("command.app.install"), icon: "download" as const }]
      : []),
    { id: "open", label: message("reader.open.another"), icon: "folder", shortcut: { mac: "Mod+O", other: "Mod+O" } },
    { id: "close", label: message("command.file.close"), icon: "close", ...(holding ? {} : noDocument) },
    { id: "rotate", label: message("reader.rotate"), icon: "rotate-right" },
    { id: "settings", label: message("command.app.settings"), icon: "settings" },
    { id: "shortcuts", label: message("command.help.shortcuts"), icon: "keyboard" },
    { id: "capabilities", label: message("command.help.capabilities"), icon: "info" },
    { id: "privacy", label: message("reader.privacy"), icon: "network-shield" },
  ];
}

/**
 * Mounts `viewer` into a box that fills the canvas, and shows it while `visible`. While
 * `covered` (reader mode's column is over it) it keeps its size and place, unseen and inert, so
 * leaving reader mode can move it at once. While shown, uncovered, and its document `hasRow` on
 * the Recent list, it carries `data-document-view`, which a view switch pairs with that row
 * (motion.md §3).
 */
function ViewerHost({
  viewer,
  visible,
  covered,
  hasRow,
}: {
  viewer: Viewer | undefined;
  visible: boolean;
  covered: boolean;
  hasRow: boolean;
}): ReactNode {
  const host = useRef<HTMLDivElement>(null);
  const shown = visible && !covered;
  useEffect(() => {
    if (viewer !== undefined && host.current !== null) viewer.mount(host.current);
  }, [viewer]);
  return (
    <div
      ref={host}
      className="web-viewer"
      hidden={!visible}
      inert={covered}
      data-covered={covered || undefined}
      data-document-view={(shown && hasRow) || undefined}
    />
  );
}

/** A history with nowhere to go, for a top bar without a view. */
const NOWHERE: HistoryState = { current: undefined, back: undefined, forward: undefined };
const NO_HISTORY: ExternalStore<HistoryState> = fixedStore(NOWHERE);

/** A store whose state never changes, so it has nothing to tell: a new state needs a new store. */
function fixedStore<State>(state: State): ExternalStore<State> {
  return { getState: () => state, subscribe: () => () => undefined };
}

/**
 * Back and Forward (R07): where each goes, as page labels, and their handlers. Both step the
 * browser's history, which holds the view's jumps (open/history.ts), so the reader's buttons and
 * the browser's own do the same thing; with nowhere to go in this document they do nothing, so
 * Back never leaves the reader.
 */
function useHistory(
  viewer: Viewer | undefined,
  pages: readonly PageInfo[],
): {
  history: { readonly back: string | undefined; readonly forward: string | undefined };
  actions: Readonly<Record<"nav.back" | "nav.forward" | "nav.follow-link", () => void>>;
} {
  const state = useStoreState(viewer?.history ?? NO_HISTORY, (s) => s);
  const label = (entry: HistoryState["back"]) => (entry === undefined ? undefined : pageLabel(pages, entry.point.page));
  const actions = useMemo(
    () => ({
      "nav.back": () => {
        if (viewer?.history.getState().back !== undefined) window.history.back();
      },
      "nav.forward": () => {
        if (viewer?.history.getState().forward !== undefined) window.history.forward();
      },
      // The previewed link, else the focused one (R07).
      "nav.follow-link": () => {
        viewer?.followLinkPreview();
      },
    }),
    [viewer],
  );
  return { history: { back: label(state.back), forward: label(state.forward) }, actions };
}

/**
 * Names the window after the open document (its title, else its file name), with a "•" while it
 * has unsaved changes; nothing leaves the page.
 */
function useWindowTitle(engine: Engine, fileName: string | undefined, unsaved: boolean): void {
  const title = useStoreState(engine, (s) => s.title);
  useEffect(() => {
    document.title = windowTitle(
      fileName === undefined ? undefined : { fileName, unsaved, ...(title === undefined ? {} : { title }) },
    );
  }, [fileName, title, unsaved]);
}

/** The registry with the reader's commands, and the context they run in: focus mode, the modes and the palette are the shell's. */
function useReaderCommands(
  platform: Platform,
  reader: ReaderController,
  viewer: Viewer | undefined,
  shell: Shell,
  rail: boolean,
  /** The handlers that need an open document: find, Back and Forward, print, download, properties, the selection's and the edits'. */
  documentActions: FindActions &
    Editing["actions"] &
    ReturnType<typeof useHistory>["actions"] &
    Output["actions"] &
    SelectionSurfaces["actions"] &
    ReaderMode["actions"],
  /** The handlers that work with or without a document (the settings'), and the values they hold now. */
  app: Pick<Settings, "actions" | "checked">,
  edits: Editing["edits"],
): { registry: CommandRegistry; context: CommandContext } {
  const { registry } = shell;
  // A mode registered later gets its `mode.<id>` handler: the context follows the modes.
  const modes = useStoreState(shell.modes, (s) => s.modes);
  const context = useMemo<CommandContext>(
    () => ({
      platform,
      reader,
      ...(viewer === undefined ? {} : { viewer }),
      ...(viewer === undefined || edits === undefined ? {} : { edits }),
      // Without rail tabs (no document open) the sidebar command has no handler and stays out of view.
      actions: {
        ...shellActions(shell.layout, shell.modes, { rail }),
        "palette.open": shell.openPalette,
        "file.open-url": (url) => (typeof url === "string" ? openAddress(window, url) : shell.askFor("file.open-url")),
        ...app.actions,
        ...(viewer === undefined ? {} : documentActions),
        "privacy.network-activity": () => shell.layout.openInspector({ id: NETWORK_PANEL, selection: false }),
      },
      checked: app.checked,
    }),
    [platform, reader, viewer, shell, modes, rail, documentActions, app.actions, app.checked, edits],
  );
  return { registry, context };
}

/** The shell's parts every hook shares: the layout, the modes, the palette and the commands. */
interface Shell {
  readonly layout: ShellLayout;
  readonly modes: ModeRegistry;
  readonly openPalette: () => void;
  /** Opens the palette on the page that asks `id`'s arguments. */
  readonly askFor: (id: CommandId) => void;
  /** The commands, with the reader's registered; the edit commands join once a document is open. */
  readonly registry: CommandRegistry;
}

/** The shell's parts, made once, and whether the palette is open. */
function useAppShell(platform: Platform) {
  const [palette, setPalette] = useState(false);
  const [asking, setAsking] = useState<CommandId | undefined>();
  const { layout, modes } = useShell(platform.storage);
  const [shell] = useState<Shell>(() => ({
    layout,
    modes,
    openPalette: () => setPalette(true),
    askFor: (id) => {
      setAsking(id);
      setPalette(true);
    },
    registry: readerRegistry(),
  }));
  const setOpen = (open: boolean) => {
    setPalette(open);
    if (!open) setAsking(undefined);
  };
  // The palette's props: open or not, and the command it opens on the arguments page of, if any.
  const paletteProps: RegistryPaletteProps = {
    isOpen: palette,
    onOpenChange: setOpen,
    ...(asking === undefined ? {} : { ask: asking }),
  };
  return { shell, paletteProps };
}

/** The commands' registry with the reader's commands. */
function readerRegistry(): CommandRegistry {
  const commands = new CommandRegistry();
  registerReaderCommands(commands);
  return commands;
}

/**
 * The status bar's items: the repaired notice, and under #debug the first page's timing and the
 * last edit's, from the call to its pages redrawn.
 */
function statusItems(
  timing: EngineState["timing"],
  debug: boolean,
  onRepairs: (() => void) | undefined,
  edits: Viewer["edits"] | undefined,
): ReactNode[] {
  const items: ReactNode[] = [];
  if (onRepairs !== undefined) {
    items.push(
      <RepairedNotice
        key="repaired"
        label={message("repair.title")}
        details={message("repair.details")}
        onPress={onRepairs}
      />,
    );
  }
  if (debug && timing !== undefined) {
    items.push(<StatusBarItem key="timing">{`${timing.backend} · page 1 in ${timing.firstPageMs} ms`}</StatusBarItem>);
  }
  if (debug && edits !== undefined) items.push(<LastEditTime key="edit-timing" edits={edits} />);
  return items;
}

/**
 * Whether a remote file failed because the browser refused to read it: its host sends no CORS
 * headers, which `fetch` can't tell apart from being offline or a failed DNS lookup.
 */
function refusedByHost(error: ReaderError): boolean {
  return error.code === "fetch-failed" && error.data?.reason === "network";
}

/** The page for a document that can't open: the remote explanation, or the failure page. */
function Failure({
  state,
  reader,
  copy,
}: {
  state: ReaderState & { readonly phase: "error" };
  reader: ReaderController;
  copy: Copy;
}): ReactNode {
  const { file, error } = state;
  const url = remoteUrlOf(file);
  if (url !== undefined && refusedByHost(error)) {
    return (
      <RemoteFailure
        reason="cors"
        url={url}
        onRetry={() => void reader.open(file)}
        onChooseFile={() => void reader.openFromPicker()}
      />
    );
  }
  if (url !== undefined && error.code === "not-pdf") {
    return (
      <RemoteFailure
        // The viewer's `no-header` (no %PDF- at the start) is the page's `not-pdf`.
        reason={error.data?.reason === "web-page" ? "web-page" : "not-pdf"}
        url={url}
        onHome={() => void reader.requestClose()}
        onChooseFile={() => void reader.openFromPicker()}
      />
    );
  }
  return (
    <OpenFailure
      error={error}
      onTryAnother={() => void reader.requestClose()}
      onCopy={() => copy(`${error.code}: ${error.message}`)}
    />
  );
}

/**
 * The repair details of `fileName`, docked as the inspector once the status bar's notice is pressed,
 * and how to show them; nothing for a file without repairs. The panel belongs to one file: it starts
 * closed for each, and closes when the file changes.
 */
function useRepairsPanel(
  layout: ShellLayout,
  copy: Copy,
  fileName: string | undefined,
  repairs: EngineState["repairs"],
): { inspector: ReactNode; showRepairs: (() => void) | undefined } {
  const shown = useStoreState(layout, (s) => s.inspector?.id === "repairs");
  // Another file's repairs never show: a new file closes the panel.
  useEffect(() => {
    if (layout.getState().inspector?.id === "repairs") layout.closeInspector();
  }, [fileName, layout]);
  if (fileName === undefined || repairs.length === 0) return { inspector: undefined, showRepairs: undefined };
  const showRepairs = () => layout.openInspector({ id: "repairs", selection: false });
  const inspector = shown ? (
    <Inspector layout={layout}>
      <RepairDetails
        fileName={fileName}
        repairs={repairs}
        onClose={() => layout.closeInspector()}
        onCopy={() => copy(repairsText(repairs))}
      />
    </Inspector>
  ) : undefined;
  return { inspector, showRepairs };
}

/** The reader's dialogs: the password prompt, and the confirmation before a web link opens. */
function ReaderDialogs({ engine, platform, copy }: { engine: Engine; platform: Platform; copy: Copy }): ReactNode {
  const link = useStoreState(engine, (s) => s.externalLink);
  return (
    <>
      <PasswordDialog reader={engine.reader} />
      <ExternalLinkDialog
        link={link}
        onOpen={(href) => void platform.openExternal(href).catch(reportError)}
        onCopy={copy}
        onClose={() => engine.closeExternalLink()}
      />
    </>
  );
}

/**
 * The inspector's panel, the status bar's items (reader mode's and the network indicator first, focus mode's
 * last) and the offline notice (R15).
 */
function usePanels(
  layout: ShellLayout,
  copy: Copy,
  network: NetworkMonitor,
  fileName: string | undefined,
  engine: Engine,
  debug: boolean,
  shared: {
    readonly updates: AppUpdates;
    readonly toasts: ToastQueue;
    readonly documentOpen: boolean;
    readonly readerMode: ReaderMode;
    /** Comment mode's inspector, and the edit session's status items. */
    readonly editing: Pick<Editing, "inspector" | "formStatus" | "claimStatus" | "protectStatus">;
  },
): { inspector: ReactNode; status: ReactNode[]; notice: ReactNode } {
  const repairs = useStoreState(engine, (s) => s.repairs);
  const timing = useStoreState(engine, (s) => s.timing);
  // #debug's last edit time: the session's own, which starts over with each document.
  const edits = useStoreState(engine, (s) => s.viewer?.edits);
  const { inspector: repairsPanel, showRepairs } = useRepairsPanel(layout, copy, fileName, repairs);
  const { indicator, inspector: networkPanel } = useNetworkPanel(layout, copy, network);
  const connection = useOffline(shared.updates, shared.toasts, shared.documentOpen);
  // One inspector at a time: whichever panel the layout holds draws, the others draw nothing.
  const inspector = shared.readerMode.inspector ?? shared.editing.inspector ?? repairsPanel ?? networkPanel;
  return {
    inspector,
    status: [
      ...(shared.readerMode.status === undefined ? [] : [shared.readerMode.status]),
      ...(indicator === undefined ? [] : [indicator]),
      ...statusItems(timing, debug, showRepairs, edits),
      ...(shared.editing.formStatus === null ? [] : [<Fragment key="form">{shared.editing.formStatus}</Fragment>]),
      ...(shared.editing.claimStatus === null ? [] : [<Fragment key="claims">{shared.editing.claimStatus}</Fragment>]),
      ...(shared.editing.protectStatus === null
        ? []
        : [<Fragment key="protection">{shared.editing.protectStatus}</Fragment>]),
      ...connection.status,
      <FocusModeItem key="focus-mode" layout={layout} />,
    ],
    notice: connection.notice,
  };
}

/**
 * The More menu and what its document items need: the page labels, the output's handlers and
 * dialogs (print, download, properties), and the toasts they end with.
 */
function useDocumentMenu(
  engine: Engine,
  platform: Platform,
  state: ReaderState,
  shown: Viewer | undefined,
  settings: Settings,
  shared: { readonly updates: AppUpdates; readonly toasts: ToastQueue },
  /** The edit session: its handlers, which take Download a copy over while there are changes, and later.ts. */
  editing: Pick<Editing, "actions" | "later">,
): {
  labels: readonly string[] | undefined;
  output: Output;
  moreMenu: ReaderMore;
  recent: Recent;
  /** The capability page (O05), over the reader at /capabilities. */
  capabilities: CapabilityRoute;
  /** The handlers that work with or without a document: the settings', recent files', install and update. */
  appActions: Settings["actions"];
  /** The object inspector's state, and what the canvas shows while it is open. */
  inspecting: Inspecting;
  cover: ReactNode;
} {
  const { updates, toasts } = shared;
  const editActions = editing.actions;
  const appActions = settings.actions;
  const { inspecting, cover } = useInspector({ engine, platform, toasts, later: editing.later, viewer: shown });
  const pages = useStoreState(engine, (s) => s.pages);
  const labels = useMemo(
    () => (pages.some((p) => p.label !== undefined) ? pages.map((_, i) => pageLabel(pages, i)) : undefined),
    [pages],
  );
  const document =
    state.phase === "open" && shown !== undefined
      ? {
          fileName: state.file.name,
          pages,
          labels,
          viewer: shown,
          // Document properties' Inspect… opens on the claims the file makes.
          inspect: inspecting.available ? () => inspecting.open({ tab: "conformance" }) : undefined,
        }
      : undefined;
  const output = useOutput(engine, platform, toasts, document, editing.actions["security.sanitise"]);
  const recent = useRecent(platform, engine, state, settings.registry, toasts, () =>
    clearDocumentCache(platform.storage),
  );
  const install = useInstall();
  const capabilities = useCapabilityRoute(window);
  const items = useGatedEntries<ReaderMoreId>(
    moreEntries(document !== undefined, state.phase !== "empty", install.available, inspecting.available),
  );
  // The items that aren't one of the output's commands, each with what it does.
  const own: Record<OwnMoreId, () => void> = {
    inspect: () => inspecting.open(),
    open: () => void engine.reader.openFromPicker(),
    close: () => void engine.reader.requestClose(),
    rotate: () => engine.getState().viewer?.rotate(90),
    settings: () => appActions["app.settings"]?.(undefined),
    shortcuts: () => appActions["help.shortcuts"]?.(undefined),
    capabilities: capabilities.show,
    install: () => install.actions["app.install"]?.(),
    privacy: () => void platform.openExternal(PRIVACY_URL).catch(() => undefined),
  };
  const onAction = (id: ReaderMoreId) => {
    if (id in own) {
      own[id as OwnMoreId]();
      return;
    }
    const command = MORE_COMMANDS[id as keyof typeof MORE_COMMANDS];
    (editActions[command as keyof EditActions] ?? output.actions[command])();
  };
  return {
    labels,
    output: { ...output, dialogs: [output.dialogs, install.dialog] },
    moreMenu: { items, onAction, later: editing.later },
    inspecting,
    cover,
    recent,
    capabilities,
    appActions: {
      ...appActions,
      "file.close": () => void engine.reader.requestClose(),
      "help.capabilities": capabilities.show,
      ...recent.actions,
      ...install.actions,
      ...(updates.getState().ready ? { "app.reload-update": () => updates.reload() } : {}),
    },
  };
}

/**
 * The More menu's own items, what each does, and later.ts, which makes the edit items once it has
 * loaded: the bars turn it into the whole menu with `useMoreItems`.
 */
interface ReaderMore {
  readonly items: readonly MenuEntry<ReaderMoreId>[];
  readonly onAction: (id: ReaderMoreId) => void;
  readonly later: Editing["later"];
}

/**
 * The More menu, its own items and the edit items in their groups (`arrangeMore`): the edit items
 * come with the edit commands, once a document is open, and are made in the commands' own context.
 * Read by the bars that show the menu, so an edit that renames Undo draws them and not the reader.
 */
function useMoreItems(more: ReaderMore): MoreItems<MoreId> {
  const edit = useEditMenu(more.later);
  const phone = usePhone();
  return useMemo(() => {
    const isEditItem = (id: MoreId): id is EditMenuId => edit.items.some((item) => item.id === id);
    return {
      items: arrangeMore<MoreId>([...edit.items, ...more.items], phone),
      onAction: (id: MoreId) => (isEditItem(id) ? edit.run(id) : more.onAction(id)),
    };
  }, [edit, more, phone]);
}

/** The top bar, with the edit items added to its More menu here (`useMoreItems`). */
function ReaderTopBarWithEditItems({
  more,
  ...props
}: Omit<ReaderTopBarProps<MoreId>, "more"> & { more: ReaderMore }): ReactNode {
  return <ReaderTopBar {...props} more={useMoreItems(more)} />;
}

/** The debug menu (#debug): which backend draws the pages. */
function EngineDebugMenu({ engine }: { engine: Engine }): ReactNode {
  const backend = useStoreState(engine, (s) => s.backend);
  return <DebugMenu backend={backend} onBackendChange={(next) => void engine.switchBackend(next)} keys={KEYS} />;
}

/** What the canvas shows: the home, a link's failure, an open failure, and the view. */
function Canvas({
  engine,
  view,
  copy,
  viewer,
  recent,
  readerMode,
}: {
  engine: Engine;
  /** What the canvas shows, as the document switch has it (`useDocumentView`). */
  view: CanvasView;
  copy: Copy;
  viewer: Viewer | undefined;
  /** The home screen's Recent list, and whether the document has a row on it. */
  recent: Pick<Recent, "home" | "hasRow">;
  /** Reader mode's column, or the object inspector, over the covered view while either is on. */
  readerMode: ReaderMode;
}): ReactNode {
  const { reader } = engine;
  const linkProblem = useStoreState(engine, (s) => s.linkProblem);
  const { phase, settled, opening } = view;
  const closed = useClosed(phase, linkProblem !== undefined);
  return (
    <>
      {phase === "empty" && linkProblem === undefined ? (
        <OpenDropZone
          reader={reader}
          keys={KEYS}
          focusHeading={closed}
          busy={opening}
          onOpenLink={(url) => openAddress(window, url)}
        >
          {recent.home}
          <p className="web-privacy">{message("reader.open.privacy")}</p>
        </OpenDropZone>
      ) : null}
      {phase === "empty" && linkProblem !== undefined ? (
        <RemoteFailure
          reason={linkProblem}
          onHome={() => engine.dismissLinkProblem()}
          onChooseFile={() => void reader.openFromPicker()}
        />
      ) : null}
      {phase === "error" && settled.phase === "error" ? <Failure state={settled} reader={reader} copy={copy} /> : null}
      <ViewerHost viewer={viewer} visible={phase === "open"} covered={readerMode.on} hasRow={recent.hasRow} />
      {phase === "open" ? readerMode.view : null}
    </>
  );
}

/** What the canvas shows: its phase as the document switch has it, the settled state, and whether a document opens. */
interface CanvasView {
  /** The phase on screen: `settled.phase`, except for the frame a starting switch keeps the previous phase. */
  readonly phase: ReaderState["phase"];
  readonly settled: ReaderState;
  /** Whether a document chosen on the home screen is opening, with the home screen still showing. */
  readonly opening: boolean;
}

/** The reader's state as the window shows it (`useDocumentView`). */
interface DocumentView {
  /** The state the chrome draws: while a document switch starts, the one from before it. */
  readonly state: ReaderState;
  /** `state` as a store, for the top bar. */
  readonly shownReader: ExternalStore<ReaderState>;
  readonly canvas: CanvasView;
}

/**
 * The reader's state as the window draws it: while a document switch starts, the state from
 * before it, for the chrome and the canvas alike.
 *
 * Opening a document from the home screen and closing it are view switches (`useViewSwitch`). The
 * canvas keeps its old view for the frame the browser captures, and takes the new one inside the
 * switch; the chrome must change in that same frame. A chrome that changed first would show the
 * home screen's top bar over the document for a frame.
 */
function useDocumentView(live: ReaderState): DocumentView {
  const { settled, opening } = useSettledState(live);
  const phase = useViewSwitch(settled.phase, documentSwitch);
  const isSwitching = phase !== settled.phase;
  // The last state drawn outside a switch, kept while one starts ("adjust state when a prop changes").
  const [lastOutsideSwitch, setLastOutsideSwitch] = useState(live);
  if (!isSwitching && lastOutsideSwitch !== live) setLastOutsideSwitch(live);
  const state = isSwitching ? lastOutsideSwitch : live;
  const shownReader = useMemo(() => fixedStore(state), [state]);
  return { state, shownReader, canvas: { phase, settled, opening } };
}

/**
 * `state`, except while a document chosen on the home screen opens (or asks for its password):
 * then the home screen's state stays, so the canvas switches from the home screen straight to the
 * document, not through an empty canvas. `opening` is true meanwhile.
 */
function useSettledState(state: ReaderState): { settled: ReaderState; opening: boolean } {
  const [held, setHeld] = useState(state);
  const pending = state.phase === "opening" || state.phase === "needs-password";
  // React's "adjust state when a prop changes" pattern: once nothing is pending, hold the new state.
  if (!pending && held !== state) setHeld(state);
  const opening = pending && held.phase === "empty";
  return { settled: opening ? held : state, opening };
}

/** Opening a document from the home screen, or closing it back to the home screen; no switch otherwise. */
function documentSwitch(from: ReaderState["phase"], to: ReaderState["phase"]): ViewSwitchKind | undefined {
  if (from === "empty" && to === "open") return "open";
  if (from === "open" && to === "empty") return "close";
  return undefined;
}

/**
 * Whether the home screen shows because a document just closed (R19), not because the app started
 * or a link's problem page gave way to it: set when `phase` turns `empty` with the home screen
 * showing, cleared whenever the home screen comes or goes any other way.
 */
function useClosed(phase: ReaderState["phase"], linkProblem: boolean): boolean {
  const home = phase === "empty" && !linkProblem;
  const [previous, setPrevious] = useState({ phase, home });
  const [closed, setClosed] = useState(false);
  if (phase !== previous.phase || home !== previous.home) {
    setPrevious({ phase, home });
    setClosed(home && phase !== previous.phase);
  }
  return closed;
}

/** The live regions that announce the open document, its pages and where it came back at. */
function useDocumentAnnouncements(engine: Engine, shown: Viewer | undefined, state: ReaderState): ReactNode {
  const pages = useStoreState(engine, (s) => s.pages);
  const resumedAt = useStoreState(engine, (s) => s.resumedAt);
  const file = state.phase === "open" ? state.file : undefined;
  return useAnnouncements(shown, file, { pages, resumedAt }, state.phase === "empty");
}

/** Props of `App`. */
export interface AppProps {
  readonly engine: Engine;
  readonly platform: Platform;
  readonly network: NetworkMonitor;
  /** The service worker's update flow (R15). */
  readonly updates: AppUpdates;
  /** Shows the debug menu (`#debug`). */
  readonly debug: boolean;
}

/**
 * The rail's tabs for the open document, made again only when the view, the strip, find or the
 * History tab changes; History comes last, once an edit was made.
 */
function useRailTabs(
  engine: Engine,
  layout: ShellLayout,
  open: boolean,
  finding: boolean,
  extra: readonly (RailTab | undefined)[],
  editor: OutlineEditor | undefined,
  attachments: AttachmentsContext,
) {
  const strip = useStoreState(engine, (s) => s.strip);
  const viewer = useStoreState(engine, (s) => s.viewer);
  const threaded = useStoreState(engine, (s) => s.threads.length > 0);
  const attached = useStoreState(engine, (s) => s.attachments.length > 0);
  return useMemo(() => {
    const tabs = railTabs(
      engine,
      layout,
      open ? { strip, viewer, finding, editor, threaded, attached, attachments } : undefined,
    );
    const more = extra.filter((tab): tab is RailTab => tab !== undefined);
    return tabs.length > 0 ? [...tabs, ...more] : tabs;
  }, [engine, layout, open, strip, viewer, finding, extra, editor, threaded, attached, attachments]);
}

/** The settings, the toasts they share and the reader's Copy, with the page appearance of the document that `viewer` shows. */
function useAppSettings(
  openPalette: () => void,
  viewer: Viewer | undefined,
  file: PlatformFile | undefined,
  platform: Platform,
): { settings: Settings; toasts: ToastQueue; copy: Copy } {
  const [toasts] = useState(() => new ToastQueue());
  const settings = useSettings(openPalette, usePageAppearance(viewer, file, toasts), usePageLayout(viewer));
  return { settings, toasts, copy: copier(platform, toasts) };
}

/**
 * What the chrome around the open document needs: find, the rail's tabs, Back and Forward, the
 * selection's surfaces, reader mode, and the commands with every handler they run.
 */
function useDocumentChrome(options: {
  readonly engine: Engine;
  readonly platform: Platform;
  readonly shell: Shell;
  readonly state: ReaderState;
  readonly shown: Viewer | undefined;
  readonly editing: Editing;
  readonly menu: { readonly output: Output; readonly inspecting: Inspecting };
  /** What works with or without a document: its handlers, and the settings' values now, which the commands tick. */
  readonly app: Pick<Settings, "actions" | "checked">;
}) {
  const { engine, platform, shell, state, shown, editing, app } = options;
  const { output } = options.menu;
  const open = state.phase === "open";
  const pages = useStoreState(engine, (s) => s.pages);
  const inEditMode = useSyncExternalStore(
    (listener) => shell.modes.subscribe(listener),
    () => shell.modes.getState().current === "edit",
  );
  const replace = useReplace(engine, shown, inEditMode && editing.later !== undefined);
  const find = useFind(shown?.find, open ? state.file : undefined, replace);
  const tabs = useRailTabs(
    engine,
    shell.layout,
    open,
    find.open,
    useMemo(() => [editing.fields, editing.tab], [editing.fields, editing.tab]),
    editing.later?.OutlineEditing,
    editing.attachments,
  );
  const rail = tabs.length > 0;
  const history = useHistory(shown, pages);
  const selection = useSelection(shown, find, platform, KEYS);
  const readerHost = useMemo(() => readerModeHost(engine), [engine]);
  const reading = useReaderMode(readerHost, pages, shell.layout, platform, shown, open ? state.file : undefined);
  const inspectActions = options.menu.inspecting.actions;
  // The same object while every part's handlers are: the commands' context is made again with it.
  const actions = useMemo(
    () => ({
      ...find.actions,
      ...history.actions,
      ...output.actions,
      ...selection.actions,
      ...reading.actions,
      ...editing.actions,
      ...inspectActions,
    }),
    [
      find.actions,
      history.actions,
      output.actions,
      selection.actions,
      reading.actions,
      editing.actions,
      inspectActions,
    ],
  );
  const commands = useReaderCommands(platform, engine.reader, shown, shell, rail, actions, app, editing.edits);
  return { find, tabs, rail, history, selection, reading, commands };
}

/** Two strips under the top bar, one over the other; either alone when the other is empty. */
function both(first: ReactNode, second: ReactNode): ReactNode {
  if (first === undefined || first === null) return second;
  if (second === undefined || second === null) return first;
  return (
    <>
      {first}
      {second}
    </>
  );
}

/** The reader over `engine`, on `platform`. */
export function App({ engine, platform, network, updates, debug }: AppProps): ReactNode {
  const { state, shownReader, canvas } = useDocumentView(useReaderState(engine.reader));
  // The fields the root shows, each on its own: the engine's state changes with every edit.
  const viewer = useStoreState(engine, (s) => s.viewer);
  const { shell, paletteProps } = useAppShell(platform);
  const { layout, modes } = shell;
  const sidebar = useStoreState(layout, (s) => s.rail.open);
  const open = state.phase === "open";
  const shown = open ? viewer : undefined;
  const { settings, toasts, copy } = useAppSettings(shell.openPalette, shown, open ? state.file : undefined, platform);
  const fileName = open ? state.file.name : undefined;
  const editing = useEditing({ engine, shell, viewer: shown, toasts, fileName, keys: KEYS, platform });
  const menu = useDocumentMenu(engine, platform, state, shown, settings, { updates, toasts }, editing);
  const { labels, output, recent } = menu;
  const app = { actions: menu.appActions, checked: settings.checked };
  const chrome = useDocumentChrome({ engine, platform, shell, state, shown, editing, menu, app });
  const { find, tabs, rail, history, selection, reading, commands } = chrome;
  useWindowTitle(engine, fileName, editing.unsaved);
  const liveRegions = useDocumentAnnouncements(engine, shown, state);
  const { inspector, status, notice } = usePanels(layout, copy, network, fileName, engine, debug, {
    updates,
    toasts,
    documentOpen: open,
    readerMode: reading,
    editing,
  });
  return (
    <CommandsProvider
      registry={commands.registry}
      context={commands.context}
      keys={KEYS}
      singleKeys={settings.appearance.singleKeys}
    >
      <MenuHelpShown.Provider value={settings.appearance.menuDescriptions}>
        <ReaderShell
          layout={layout}
          modes={modes}
          {...(find.bar === undefined ? {} : { secondaryToolbar: find.bar })}
          notice={both(notice, editing.notice)}
          topBar={
            <ReaderTopBarWithEditItems
              reader={shownReader}
              {...(shown === undefined ? {} : { viewer: shown })}
              {...editing.topBar}
              modeArea={editing.modeArea}
              keys={KEYS}
              sidebarOpen={sidebar}
              findOpen={find.open}
              {...reading.topBar}
              {...(shown === undefined ? {} : { history: history.history })}
              {...(labels === undefined ? {} : { labels })}
              home={<span className="web-wordmark">{APP_NAME}</span>}
              debug={debug ? <EngineDebugMenu engine={engine} /> : undefined}
              view={settings.viewButton}
              more={menu.moreMenu}
            />
          }
          rail={<LeftRail layout={layout} tabs={tabs} />}
          bottomBar={selection.bar ?? <BottomBar layout={layout} modes={modes} rail={rail} more={menu.moreMenu} />}
          {...(inspector === undefined ? {} : { inspector })}
          status={status}
        >
          <Canvas
            engine={engine}
            view={canvas}
            copy={copy}
            viewer={viewer}
            recent={recent}
            readerMode={menu.cover === null ? reading : { ...reading, on: true, view: menu.cover }}
          />
          <ReaderDialogs engine={engine} platform={platform} copy={copy} />
          {/* The link previews (R07) load once a document is open (later.ts, #380). */}
          {shown === undefined || editing.later === undefined ? null : (
            <editing.later.LinkPreviews engine={engine} viewer={shown} />
          )}
          {output.dialogs}
          {editing.runtime(commands.registry)}
        </ReaderShell>
        <ToastRegion queue={toasts} aria-label={message("shell.toasts")} />
        <RegistryPalette {...paletteProps} />
        {settings.dialogs}
        {menu.capabilities.render(fileName)}
        {liveRegions}
        {selection.toolbar}
      </MenuHelpShown.Provider>
    </CommandsProvider>
  );
}

/** The phone's bottom bar, with Annotate once the edit session has registered Comment mode (C08). */
function BottomBar({
  layout,
  modes,
  rail,
  more,
}: {
  layout: ShellLayout;
  modes: ModeRegistry;
  rail: boolean;
  more: ReaderMore;
}): ReactNode {
  const commenting = useStoreState(modes, (s) => s.modes.some((m) => m.id === "comment"));
  const items = useMoreItems(more);
  return (
    <PhoneBottomBar
      layout={layout}
      rail={rail}
      more={items}
      keys={KEYS}
      {...(commenting ? { annotate: () => modes.switchTo("comment") } : {})}
    />
  );
}
