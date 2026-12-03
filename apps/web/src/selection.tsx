// The selection surfaces (UI/UX plan §5.3, ADR 0024): with a mouse or a pen, a toolbar by the
// selected text once the pointer is up (Copy, Copy exact, Search for, Make link, Mark for redaction), hidden while a drag or a
// scroll goes on, Shift+F10 to reach it and Escape to dismiss it, and a command to turn it off;
// with touch, the selection's bar in the phone's bottom bar instead, so the OS's own menu by the
// text stays uncovered. The viewer stays headless: it reports the selection and copies; the
// commands it runs are the registry's, so the palette and the shortcuts reach them too.

import {
  Button,
  type CommandId,
  type Find,
  type KeyPlatform,
  type MoreItems,
  message,
  type Platform,
  type PlatformStorage,
  Presence,
  SelectionActionBar,
  SelectionToolbar,
  selectionBox,
  useCommand,
  useMediaQuery,
} from "@laminapdf/ui";
import type { TextSelection, Viewer } from "@laminapdf/viewer";
import { type ReactNode, useCallback, useEffect, useMemo, useRef, useState } from "react";

/** Where the toolbar setting is kept. */
const TOOLBAR_KEY = "selection.toolbar";

/** The selection's More entries on a phone. */
type SelectionMoreId = "copy-exact";

/** The selection's command handlers and surfaces. */
export interface SelectionSurfaces {
  readonly actions: Partial<Record<CommandId, () => void>>;
  /**
   * The toolbar: always an element, which shows the toolbar while a settled mouse or pen selection
   * calls for it, and for its exit after (it places itself).
   */
  readonly toolbar: ReactNode;
  /** The phone's selection bar, while text is selected by touch; the bottom bar otherwise. */
  readonly bar: ReactNode | undefined;
}

/** Whether the toolbar is on: the setting, read once and kept on change. */
function useToolbarSetting(storage: PlatformStorage): [boolean, () => void] {
  const [on, setOn] = useState(true);
  useEffect(() => {
    let live = true;
    storage
      .get(TOOLBAR_KEY)
      .then((value) => {
        if (live && typeof value === "boolean") setOn(value);
      })
      .catch(() => {
        // Nothing kept, or no storage: the toolbar stays on.
      });
    return () => {
      live = false;
    };
  }, [storage]);
  // Kept from the committed value, outside the state updater, which React may run twice.
  const toggle = useCallback(() => {
    const next = !on;
    setOn(next);
    void storage.set(TOOLBAR_KEY, next).catch(() => undefined);
  }, [storage, on]);
  return [on, toggle];
}

/** The text selection, as the viewer last reported it; hidden while the view scrolls. */
function useViewerSelection(viewer: Viewer | undefined): [TextSelection | undefined, boolean] {
  const [selection, setSelection] = useState<TextSelection | undefined>(undefined);
  const [scrolled, setScrolled] = useState(false);
  useEffect(() => {
    setSelection(undefined);
    if (viewer === undefined) return;
    const off = viewer.on("selectionchange", ({ selection: next }) => {
      setSelection(next);
      // The pointer is up again: a toolbar a scroll hid may show.
      if (next?.settled === true) setScrolled(false);
    });
    // A scroll hides the toolbar until the pointer next settles a selection.
    const onScroll = () => setScrolled(true);
    viewer.element.addEventListener("scroll", onScroll, { passive: true });
    return () => {
      off();
      viewer.element.removeEventListener("scroll", onScroll);
    };
  }, [viewer]);
  return [selection, scrolled];
}

