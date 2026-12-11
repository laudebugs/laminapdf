// The reader's top bar (§7.1, Reader v0.1): the sidebar toggle and the file name on the left, with
// "Loading pages…" or "Locked" while those apply; the page input, zoom, Find, Commands, More and
// Save on the right. To keep the editor's bar one row on a 1,200 px window, View settings and
// Reader mode (or Reader settings while it is on) are More's first items rather than buttons.
// Without a document the file area shows what the shell gives it (the wordmark, or Back).
// With one, an × after the file name closes it (R19), where the shell handles `file.close`; on a
// phone, Back to files at the start of the bar does the same.
// It reads the reader controller and the viewer; its buttons run registered commands
// (`view.toggle-sidebar`, `palette.open`), whose handlers are the shell's. On a phone (§6.2) it keeps
// the file name and More, which opens the More sheet; the bottom bar holds the rest, pinch replaces
// the zoom, and the bar slides away while the document scrolls down and back when it scrolls up.

import type { IconName } from "@laminapdf/icons";
import { type ReactNode, useEffect, useRef, useState } from "react";
import { Button as AriaButton } from "react-aria-components";
import { commandEntry } from "../commands/menu-entry.js";
import { type CommandView, useCommand } from "../commands/react.js";
import { IconButton } from "../components/button.js";
import { type KeyPlatform, ShortcutChip } from "../components/shortcut-chip.js";
import { ToggleButton } from "../components/toggle.js";
import { message } from "../messages.js";
import { Menu, type MenuEntry, type MenuNode, MenuTrigger } from "../overlays/popover.js";
import { Tooltip } from "../overlays/tooltip.js";
import { MoreSheet, usePhone } from "../shell/phone.js";
import { type ExternalStore, useStoreState } from "../state/hooks.js";
import type { ReaderState } from "../state/reader-machine.js";
import { MoreAnchor } from "./more-anchor.js";
import { LockedPageInput, PageInput } from "./page-input.js";
import type { ViewerControls } from "./viewer-controls.js";
import { ZoomControl } from "./zoom-control.js";

/** Props of `ReaderTopBar`. */
export interface ReaderTopBarProps<Id extends string> {
  /** The reader's state: a `ReaderController`, or any store of it. */
  reader: ExternalStore<ReaderState>;
  /** The viewer showing the open document, the commands' context's viewer; the page input and zoom show only with it. */
  viewer?: ViewerControls;
  /** How shortcut chips are written: the platform the app runs on. */
  keys: KeyPlatform;
  /** Whether visible pages are still being drawn: "Loading pages…" follows the file name. */
  isLoading?: boolean;
  /** The document's page labels, one per page, when it has any. */
  labels?: readonly string[];
  /** Whether the sidebar is open: the toggle shows it, and runs `view.toggle-sidebar` when pressed. */
  sidebarOpen?: boolean;
  /** Whether the find bar is open: the Find button shows it, pressed, and runs `find.open` when pressed. */
  findOpen?: boolean;
  /**
   * Whether reader mode is on: More's Reader mode item turns it on or off (`view.reader-mode`);
   * while it is on, the page input and zoom hide and More offers Reader settings
   * (`view.reader-settings`) in View settings' place.
   */
  readerMode?: boolean;
  /** Whether the reader settings panel is open: More's item then reads "Close reader settings". */
  readerSettingsOpen?: boolean;
  /**
   * Where Back and Forward go, as page labels (`undefined`: nowhere, so the button is disabled);
   * left out, there are no history buttons. They run `nav.back` and `nav.forward`.
   */
  history?: { readonly back: string | undefined; readonly forward: string | undefined };
  /**
   * The editor's part of the file area (§7.1's editor top bar), after the file name: `EditArea`
   * from `@laminapdf/ui/editing`, the save state then Undo and Redo. Pass it only while a document
   * is open; left out, the bar is the reader's.
   */
  editArea?: ReactNode;
  /**
   * The mode switcher (§7.2) between the file area and the tools, while more than one mode is
   * registered: the editor's lazily loaded part gives it once a document is open.
   */
  modeArea?: ReactNode;
  /** The file area without a document: the wordmark, or Back. "No document open" when left out. */
  home?: ReactNode;
  /** A `DebugMenu`, which the shell shows only for `#debug`. */
  debug?: ReactNode;
  /**
   * The View settings popover (`ViewSettingsButton`, R10). It opens from More's View settings item
   * (`view.settings`) and sits against More; without it, More has no View settings item.
   */
  view?: ReactNode;
  /** The editor's Save split button (`SaveButton`), the bar's last control. */
  save?: ReactNode;
  /** The More menu's items, gated by capability where they need one (`useGatedEntries`). */
  more: {
    /** The menu's entries, in groups and submenus; the bar's own items join the first group. */
    readonly items: readonly MenuNode<Id>[];
    /** Called with the chosen entry's id. */
    readonly onAction: (id: Id) => void;
  };
}

