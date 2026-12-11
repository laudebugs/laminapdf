// Recent files on the start window (S01): the main process records each document as it opens and
// adds it to the OS's list; this lists them, newest first, reopens one by its id with no dialog,
// removes an entry whose file is gone and clears the list. Turned off in Settings, the list gives
// way to one line saying so. The command palette's Open recent and Clear recent work here too.

import {
  type CommandId,
  message,
  type Platform,
  type ReaderController,
  type ReaderState,
  type RecentFile,
  RecentList,
  type ToastQueue,
} from "@laminapdf/ui";
import { type ReactNode, useCallback, useEffect, useState } from "react";
import { DesktopEngineError } from "./engine/desktop-engine-client.ts";
import { needsPicker, newestReady, PICKER_NOTE_KEY, wantsPickerNote } from "./recent-picker.ts";

/** What the hook gives the app. */
export interface DesktopRecent {
  /** The start window's list (or the line saying it is off) and the privacy line. */
  readonly home: ReactNode;
  /** `file.open-recent` and `file.clear-recent`. */
  readonly actions: Readonly<Partial<Record<CommandId, (args: unknown) => void>>>;
  /** Reads the list again (after the preferences change). */
  readonly refresh: () => void;
}

/** The list before it is read, or when it can't be. */
const NO_ENTRIES: readonly RecentFile[] = [];

/**
 * The recent list of `platform`, read again whenever the window opens or closes a document (the
 * main process records it as it opens). `remember` is the user's "Remember recent files".
 */
export function useDesktopRecent(
  platform: Platform,
  reader: ReaderController,
  state: ReaderState,
  toasts: ToastQueue,
  remember: boolean,
): DesktopRecent {
  const [loadedEntries, setLoadedEntries] = useState<readonly RecentFile[] | undefined>(undefined);
  const entries = loadedEntries ?? NO_ENTRIES;
  const refresh = useCallback(() => {
    platform.recent.list().then(setLoadedEntries, (error: unknown) => {
      // A list that can't be read shows as empty, not as loading for ever.
      setLoadedEntries((last) => last ?? NO_ENTRIES);
      reportError(error);
    });
  }, [platform]);
  // A document that opened was just recorded; one that closed shows the start window again.
  useEffect(refresh, [refresh, state.phase]);
  const noted = usePickerNote(platform, entries);
  const open = useCallback(
    (entry: RecentFile) => {
      reopen(entry, platform, reader).catch((error: unknown) => {
        // Open already: its tab came to the front, and that is all there is to say.
        if (error instanceof DesktopEngineError && error.code === "already-open") return;
        toasts.add({ message: message("reader.open.missing", { name: entry.name }) });
        refresh();
      });
    },
    [platform, reader, toasts, refresh],
  );
  const remove = (entry: RecentFile) => void platform.recent.remove(entry.id).then(refresh, reportError);
  const clear = () => void platform.recent.clear().then(refresh, reportError);
  const home = remember ? (
    <>
      <RecentList
        loading={loadedEntries === undefined}
        entries={entries}
        onOpen={open}
        onClear={clear}
        onRemove={remove}
      />
      {noted ? <p className="desktop-privacy">{message("recent.pickerNote")}</p> : null}
      {entries.length === 0 ? null : <p className="desktop-privacy">{message("recent.privacy")}</p>}
    </>
  ) : (
    <p className="desktop-privacy">{message("recent.off")}</p>
  );
  return {
    home,
    refresh,
    actions: {
      "file.clear-recent": clear,
      "file.open-recent": (id) => {
        // From the palette, with no entry named: the newest that opens with no dialog.
        const entry = id === undefined ? newestReady(entries) : entries.find((e) => e.id === id);
        if (entry !== undefined) open(entry);
      },
    },
  };
}

/**
 * Whether to say, under the list, why some files need the picker. It shows the first time such an
 * entry is listed, stays while this window lists such an entry, and does not return on a later
 * launch: the webview's storage remembers it was shown, until the recent list is cleared.
 */
function usePickerNote(platform: Platform, entries: readonly RecentFile[]): boolean {
  const [seen, setSeen] = useState<boolean | undefined>(undefined);
  const [showing, setShowing] = useState(false);
  useEffect(() => {
    platform.storage.get(PICKER_NOTE_KEY).then((value) => setSeen(value === true), reportError);
  }, [platform]);
  useEffect(() => {
    if (!wantsPickerNote(entries, seen)) return;
    setShowing(true);
    setSeen(true);
    platform.storage.set(PICKER_NOTE_KEY, true).catch(reportError);
  }, [platform, entries, seen]);
  return showing && entries.some(needsPicker);
}

/**
 * Opens `entry` in this window, from the path the main process kept. When the main process can't
 * reach the file, the user chooses it instead.
 */
async function reopen(entry: RecentFile, platform: Platform, reader: ReaderController): Promise<void> {
  const file = await platform.recent.reopen?.(entry.id);
  if (file !== undefined) await reader.open(file);
}

function reportError(error: unknown): void {
  console.error("the recent files list failed", error);
}
