// The reader's layout (§5.1 of the UI/UX plan, ADR 0024 §1): the top bar across the top, an optional
// secondary toolbar under it, then the rail, the canvas and the inspector side by side, and the
// status bar along the bottom. Each is a slot: the app fills the rail with `LeftRail` and the
// inspector with `Inspector`, which draw their own landmarks and nothing while closed, so the canvas
// takes their width back. Given the shell's `modes`, the secondary toolbar is the current mode's,
// unless a tool's toolbar or the find bar replaces it (ADR 0024 §2); given its `layout`, focus mode
// hides the mode's toolbar and keeps the one that replaced it until it is closed (§1).

import { type ReactNode, useLayoutEffect, useRef } from "react";
import { message } from "../messages.js";
import { Presence } from "../overlays/presence.js";
import type { ShellLayout } from "../shell/layout.js";
import type { ModeRegistry, ModesState } from "../shell/modes.js";
import { usePhone } from "../shell/phone.js";
import { type ExternalStore, useStoreState } from "../state/hooks.js";
import { useViewSwitch } from "../view-switch.js";

/** Props of `ReaderShell`. */
export interface ReaderShellProps {
  /** The top bar: a `ReaderTopBar`. */
  topBar: ReactNode;
  /** The window's document tabs (`DocumentTabs`), over the top bar, in shells with tabs. */
  tabs?: ReactNode;
  /** A tool's toolbar or the find bar, under the top bar in place of the mode's own. */
  secondaryToolbar?: ReactNode;
  /** A notice across the window under the top bar, above any secondary toolbar (R15's offline notice). */
  notice?: ReactNode | undefined;
  /** The left rail: pages, outline and the other tabs. */
  rail?: ReactNode;
  /** The right docked panel, such as repair details; it labels itself. */
  inspector?: ReactNode;
  /** The status bar's items. */
  status?: ReactNode;
  /** The phone's bottom bar (`PhoneBottomBar`), in place of the status bar below the phone breakpoint. */
  bottomBar?: ReactNode;
  /** The canvas: the viewer, or a page the canvas holds instead (the home, an error). */
  children: ReactNode;
  /** The shell's layout: focus mode hides the mode's toolbar. */
  layout?: ShellLayout;
  /** The modes: the current one's toolbar sits under the top bar. */
  modes?: ModeRegistry;
}

/** The shell's layout as a store that never changes, for a shell without one: never in focus mode. */
const NO_LAYOUT: ExternalStore<{ readonly focus: boolean }> = {
  getState: () => ({ focus: false }),
  subscribe: () => () => undefined,
};

/** Whether `layout` is in focus mode; false without one. */
function useFocus(layout: ShellLayout | undefined): boolean {
  return useStoreState<{ readonly focus: boolean }, boolean>(layout ?? NO_LAYOUT, (s) => s.focus);
}

/** No modes, the same object at every read, as `useSyncExternalStore` needs. */
const NO_MODES_STATE: ModesState = { modes: [], current: undefined };

const NO_MODES: ExternalStore<ModesState> = {
  getState: () => NO_MODES_STATE,
  subscribe: () => () => undefined,
};

/**
 * The current mode's toolbar, or undefined without modes or for a mode without one. A switch of
 * mode cross-fades it: the registry switches at once, so commands act in the new mode straight
 * away, and only the row on screen keeps the old toolbar for the frame the browser captures.
 */
function useModeToolbar(modes: ModeRegistry | undefined): (() => ReactNode) | undefined {
  const store = modes ?? NO_MODES;
  const current = useStoreState(store, (s) => s.current ?? "");
  const registered = useStoreState(store, (s) => s.modes);
  // A mode that left the registry (its document closing) is no switch: it would cut short the
  // close's own view switch.
  const shown = useViewSwitch(current, (from, to) =>
    from === to || !registered.some((m) => m.id === from) ? undefined : "mode",
  );
  return registered.find((m) => m.id === shown)?.toolbar;
}

/**
 * What sits at the shell's foot: on a phone, the current mode's bottom bar or else the shell's,
 * when there is one; the status bar otherwise. Whether it is a phone's bar.
 */
function useFoot(
  modes: ModeRegistry | undefined,
  bottomBar: ReactNode,
  status: ReactNode,
): { readonly foot: ReactNode; readonly phoneBar: boolean } {
  const phone = usePhone();
  const modeBar = useStoreState(modes ?? NO_MODES, (s) => s.modes.find((m) => m.id === s.current)?.bottomBar);
  const phoneBar = phone && (bottomBar !== undefined || modeBar !== undefined);
  return { foot: phoneBar ? (modeBar?.() ?? bottomBar) : status, phoneBar };
}

/** The reader's layout, filling its container. */
export function ReaderShell({
  topBar,
  tabs,
  secondaryToolbar,
  notice,
  rail,
  inspector,
  status,
  children,
  layout,
  modes,
  bottomBar,
}: ReaderShellProps): ReactNode {
  const focus = useFocus(layout);
  const { foot, phoneBar } = useFoot(modes, bottomBar, status);
  const modeToolbar = useModeToolbar(modes);
  const toolbar = secondaryToolbar ?? (focus || modeToolbar === undefined ? undefined : modeToolbar());
  const canvas = useRef<HTMLElement>(null);
  const inspectorShown = inspector !== undefined && inspector !== null && inspector !== false;
  // The last inspector put on the page, for its exit once the app takes it off. Kept after commit,
  // not in state: the app passes a new element every render, which state would render twice for.
  const lastInspector = useRef<ReactNode>(null);
  useLayoutEffect(() => {
    if (inspectorShown) lastInspector.current = inspector;
  });
  return (
    <div className="paper-reader-shell" data-focus={focus || undefined}>
      <SkipLink canvas={canvas} />
      {tabs === undefined || tabs === null ? (
        topBar
      ) : (
        <div className="paper-reader-head">
          {tabs}
          {topBar}
        </div>
      )}
      {notice === undefined && toolbar === undefined ? null : (
        <div className="paper-reader-under">
          {notice}
          {toolbar === undefined ? null : <div className="paper-reader-secondary">{toolbar}</div>}
        </div>
      )}
      <div className="paper-reader-body">
        {rail}
        {/* The page's single-key shortcuts (Page Down, +, ?) act while focus is in the canvas. */}
        <main ref={canvas} className="paper-reader-canvas" data-shortcut-scope="page" tabIndex={-1}>
          {children}
        </main>
        {/* A closed inspector stays for its exit (Inspector shows its last content meanwhile). */}
        <Presence value={inspectorShown} exit="panel">
          {() => (inspectorShown ? inspector : lastInspector.current)}
        </Presence>
      </div>
      {foot === undefined ? null : (
        <footer className="paper-reader-status" data-phone={phoneBar || undefined}>
          {foot}
        </footer>
      )}
    </div>
  );
}

/**
 * The first thing Tab reaches: a link past the top bar and the sidebar to the document (WCAG
 * 2.4.1). It focuses the canvas's first focusable element (the viewer's scroller), else the canvas.
 */
function SkipLink({ canvas }: { canvas: { readonly current: HTMLElement | null } }): ReactNode {
  return (
    // A button, not a link: the address fragment is the reader's own (`#url=`).
    <button
      type="button"
      className="paper-skip-link"
      onClick={() => {
        const main = canvas.current;
        const target = main?.querySelector<HTMLElement>('[tabindex="0"], a[href], button:not(:disabled)') ?? main;
        target?.focus();
      }}
    >
      {message("shell.skip")}
    </button>
  );
}