/** A viewer that never scrolls, for a top bar without one. */
const STILL: ExternalStore<{ readonly scrollTop?: number; readonly percent?: number }> = {
  getState: () => ({}),
  subscribe: () => () => undefined,
};

/** Scrolled this far down past where it last turned, the phone's top bar hides. */
const HIDE_AFTER = 24;
/**
 * After the bar hides or shows, scrolling is ignored this long (ms): the viewer grows or shrinks by
 * the bar's height and re-fits its zoom, which moves the scroll position by half that, and would
 * otherwise toggle the bar back and forth.
 */
const SETTLE_MS = 400;

/** A name of more than this many characters shrinks, down to a floor of about ten characters and the
    ellipsis (styles/reader.css); a shorter one keeps its whole width, which is near the floor anyway. */
const LONG_NAME = 16;

/** Whether the phone's top bar is out of the way: hidden while `viewer` scrolls down, back on the way up. */
function useHiddenWhileScrolling(viewer: ViewerControls | undefined, phone: boolean): boolean {
  const top = useStoreState<{ readonly scrollTop?: number }, number>(viewer ?? STILL, (s) => s.scrollTop ?? 0);
  const percent = useStoreState<{ readonly percent?: number }, number>(viewer ?? STILL, (s) => s.percent ?? 100);
  const [hidden, setHidden] = useState(false);
  // Where the scrolling last turned: any move up shows the bar, a move down past HIDE_AFTER hides it.
  const turn = useRef(top);
  const quietUntil = useRef(0);
  const isHidden = useRef(false);
  const zoomedTo = useRef(percent);
  useEffect(() => {
    const now = performance.now();
    // A zoom (a pinch, a double tap) moves the scroll to keep a point still: never a reason to move
    // the bar, which would shift the page under the fingers.
    if (percent !== zoomedTo.current) {
      zoomedTo.current = percent;
      quietUntil.current = now + SETTLE_MS;
    }
    if (!phone || now < quietUntil.current) {
      turn.current = top;
      return;
    }
    const moved = top - turn.current;
    if (moved < 0 || moved > HIDE_AFTER) {
      turn.current = top;
      if (isHidden.current !== moved > 0) quietUntil.current = now + SETTLE_MS;
      isHidden.current = moved > 0;
      setHidden(moved > 0);
    }
  }, [top, percent, phone]);
  return phone && hidden && top > 0;
}

/** The phone's top bar: the file area, and More as a sheet. */
function PhoneTopBar<Id extends string>(props: ReaderTopBarProps<Id> & { hidden: boolean }): ReactNode {
  const state = useStoreState(props.reader, (s) => s);
  const [more, setMore] = useState(false);
  return (
    // Hidden, the bar is inert, so focus never rests in it out of sight.
    <header className="paper-top-bar" data-phone="" data-hidden={props.hidden || undefined} inert={props.hidden}>
      <div className="paper-top-bar-file">
        <BackToFiles state={state} />
        <FileArea state={state} isLoading={props.isLoading === true} home={props.home} />
      </div>
      {props.debug}
      <PhoneUndo />
      <IconButton icon="more" label={message("reader.more")} onPress={() => setMore(true)} />
      <MoreSheet isOpen={more} onOpenChange={setMore} more={props.more} keys={props.keys} />
    </header>
  );
}

/** Undo on a phone, named after the step it takes back ("Undo add ink"), while there is one (C08). */
function PhoneUndo(): ReactNode {
  const undo = useCommand("edit.undo");
  if (undo.availability.state !== "available") return null;
  return <IconButton icon="undo" label={undo.title} onPress={() => undo.run()} />;
}

/** The reader's top bar. */
export function ReaderTopBar<Id extends string>(props: ReaderTopBarProps<Id>): ReactNode {
  const phone = usePhone();
  const hidden = useHiddenWhileScrolling(props.viewer, phone);
  return phone ? <PhoneTopBar {...props} hidden={hidden} /> : <DesktopTopBar {...props} />;
}