/** The selection's handlers, its desktop toolbar and its phone bar. */
export function useSelection(
  viewer: Viewer | undefined,
  find: Find,
  platform: Platform,
  keys: KeyPlatform,
): SelectionSurfaces {
  const [selection, scrolled] = useViewerSelection(viewer);
  const [toolbarOn, toggleToolbar] = useToolbarSetting(platform.storage);
  const [dismissed, setDismissed] = useState<TextSelection | undefined>(undefined);
  const coarse = useMediaQuery("(pointer: coarse)");
  // Read when a command runs, so the handlers (and the registry's context) stay the same while a
  // drag changes the selection.
  const current = useRef({ selection, searchFor: find.searchFor });
  current.current = { selection, searchFor: find.searchFor };
  const actions = useMemo<Partial<Record<CommandId, () => void>>>(() => {
    if (viewer === undefined) return {};
    const text = () => current.current.selection?.text ?? "";
    return {
      "edit.copy": () => void viewer.copySelection("paragraph"),
      "edit.copy-exact": () => void viewer.copySelection("exact"),
      "edit.select-column-mode": () => {
        viewer.columnSelect = !viewer.columnSelect;
      },
      "selection.search": () => current.current.searchFor(text()),
      "selection.toggle-toolbar": toggleToolbar,
      // The registry shows Share only where the platform can (`requires: "canShare"`).
      "selection.share": () => void platform.shareText(text()).catch(() => undefined),
    };
  }, [viewer, toggleToolbar, platform]);
  const touch =
    selection !== undefined && (selection.pointerType === "touch" || (selection.pointerType === "" && coarse));
  const showToolbar =
    viewer !== undefined && toolbarOn && selection?.settled === true && !touch && !scrolled && dismissed !== selection;
  const more: MoreItems<SelectionMoreId> = {
    items: [{ id: "copy-exact", label: message("command.edit.copy-exact"), icon: "copy" }],
    onAction: () => actions["edit.copy-exact"]?.(),
  };
  return {
    actions,
    // The toolbar stays for its exit after the selection goes (Presence), so it fades out.
    toolbar: (
      <Presence value={showToolbar ? { selection, viewer } : null}>
        {(shown) => (
          <SelectionToolbar
            aria-label={message("selection.toolbar")}
            anchor={() => selectionBox(shown.selection.rects)}
            bounds={() => viewerBounds(shown.viewer)}
            onDismiss={() => setDismissed(shown.selection)}
          >
            <Button size={32} icon="copy" preventFocusOnPress onPress={() => actions["edit.copy"]?.()}>
              {message("command.edit.copy")}
            </Button>
            <Button size={32} preventFocusOnPress onPress={() => actions["edit.copy-exact"]?.()}>
              {message("command.edit.copy-exact")}
            </Button>
            <Button size={32} icon="find" preventFocusOnPress onPress={() => actions["selection.search"]?.()}>
              {message("selection.search")}
            </Button>
            {/* links.tsx (later.ts) listens for it and opens the link editor on the selected text. */}
            <Button
              size={32}
              icon="link"
              preventFocusOnPress
              onPress={() => shown.viewer.element.dispatchEvent(new Event("lamina-make-link"))}
            >
              {message("command.edit.make-link")}
            </Button>
            <MarkForRedaction />
          </SelectionToolbar>
        )}
      </Presence>
    ),
    bar: touch ? <SelectionActionBar more={more} keys={keys} /> : undefined,
  };
}

/**
 * Mark for redaction, as its command shows it: out of view where Redact isn't offered (a phone,
 * before the edit commands load), disabled with the reason where the file's permissions or the
 * session refuse it.
 */
function MarkForRedaction(): ReactNode {
  const view = useCommand("redact.mark-selection");
  if (view.availability.state === "hidden") return null;
  const reason = view.availability.state === "disabled" ? view.availability.reason : undefined;
  return (
    <Button
      size={32}
      icon="mark-text"
      preventFocusOnPress
      isDisabled={reason !== undefined}
      {...(reason === undefined ? {} : { "aria-description": reason })}
      onPress={() => view.run()}
    >
      {message("selection.redact")}
    </Button>
  );
}

/** The viewer's box on screen: the toolbar stays inside it. */
function viewerBounds(viewer: Viewer): { top: number; left: number; width: number; height: number } {
  const r = viewer.element.getBoundingClientRect();
  return { top: r.top, left: r.left, width: r.width, height: r.height };
}