/** An item of More that the bar adds before the app's. */
type BarItemId = "bar.view-settings" | "bar.reader-settings" | "bar.reader-mode";

/** The icons of More's own items, as their commands have them. */
const BAR_ICONS: Record<BarItemId, IconName> = {
  "bar.view-settings": "view-settings",
  "bar.reader-settings": "view-settings",
  "bar.reader-mode": "reader",
};

/** What decides More's own items. */
interface BarItemsFor {
  /** Whether a document is open: Reader mode and Reader settings need one; View settings doesn't. */
  readonly documentOpen: boolean;
  /** Whether reader mode is on: Reader settings takes View settings' place. */
  readonly readerMode: boolean;
  /** Whether the reader settings panel is open. */
  readonly readerSettingsOpen: boolean;
  /** Whether the app gave the View settings popover (`view`). */
  readonly hasView: boolean;
}

/** More's own items: View settings, or Reader settings while reader mode is on, then Reader mode. */
function useBarItems({ documentOpen, readerMode, readerSettingsOpen, hasView }: BarItemsFor): {
  items: MenuEntry<BarItemId>[];
  commands: Record<BarItemId, CommandView>;
} {
  const commands = {
    "bar.view-settings": useCommand("view.settings"),
    "bar.reader-settings": useCommand("view.reader-settings"),
    "bar.reader-mode": useCommand("view.reader-mode"),
  };
  const shown: BarItemId[] = [
    readerMode && documentOpen ? "bar.reader-settings" : "bar.view-settings",
    ...(documentOpen ? (["bar.reader-mode"] as const) : []),
  ];
  const items = shown.flatMap((id): MenuEntry<BarItemId>[] => {
    const command = commands[id];
    if (command.availability.state === "hidden" || (id === "bar.view-settings" && !hasView)) return [];
    const label = barItemLabel(id, command, { readerMode, readerSettingsOpen });
    return [commandEntry(id, command, { label, icon: BAR_ICONS[id] })];
  });
  return { items, commands };
}

/** An item's label: its command's title, or what choosing it undoes while its state is on. */
function barItemLabel(
  id: BarItemId,
  command: CommandView,
  { readerMode, readerSettingsOpen }: Pick<BarItemsFor, "readerMode" | "readerSettingsOpen">,
): string {
  if (id === "bar.reader-mode" && readerMode) return message("reader.mode.leave");
  if (id === "bar.reader-settings" && readerSettingsOpen) return message("reader.settings.close");
  return command.title;
}

/** Whether a More item is one of the bar's own rather than the app's. */
function isBarItem(id: string): id is BarItemId {
  return Object.hasOwn(BAR_ICONS, id);
}

/** The top bar on a window wider than a phone. */
function DesktopTopBar<Id extends string>(props: ReaderTopBarProps<Id>): ReactNode {
  const state = useStoreState(props.reader, (s) => s);
  const { viewer, keys, more } = props;
  const sidebar = useCommand("view.toggle-sidebar");
  const palette = useCommand("palette.open");
  const find = useCommand("find.open");
  const bar = useBarItems({
    documentOpen: state.phase === "open",
    readerMode: props.readerMode === true,
    readerSettingsOpen: props.readerSettingsOpen === true,
    hasView: props.view !== undefined,
  });
  const moreAnchor = useRef<HTMLDivElement>(null);
  return (
    <header className="paper-top-bar">
      <div className="paper-top-bar-file">
        {state.phase !== "open" || sidebar.availability.state === "hidden" ? null : (
          <ToggleButton
            icon="sidebar"
            aria-label={message("reader.sidebar")}
            isSelected={props.sidebarOpen === true}
            isDisabled={sidebar.availability.state === "disabled"}
            onChange={() => sidebar.run()}
          />
        )}
        <FileArea state={state} isLoading={props.isLoading === true} home={props.home} closable />
        {props.editArea}
      </div>
      {props.modeArea}
      <div className="paper-top-bar-tools">
        {state.phase === "needs-password" ? <LockedPageInput /> : null}
        {viewer === undefined || state.phase !== "open" || props.readerMode === true ? null : (
          <>
            {props.history === undefined ? null : <HistoryButtons history={props.history} />}
            <PageInput viewer={viewer} {...(props.labels === undefined ? {} : { labels: props.labels })} />
            <ZoomControl viewer={viewer} keys={keys} />
          </>
        )}
        {state.phase !== "open" || find.availability.state === "hidden" ? null : (
          // A plain button: pressing it again puts the focus back in the field, so it is never a
          // toggle; it shows find is open with `aria-expanded`.
          <IconButton
            icon="find"
            label={message("command.find.open")}
            aria-expanded={props.findOpen === true}
            isDisabled={find.availability.state === "disabled"}
            onPress={() => find.run()}
          />
        )}
        {palette.availability.state === "hidden" ? null : (
          <AriaButton className="paper-commands-button" onPress={() => palette.run()}>
            <span>{message("reader.commands")}</span>
            {palette.shortcut === undefined ? null : <ShortcutChip keys={palette.shortcut} platform={keys} />}
          </AriaButton>
        )}
        {props.debug}
        <div ref={moreAnchor} className="paper-top-bar-more">
          <MenuTrigger>
            <IconButton icon="more" label={message("reader.more")} />
            <Menu<Id | BarItemId>
              aria-label={message("reader.more")}
              items={[...bar.items, ...more.items]}
              onAction={(id) => (isBarItem(id) ? bar.commands[id].run() : more.onAction(id))}
              platform={keys}
              placement="bottom end"
            />
          </MenuTrigger>
        </div>
        {/* View settings' popover, with no button of its own: More's View settings item runs
            `view.settings`, whose handler opens it, and it sits against More. */}
        <MoreAnchor.Provider value={moreAnchor}>{props.view}</MoreAnchor.Provider>
        {props.save}
      </div>
    </header>
  );
}

/** Back and Forward (R07): named by where they go, disabled when they go nowhere. */
function HistoryButtons({ history }: { history: NonNullable<ReaderTopBarProps<string>["history"]> }): ReactNode {
  const back = useCommand("nav.back");
  const forward = useCommand("nav.forward");
  if (back.availability.state === "hidden" && forward.availability.state === "hidden") return null;
  return (
    // biome-ignore lint/a11y/useSemanticElements: a toolbar group of buttons, as R07 specifies; <fieldset> holds form controls.
    <div className="paper-top-bar-history" role="group" aria-label={message("reader.history")}>
      <IconButton
        icon="back"
        size={26}
        label={
          history.back === undefined
            ? message("command.nav.back")
            : message("reader.history.back", { page: history.back })
        }
        isDisabled={history.back === undefined || back.availability.state !== "available"}
        onPress={() => back.run()}
      />
      <IconButton
        icon="forward"
        size={26}
        label={
          history.forward === undefined
            ? message("command.nav.forward")
            : message("reader.history.forward", { page: history.forward })
        }
        isDisabled={history.forward === undefined || forward.availability.state !== "available"}
        onPress={() => forward.run()}
      />
    </div>
  );
}

/** The × after the file name (R19): runs `file.close`, and shows only where the shell handles it. */
function CloseButton({ name }: { name: string }): ReactNode {
  const close = useCommand("file.close");
  if (close.availability.state === "hidden") return null;
  return (
    <Tooltip text={message("command.file.close")}>
      <IconButton icon="close" size={26} label={message("reader.close.named", { name })} onPress={() => close.run()} />
    </Tooltip>
  );
}

/** The phone's Back to files (R18, R19): `file.close`, at the start of the bar while there is a document. */
function BackToFiles({ state }: { state: ReaderState }): ReactNode {
  const close = useCommand("file.close");
  if (state.phase === "empty" || close.availability.state === "hidden") return null;
  return <IconButton icon="back" label={message("reader.backToFiles")} onPress={() => close.run()} />;
}

/** The file name and what is happening to it, or the shell's home content without a document. */
function FileArea({
  state,
  isLoading,
  home,
  closable = false,
}: {
  state: ReaderState;
  isLoading: boolean;
  home: ReactNode;
  /** Whether the × that closes the document follows its name (the desktop-width bar). */
  closable?: boolean;
}): ReactNode {
  if (state.phase === "empty")
    return home ?? <span className="paper-top-bar-empty">{message("reader.noDocument")}</span>;
  const loading = state.phase === "opening" || (state.phase === "open" && isLoading);
  const note =
    state.phase === "needs-password" ? message("reader.locked") : loading ? message("reader.loadingPages") : undefined;
  return (
    <>
      <span
        className="paper-top-bar-name"
        title={state.file.name}
        data-long={state.file.name.length > LONG_NAME ? true : undefined}
      >
        {state.file.name}
      </span>
      {closable ? <CloseButton name={state.file.name} /> : null}
      {note === undefined ? null : <span className="paper-top-bar-note">{note}</span>}
    </>
  );
}
